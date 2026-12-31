use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde::{Deserialize, Serialize};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

mod fallback_engines;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const YTDLP_URL: &str =
    "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/yt-dlp.exe";
const FFMPEG_URL: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip";
const DENO_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";

/// Machine-readable progress line. Keep this in sync with `emit_line`.
const PROGRESS_TEMPLATE: &str = "download:@@%(progress._percent_str)s@@%(info.title)s@@%(progress.downloaded_bytes)s@@%(progress.total_bytes,progress.total_bytes_estimate)s@@%(progress.speed)s@@%(progress.eta)s";
const PLAYLIST_MARKER: &str = ".ytgrab-playlist";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    pub(crate) job_id: String,
    pub(crate) kind: &'static str,
    pub(crate) text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) failed: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) failed_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) downloaded_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) eta: Option<u64>,
}

impl Progress {
    pub(crate) fn new(job_id: &str, kind: &'static str, text: impl Into<String>) -> Self {
        Self {
            job_id: job_id.to_string(),
            kind,
            text: text.into(),
            percent: None,
            index: None,
            total: None,
            failed: None,
            failed_index: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed: None,
            eta: None,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupProgress {
    text: String,
}

#[derive(Serialize)]
struct Tools {
    ytdlp: Option<String>,
    ffmpeg: Option<String>,
    deno: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaInfo {
    title: String,
    channel: String,
    duration: u64,
    thumbnail: String,
    is_playlist: bool,
    available_heights: Vec<u32>,
    video_count: u32,
    total_duration: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    view_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    upload_date: Option<String>,
    format_sizes: HashMap<String, u64>,
    entries: Vec<PlaylistEntry>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaylistEntry {
    index: u32,
    id: String,
    url: String,
    title: String,
    duration: u64,
    thumbnail: String,
    channel: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    view_count: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaylistFile {
    name: String,
    path: String,
    size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified_ms: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
    #[serde(default)]
    proxy: Option<String>,
    #[serde(default)]
    cookies_file: Option<String>,
}

const ALL_ENGINE_IDS: [&str; 4] = ["yt-dlp", "youtubejs", "ytdl_core", "rust_native"];

fn engine_display_name(id: &str) -> &'static str {
    match id {
        "yt-dlp" => "yt-dlp",
        "youtubejs" => "YouTube.js",
        "ytdl_core" => "ytdl-core",
        "rust_native" => "Rust Native",
        _ => "yt-dlp",
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMetric {
    pub successes: u32,
    pub failures: u32,
    pub consecutive_failures: u32,
    pub avg_speed_bps: f64,
    pub avg_duration_ms: f64,
    pub last_used_ms: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatusView {
    pub id: String,
    pub name: String,
    pub rank: usize,
    pub score: f64,
    pub successes: u32,
    pub failures: u32,
    pub consecutive_failures: u32,
    pub avg_speed_bps: f64,
    pub is_primary: bool,
}

/// All running downloads, keyed by job id.
#[derive(Default)]
pub struct Running {
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    paused: Arc<Mutex<HashSet<String>>>,
    relax_ssl: Arc<AtomicBool>,
    proxy: Arc<Mutex<Option<String>>>,
    cookies_file: Arc<Mutex<Option<String>>>,
    engine_stats: Arc<Mutex<HashMap<String, EngineMetric>>>,
}

fn engine_stats_file(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|path| path.join("engine-stats.json"))
        .map_err(|error| format!("Could not find the app data folder: {error}"))
}

fn load_engine_stats(app: &AppHandle) -> HashMap<String, EngineMetric> {
    let Ok(path) = engine_stats_file(app) else {
        return HashMap::new();
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

fn save_engine_stats(app: &AppHandle, stats: &HashMap<String, EngineMetric>) {
    if let Ok(path) = engine_stats_file(app) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(stats) {
            let _ = fs::write(path, json);
        }
    }
}

fn compute_engine_score(id: &str, metric: &EngineMetric) -> f64 {
    let reliability =
        (metric.successes as f64 + 1.5) / (metric.successes as f64 + metric.failures as f64 + 2.0);
    let penalty = if metric.consecutive_failures > 0 {
        0.42_f64.powi(metric.consecutive_failures.min(4) as i32)
    } else {
        1.0
    };
    let speed_bonus = if metric.avg_speed_bps > 0.0 {
        0.38 * (metric.avg_speed_bps / (metric.avg_speed_bps + 1_500_000.0))
    } else {
        0.0
    };
    // Slight initial preference for yt-dlp when untried because it embeds metadata & thumbnails cleanly.
    let tie_breaker = match id {
        "yt-dlp" => 0.03,
        "youtubejs" => 0.02,
        "rust_native" => 0.01,
        _ => 0.0,
    };
    (reliability * penalty) + speed_bonus + tie_breaker
}

fn build_engine_status_views(stats: &HashMap<String, EngineMetric>) -> Vec<EngineStatusView> {
    let mut ranked: Vec<(&str, EngineMetric, f64)> = ALL_ENGINE_IDS
        .iter()
        .map(|&id| {
            let metric = stats.get(id).cloned().unwrap_or_default();
            let score = compute_engine_score(id, &metric);
            (id, metric, score)
        })
        .collect();

    ranked.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    ranked
        .into_iter()
        .enumerate()
        .map(|(idx, (id, metric, score))| EngineStatusView {
            id: id.to_string(),
            name: engine_display_name(id).to_string(),
            rank: idx + 1,
            score: (score * 100.0).round() / 100.0,
            successes: metric.successes,
            failures: metric.failures,
            consecutive_failures: metric.consecutive_failures,
            avg_speed_bps: metric.avg_speed_bps,
            is_primary: idx == 0,
        })
        .collect()
}

fn ranked_engine_ids(stats: &Arc<Mutex<HashMap<String, EngineMetric>>>) -> Vec<&'static str> {
    let guard = stats.lock().ok();
    let map = guard.as_deref();
    let mut list: Vec<(&'static str, f64)> = ALL_ENGINE_IDS
        .iter()
        .map(|&id| {
            let metric = map.and_then(|m| m.get(id)).cloned().unwrap_or_default();
            (id, compute_engine_score(id, &metric))
        })
        .collect();
    list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    list.into_iter().map(|(id, _)| id).collect()
}

fn record_engine_outcome(
    app: &AppHandle,
    stats: &Arc<Mutex<HashMap<String, EngineMetric>>>,
    engine_id: &str,
    succeeded: bool,
    speed_bps: Option<f64>,
    elapsed_ms: f64,
) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let views = {
        let Ok(mut guard) = stats.lock() else {
            return;
        };
        let entry = guard.entry(engine_id.to_string()).or_default();
        entry.last_used_ms = now_ms;
        if succeeded {
            entry.successes = entry.successes.saturating_add(1);
            entry.consecutive_failures = 0;
            if let Some(speed) = speed_bps.filter(|s| s.is_finite() && *s > 0.0) {
                entry.avg_speed_bps = if entry.avg_speed_bps > 0.0 {
                    entry.avg_speed_bps * 0.65 + speed * 0.35
                } else {
                    speed
                };
            }
            if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
                entry.avg_duration_ms = if entry.avg_duration_ms > 0.0 {
                    entry.avg_duration_ms * 0.7 + elapsed_ms * 0.3
                } else {
                    elapsed_ms
                };
            }
        } else {
            entry.failures = entry.failures.saturating_add(1);
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        }
        save_engine_stats(app, &guard);
        build_engine_status_views(&guard)
    };

    let _ = app.emit("engine-stats-updated", views);
}

#[tauri::command]
fn get_engine_stats(state: State<'_, Running>) -> Vec<EngineStatusView> {
    let guard = state.engine_stats.lock().ok();
    match guard.as_deref() {
        Some(map) => build_engine_status_views(map),
        None => build_engine_status_views(&HashMap::new()),
    }
}

#[tauri::command]
fn reset_engine_stats(app: AppHandle, state: State<'_, Running>) -> Vec<EngineStatusView> {
    let views = {
        if let Ok(mut guard) = state.engine_stats.lock() {
            guard.clear();
            save_engine_stats(&app, &guard);
            build_engine_status_views(&guard)
        } else {
            build_engine_status_views(&HashMap::new())
        }
    };
    let _ = app.emit("engine-stats-updated", views.clone());
    views
}

fn settings_file(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|path| path.join("settings.json"))
        .map_err(|error| format!("Could not find the app data folder: {error}"))
}

fn validate_proxy_url(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| {
        "Enter a valid proxy URL (for example: http://proxy.example.com:8080 or socks5://127.0.0.1:1080)."
            .to_string()
    })?;
    if !matches!(
        parsed.scheme(),
        "http" | "https" | "socks4" | "socks5" | "socks5h"
    ) || parsed.host_str().is_none()
    {
        return Err(
            "Proxy URL must start with http://, https://, socks4://, socks5://, or socks5h:// and include a host."
                .into(),
        );
    }
    Ok(Some(trimmed.to_string()))
}

fn validate_cookies_path(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return Err("The selected cookies.txt file could not be found on disk.".into());
    }
    Ok(Some(trimmed.to_string()))
}

fn load_saved_settings(app: &AppHandle) -> AppSettings {
    let Some(path) = settings_file(app).ok() else {
        return AppSettings::default();
    };
    let Some(contents) = fs::read_to_string(path).ok() else {
        return AppSettings::default();
    };
    let parsed: AppSettings = serde_json::from_str(&contents).unwrap_or_default();
    AppSettings {
        proxy: parsed
            .proxy
            .as_deref()
            .and_then(|raw| validate_proxy_url(raw).ok().flatten()),
        cookies_file: parsed
            .cookies_file
            .as_deref()
            .and_then(|raw| validate_cookies_path(raw).ok().flatten()),
    }
}

fn save_settings_file(
    app: &AppHandle,
    proxy: Option<String>,
    cookies_file: Option<String>,
) -> Result<(), String> {
    let path = settings_file(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create the settings folder: {error}"))?;
    }
    let serialized = serde_json::to_string_pretty(&AppSettings {
        proxy,
        cookies_file,
    })
    .map_err(|error| format!("Could not encode settings: {error}"))?;
    fs::write(path, serialized).map_err(|error| format!("Could not save settings: {error}"))
}

fn current_proxy(state: &Running) -> Option<String> {
    state.proxy.lock().ok().and_then(|guard| guard.clone())
}

fn current_cookies(state: &Running) -> Option<String> {
    state
        .cookies_file
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .filter(|path| Path::new(path).is_file())
}

#[tauri::command]
fn get_proxy(state: State<'_, Running>) -> String {
    current_proxy(&state).unwrap_or_default()
}

#[tauri::command]
fn set_proxy(app: AppHandle, state: State<'_, Running>, proxy: String) -> Result<String, String> {
    let validated = validate_proxy_url(&proxy)?;
    let cookies = current_cookies(&state);
    save_settings_file(&app, validated.clone(), cookies)?;
    if let Ok(mut guard) = state.proxy.lock() {
        *guard = validated.clone();
    }
    Ok(validated.unwrap_or_default())
}

#[tauri::command]
fn get_cookies_file(state: State<'_, Running>) -> String {
    current_cookies(&state).unwrap_or_default()
}

#[tauri::command]
fn set_cookies_file(
    app: AppHandle,
    state: State<'_, Running>,
    cookies_file: String,
) -> Result<String, String> {
    let validated = validate_cookies_path(&cookies_file)?;
    let proxy = current_proxy(&state);
    save_settings_file(&app, proxy, validated.clone())?;
    if let Ok(mut guard) = state.cookies_file.lock() {
        *guard = validated.clone();
    }
    Ok(validated.unwrap_or_default())
}

fn managed_cookies_file(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not find the app data folder: {error}"))?;
    Ok(dir.join("youtube-cookies.txt"))
}

fn is_youtube_domain(domain: &str) -> bool {
    let lower = domain.trim_start_matches('.').to_ascii_lowercase();
    lower == "youtube.com" || lower.ends_with(".youtube.com")
}

fn is_youtube_or_google_domain(domain: &str) -> bool {
    let lower = domain.trim_start_matches('.').to_ascii_lowercase();
    is_youtube_domain(&lower)
        || lower == "google.com"
        || lower.ends_with(".google.com")
        || lower == "youtu.be"
        || lower.ends_with(".youtu.be")
        || lower == "googlevideo.com"
        || lower.ends_with(".googlevideo.com")
}

fn has_youtube_auth_cookie(cookies: &[(String, tauri::webview::Cookie<'_>)]) -> bool {
    cookies.iter().any(|(domain, c)| {
        is_youtube_domain(domain)
            && matches!(
                c.name(),
                "LOGIN_INFO"
                    | "SAPISID"
                    | "__Secure-3PAPISID"
                    | "__Secure-1PAPISID"
                    | "SID"
                    | "__Secure-3PSID"
                    | "__Secure-1PSID"
            )
            && !c.value().is_empty()
    })
}

fn normalize_netscape_domain(domain: &str, name: &str) -> (String, &'static str) {
    let trimmed = domain.trim();
    let bare = trimmed.trim_start_matches('.');
    // RFC 6265bis: __Host- cookies must always be host-only (no leading dot, include_subdomains=FALSE).
    if name.starts_with("__Host-") {
        return (bare.to_string(), "FALSE");
    }
    if trimmed.starts_with('.') {
        return (trimmed.to_string(), "TRUE");
    }
    // `cookie::Cookie::domain()` strips the leading dot from domain cookies (e.g. `.youtube.com`
    // becomes `youtube.com`). Without a leading dot and `TRUE`, yt-dlp/http.cookiejar treats them
    // as host-only and will NOT send them to `www.youtube.com` or `m.youtube.com`.
    let lower = bare.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "youtube.com" | "google.com" | "youtu.be" | "googlevideo.com"
    ) {
        return (format!(".{lower}"), "TRUE");
    }
    (trimmed.to_string(), "FALSE")
}

/// Repairs legacy managed `youtube-cookies.txt` files where apex domains (`youtube.com`,
/// `google.com`) were exported as host-only (`FALSE`), preventing yt-dlp from sending auth
/// cookies to `www.youtube.com`.
fn repair_netscape_cookies_file(path: &str) {
    let Ok(contents) = fs::read_to_string(path) else {
        return;
    };
    let mut changed = false;
    let mut out = String::with_capacity(contents.len() + 64);

    for raw_line in contents.lines() {
        let trimmed = raw_line.trim_end_matches('\r');
        let (prefix, body) = if let Some(rest) = trimmed.strip_prefix("#HttpOnly_") {
            ("#HttpOnly_", rest)
        } else {
            ("", trimmed)
        };

        if body.is_empty() || body.starts_with('#') {
            out.push_str(trimmed);
            out.push('\n');
            continue;
        }

        let cols: Vec<&str> = body.split('\t').collect();
        if cols.len() >= 7 {
            let (norm_domain, norm_subdomains) = normalize_netscape_domain(cols[0], cols[5]);
            if norm_domain != cols[0] || norm_subdomains != cols[1] {
                changed = true;
                out.push_str(prefix);
                out.push_str(&norm_domain);
                out.push('\t');
                out.push_str(norm_subdomains);
                for col in &cols[2..] {
                    out.push('\t');
                    out.push_str(col);
                }
                out.push('\n');
                continue;
            }
        }

        out.push_str(trimmed);
        out.push('\n');
    }

    if changed {
        let _ = fs::write(path, out);
    }
}

fn write_netscape_cookies_file(
    app: &AppHandle,
    cookies: &[(String, tauri::webview::Cookie<'_>)],
) -> Result<Option<String>, String> {
    let filtered: Vec<_> = cookies
        .iter()
        .filter(|(domain, _)| is_youtube_or_google_domain(domain))
        .collect();

    if filtered.is_empty() {
        return Ok(None);
    }

    let path = managed_cookies_file(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create the cookies folder: {error}"))?;
    }

    let mut out = String::from(
        "# Netscape HTTP Cookie File\n# https://curl.haxx.se/rfc/cookie_spec.html\n# Generated by Forest Download\n\n",
    );

    let mut seen = HashSet::new();
    for (raw_domain, c) in filtered {
        let path_str = c.path().unwrap_or("/");
        let name = c.name();
        let (domain, include_subdomains) = normalize_netscape_domain(raw_domain, name);
        let dedup_key = format!("{domain}\t{path_str}\t{name}");
        if !seen.insert(dedup_key) {
            continue;
        }

        let secure = if c.secure().unwrap_or(false) { "TRUE" } else { "FALSE" };
        let expires = c
            .expires_datetime()
            .map(|dt| dt.unix_timestamp().max(0))
            .unwrap_or(0);
        let prefix = if c.http_only().unwrap_or(false) {
            "#HttpOnly_"
        } else {
            ""
        };

        out.push_str(&format!(
            "{prefix}{domain}\t{include_subdomains}\t{path_str}\t{secure}\t{expires}\t{name}\t{}\n",
            c.value()
        ));
    }

    fs::write(&path, out).map_err(|error| format!("Could not save YouTube cookies: {error}"))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

fn collect_and_save_webview_cookies(
    app: &AppHandle,
    window: &WebviewWindow,
    require_auth: bool,
) -> Result<Option<String>, String> {
    let mut tagged_cookies: Vec<(String, tauri::webview::Cookie<'_>)> = Vec::new();

    if let Ok(global_cookies) = window.cookies() {
        for c in global_cookies {
            let domain = c.domain().unwrap_or("").to_string();
            if !domain.is_empty() {
                tagged_cookies.push((domain, c));
            }
        }
    }

    let target_urls = [
        ("https://www.youtube.com/", ".youtube.com"),
        ("https://m.youtube.com/", ".youtube.com"),
        ("https://accounts.google.com/", ".google.com"),
        ("https://www.google.com/", ".google.com"),
    ];

    for (raw_url, fallback_domain) in target_urls {
        if let Ok(parsed) = Url::parse(raw_url) {
            if let Ok(url_cookies) = window.cookies_for_url(parsed) {
                for c in url_cookies {
                    let domain = c
                        .domain()
                        .filter(|d| !d.is_empty())
                        .unwrap_or(fallback_domain)
                        .to_string();
                    tagged_cookies.push((domain, c));
                }
            }
        }
    }

    if require_auth && !has_youtube_auth_cookie(&tagged_cookies) {
        return Ok(None);
    }

    let Some(saved_path) = write_netscape_cookies_file(app, &tagged_cookies)? else {
        return Ok(None);
    };

    let state = app.state::<Running>();
    let proxy = current_proxy(&state);
    save_settings_file(app, proxy, Some(saved_path.clone()))?;
    if let Ok(mut guard) = state.cookies_file.lock() {
        *guard = Some(saved_path.clone());
    }
    let _ = app.emit("youtube-cookies-updated", saved_path.clone());
    Ok(Some(saved_path))
}

#[tauri::command]
async fn open_youtube_login(app: AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window("youtube-login") {
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let login_url = Url::parse(
        "https://accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/",
    )
    .map_err(|error| format!("Invalid YouTube login URL: {error}"))?;

    let app_for_load = app.clone();
    let saved_once = Arc::new(AtomicBool::new(false));
    let saved_for_load = Arc::clone(&saved_once);

    let window = WebviewWindowBuilder::new(&app, "youtube-login", WebviewUrl::External(login_url))
        .title("Sign in to YouTube — Forest Download")
        .inner_size(540.0, 720.0)
        .center()
        .background_color(tauri::window::Color(11, 31, 22, 255))
        .on_page_load(move |win, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            let host = payload.url().host_str().unwrap_or("");
            if (host == "www.youtube.com" || host == "m.youtube.com" || host == "youtube.com")
                && !saved_for_load.load(Ordering::Relaxed)
            {
                let app_bg = app_for_load.clone();
                let win_bg = win.clone();
                let saved_bg = Arc::clone(&saved_for_load);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    if saved_bg.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Ok(Some(_)) = collect_and_save_webview_cookies(&app_bg, &win_bg, true) {
                        saved_bg.store(true, Ordering::Relaxed);
                        let _ = win_bg.close();
                    }
                });
            }
        })
        .build()
        .map_err(|error| format!("Could not open YouTube sign-in window: {error}"))?;

    let app_for_poll = app.clone();
    let win_for_poll = window.clone();
    let saved_for_poll = Arc::clone(&saved_once);
    std::thread::spawn(move || {
        for _ in 0..180 {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            if saved_for_poll.load(Ordering::Relaxed) {
                break;
            }
            if app_for_poll.get_webview_window("youtube-login").is_none() {
                break;
            }
            if let Ok(Some(_)) = collect_and_save_webview_cookies(&app_for_poll, &win_for_poll, true) {
                saved_for_poll.store(true, Ordering::Relaxed);
                let _ = win_for_poll.close();
                break;
            }
        }
    });

    Ok(())
}

#[tauri::command]
async fn sync_youtube_login_cookies(app: AppHandle) -> Result<String, String> {
    let window = app
        .get_webview_window("youtube-login")
        .ok_or_else(|| "YouTube sign-in window is not open.".to_string())?;
    let saved = collect_and_save_webview_cookies(&app, &window, false)?
        .ok_or_else(|| "No YouTube cookies found yet. Finish signing in first.".to_string())?;
    let _ = window.close();
    Ok(saved)
}

fn is_ssl_cert_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("certificate_verify_failed")
        || lower.contains("certificateverifyerror")
        || lower.contains("self-signed certificate")
        || lower.contains("self signed certificate")
        || lower.contains("unable to get local issuer certificate")
        || (lower.contains("ssl:") && lower.contains("certificate"))
}

fn first_error_line(stderr: &[u8], fallback: &str) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with("ERROR:"))
        .or_else(|| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .unwrap_or(fallback)
        .to_string()
}

/// Runs yt-dlp and captures its output. If a corporate proxy or antivirus
/// injects a self-signed certificate that Python's CA bundle rejects, retries
/// once with `--no-check-certificates` and remembers that for this session.
fn run_ytdlp_capture(
    ytdlp: &str,
    args: &[String],
    url: &str,
    proxy: Option<&str>,
    relax_ssl: &Arc<AtomicBool>,
    context: &str,
) -> Result<std::process::Output, String> {
    let already_relaxed = relax_ssl.load(Ordering::Relaxed);
    let run = |skip_cert_check: bool| {
        let mut command = base_command(ytdlp);
        command.args(args);
        if let Some(proxy_url) = proxy {
            command.arg("--proxy").arg(proxy_url);
        }
        if skip_cert_check {
            command.arg("--no-check-certificates");
        }
        command
            .arg("--")
            .arg(url)
            .output()
            .map_err(|error| format!("{context}: {error}"))
    };

    let output = run(already_relaxed)?;
    if !output.status.success() && !already_relaxed {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if is_ssl_cert_error(&stderr) {
            relax_ssl.store(true, Ordering::Relaxed);
            return run(true);
        }
    }
    Ok(output)
}

/// Tracks progress and errors of one download run.
#[derive(Default)]
pub(crate) struct DownloadLog {
    pub(crate) current_index: Option<u32>,
    pub(crate) total: Option<u32>,
    pub(crate) last_error: Option<String>,
    pub(crate) failures: Vec<String>,
    pub(crate) speed_sum: f64,
    pub(crate) speed_samples: u32,
    pub(crate) max_bytes: u64,
}

pub(crate) fn base_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn executable_name(program: &str) -> String {
    if cfg!(windows) {
        format!("{program}.exe")
    } else {
        program.to_string()
    }
}

fn tools_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|path| path.join("tools"))
        .map_err(|error| format!("Could not find the app data folder: {error}"))
}

/// Prefer YtGrab-managed tools, then anything the user already has installed.
fn resolve(app: &AppHandle, program: &str) -> Option<String> {
    if let Ok(directory) = tools_dir(app) {
        let managed = directory.join(executable_name(program));
        if managed.is_file() {
            return Some(managed.to_string_lossy().into_owned());
        }
    }

    let version_arg = if program == "ffmpeg" {
        "-version"
    } else {
        "--version"
    };
    if base_command(program)
        .arg(version_arg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
    {
        #[cfg(windows)]
        if let Ok(output) = base_command("where.exe")
            .arg(executable_name(program))
            .output()
        {
            if output.status.success() {
                if let Some(path) = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(str::trim)
                    .find(|path| Path::new(path).is_file())
                {
                    return Some(path.to_string());
                }
            }
        }
        return Some(program.to_string());
    }

    // winget shims may not reach an app that was open while the tool was installed.
    let shim = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)?
        .join("Microsoft")
        .join("WinGet")
        .join("Links")
        .join(executable_name(program));
    shim.is_file().then(|| shim.to_string_lossy().into_owned())
}

fn version_of(app: &AppHandle, program: &str) -> Option<String> {
    let path = resolve(app, program)?;
    let version_arg = if program == "ffmpeg" {
        "-version"
    } else {
        "--version"
    };
    let output = base_command(&path).arg(version_arg).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    stdout
        .lines()
        .chain(stderr.lines())
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_string())
        .or_else(|| Some("installed".to_string()))
}

fn tool_status(app: &AppHandle) -> Tools {
    Tools {
        ytdlp: version_of(app, "yt-dlp"),
        ffmpeg: version_of(app, "ffmpeg"),
        deno: version_of(app, "deno"),
    }
}

#[tauri::command]
fn check_tools(app: AppHandle) -> Tools {
    tool_status(&app)
}

#[tauri::command]
fn default_folder(app: AppHandle) -> String {
    app.path()
        .download_dir()
        .or_else(|_| app.path().video_dir())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn emit_setup(app: &AppHandle, text: impl Into<String>) {
    let _ = app.emit("setup-progress", SetupProgress { text: text.into() });
}

fn download_file(
    client: &reqwest::blocking::Client,
    app: &AppHandle,
    url: &str,
    destination: &Path,
    label: &str,
) -> Result<(), String> {
    emit_setup(app, format!("Downloading {label}…"));
    let mut response = client
        .get(url)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|error| format!("Could not download {label}: {error}"))?;
    let expected = response.content_length();
    let mut file = File::create(destination)
        .map_err(|error| format!("Could not create the {label} file: {error}"))?;
    let mut buffer = [0_u8; 64 * 1024];
    let mut received = 0_u64;
    let mut last_reported = 0_u64;

    loop {
        let count = response
            .read(&mut buffer)
            .map_err(|error| format!("The {label} download was interrupted: {error}"))?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])
            .map_err(|error| format!("Could not save {label}: {error}"))?;
        received += count as u64;
        if let Some(total) = expected {
            let percent = received.saturating_mul(100) / total.max(1);
            let milestone = (percent / 10) * 10;
            if milestone >= last_reported + 10 {
                last_reported = milestone;
                emit_setup(app, format!("Downloading {label}… {milestone}%"));
            }
        }
    }
    Ok(())
}

fn extract_from_zip(archive_path: &Path, suffix: &str, destination: &Path) -> Result<(), String> {
    let file = File::open(archive_path).map_err(|error| error.to_string())?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("Invalid tool archive: {error}"))?;
    let index = (0..archive.len())
        .find(|index| {
            archive
                .by_index(*index)
                .map(|entry| entry.name().replace('\\', "/").ends_with(suffix))
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("{suffix} was not found in the downloaded archive."))?;
    let mut source = archive.by_index(index).map_err(|error| error.to_string())?;
    let mut output = File::create(destination).map_err(|error| error.to_string())?;
    std::io::copy(&mut source, &mut output).map_err(|error| error.to_string())?;
    Ok(())
}

fn replace_download(source: &Path, destination: &Path) -> Result<(), String> {
    if destination.is_file() {
        fs::remove_file(destination)
            .map_err(|error| format!("Could not replace {}: {error}", destination.display()))?;
    }
    fs::rename(source, destination)
        .map_err(|error| format!("Could not install {}: {error}", destination.display()))
}

fn install_tools(app: &AppHandle, proxy: Option<String>) -> Result<Tools, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("Automatic setup is currently available for 64-bit Windows only.".into());
    }

    let directory = tools_dir(app)?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the tools folder: {error}"))?;
    let mut client_builder = reqwest::blocking::Client::builder().user_agent("YtGrab/1.1");
    if let Some(proxy_url) = proxy.as_deref() {
        if proxy_url.starts_with("http://") || proxy_url.starts_with("https://") {
            let reqwest_proxy = reqwest::Proxy::all(proxy_url)
                .map_err(|error| format!("Invalid HTTP proxy setting: {error}"))?;
            client_builder = client_builder.proxy(reqwest_proxy);
        }
    }
    let client = client_builder.build().map_err(|error| error.to_string())?;

    let ytdlp_download = directory.join("yt-dlp.download");
    let ffmpeg_archive = directory.join("ffmpeg.download.zip");
    let deno_archive = directory.join("deno.download.zip");
    let needs_ffmpeg = resolve(app, "ffmpeg").is_none();
    let needs_deno = resolve(app, "deno").is_none();

    let result = (|| {
        // Always refresh yt-dlp. Extractor fixes are released frequently as
        // video sites change, while FFmpeg and Deno only need installing once.
        download_file(&client, app, YTDLP_URL, &ytdlp_download, "yt-dlp")?;
        replace_download(&ytdlp_download, &directory.join("yt-dlp.exe"))?;

        if needs_ffmpeg {
            download_file(&client, app, FFMPEG_URL, &ffmpeg_archive, "FFmpeg")?;
            emit_setup(app, "Unpacking FFmpeg…");
            extract_from_zip(
                &ffmpeg_archive,
                "/bin/ffmpeg.exe",
                &directory.join("ffmpeg.exe"),
            )?;
            extract_from_zip(
                &ffmpeg_archive,
                "/bin/ffprobe.exe",
                &directory.join("ffprobe.exe"),
            )?;
        }

        if needs_deno {
            download_file(&client, app, DENO_URL, &deno_archive, "the YouTube engine")?;
            emit_setup(app, "Unpacking the YouTube engine…");
            extract_from_zip(&deno_archive, "deno.exe", &directory.join("deno.exe"))?;
        }
        Ok::<(), String>(())
    })();

    // Archive cleanup is best-effort and scoped to the three setup temp files.
    let _ = fs::remove_file(&ytdlp_download);
    let _ = fs::remove_file(&ffmpeg_archive);
    let _ = fs::remove_file(&deno_archive);
    result?;

    if let Some(deno_exe) = resolve(app, "deno") {
        emit_setup(app, "Warming backup engines (YouTube.js & ytdl-core)…");
        fallback_engines::precache_deno_engines(&deno_exe, &directory, proxy.as_deref(), false);
    }

    emit_setup(app, "All 4 download engines are ready.");
    let status = tool_status(app);
    if status.ytdlp.is_none() || status.ffmpeg.is_none() || status.deno.is_none() {
        return Err("Setup finished, but one of the download tools could not start.".into());
    }
    Ok(status)
}

#[tauri::command]
async fn setup_tools(app: AppHandle, state: State<'_, Running>) -> Result<Tools, String> {
    let proxy = current_proxy(&state);
    tauri::async_runtime::spawn_blocking(move || install_tools(&app, proxy))
        .await
        .map_err(|error| format!("Setup task failed: {error}"))?
}

fn parse_opt_f64(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("na") || trimmed.eq_ignore_ascii_case("none") {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

fn parse_opt_u64(raw: &str) -> Option<u64> {
    parse_opt_f64(raw).map(|v| v.round() as u64)
}

pub(crate) fn emit_line(app: &AppHandle, job_id: &str, offset: u32, raw: &str) {
    let line = raw.trim_end();
    if line.is_empty() {
        return;
    }
    if let Some(rest) = line.strip_prefix("@@") {
        let mut parts = rest.split("@@");
        let percent = parts.next().unwrap_or("");
        let title = parts.next().unwrap_or("");
        let downloaded_bytes = parts.next().and_then(parse_opt_u64);
        let total_bytes = parts.next().and_then(parse_opt_u64);
        let speed = parts.next().and_then(parse_opt_f64);
        let eta = parts.next().and_then(parse_opt_u64);
        let value = percent
            .trim()
            .trim_end_matches('%')
            .parse::<f64>()
            .unwrap_or(0.0);
        let _ = app.emit(
            "progress",
            Progress {
                percent: Some(value),
                downloaded_bytes,
                total_bytes,
                speed,
                eta,
                ..Progress::new(job_id, "percent", title.trim())
            },
        );
        return;
    }
    if let Some(rest) = line.strip_prefix("[download] Downloading item ") {
        let mut parts = rest.split(" of ");
        let index = parts
            .next()
            .and_then(|value| value.trim().parse::<u32>().ok());
        let total = parts
            .next()
            .and_then(|value| value.trim().parse::<u32>().ok());
        if let (Some(index), Some(total)) = (index, total) {
            let _ = app.emit(
                "progress",
                Progress {
                    index: Some(offset + index),
                    total: Some(offset + total),
                    ..Progress::new(job_id, "item", line)
                },
            );
            return;
        }
    }
    let _ = app.emit("progress", Progress::new(job_id, "line", line));
}

/// Watches yt-dlp output: remembers which playlist item is active and
/// records every ERROR so failed videos can be shown to the user.
/// `offset` is how many items were skipped by a restart (0 on the first run).
pub(crate) fn track_line(
    app: &AppHandle,
    job_id: &str,
    offset: u32,
    log: &Arc<Mutex<DownloadLog>>,
    raw: &str,
) {
    let line = raw.trim();

    if let Some(rest) = line.strip_prefix("@@") {
        let mut parts = rest.split("@@");
        let _percent = parts.next();
        let _title = parts.next();
        let downloaded_bytes = parts.next().and_then(parse_opt_u64);
        let _total_bytes = parts.next();
        let speed = parts.next().and_then(parse_opt_f64);
        if let Ok(mut state) = log.lock() {
            if let Some(dl) = downloaded_bytes {
                state.max_bytes = state.max_bytes.max(dl);
            }
            if let Some(spd) = speed.filter(|s| *s > 0.0) {
                state.speed_sum += spd;
                state.speed_samples = state.speed_samples.saturating_add(1);
            }
        }
        return;
    }

    if let Some(rest) = line.strip_prefix("[download] Downloading item ") {
        let mut parts = rest.split(" of ");
        let index = parts.next().and_then(|v| v.trim().parse::<u32>().ok());
        let total = parts.next().and_then(|v| v.trim().parse::<u32>().ok());
        if let Ok(mut state) = log.lock() {
            if let Some(index) = index {
                state.current_index = Some(offset + index);
            }
            if let Some(total) = total {
                state.total = Some(offset + total);
            }
        }
        return;
    }

    if let Some(error) = line.strip_prefix("ERROR:") {
        let message = error.trim().to_string();
        let failed_index = match log.lock() {
            Ok(mut state) => {
                let label = match state.current_index {
                    Some(index) => format!("Video {index}: {message}"),
                    None => message.clone(),
                };
                state.failures.push(label);
                state.last_error = Some(message.clone());
                state.current_index
            }
            Err(_) => None,
        };
        let _ = app.emit(
            "progress",
            Progress {
                failed_index,
                ..Progress::new(job_id, "skipped", message)
            },
        );
    } else if line.contains("yt-dlp: error:") || line.contains("yt-dlp.exe: error:") {
        if let Ok(mut state) = log.lock() {
            if state.last_error.is_none() {
                state.last_error = Some(line.to_string());
            }
        }
    }
}

fn pick_thumbnail(value: &serde_json::Value) -> Option<String> {
    if let Some(url) = value
        .get("thumbnail")
        .and_then(|item| item.as_str())
        .filter(|item| !item.is_empty())
    {
        return Some(url.to_string());
    }
    value
        .get("thumbnails")
        .and_then(|items| items.as_array())
        .and_then(|items| {
            items
                .iter()
                .rev()
                .find_map(|thumb| {
                    thumb
                        .get("url")
                        .and_then(|url| url.as_str())
                        .filter(|url| url.starts_with("http"))
                        .map(String::from)
                })
        })
}

fn format_byte_size(format: &serde_json::Value, duration: f64) -> Option<u64> {
    format
        .get("filesize")
        .or_else(|| format.get("filesize_approx"))
        .and_then(|v| v.as_f64())
        .filter(|v| *v > 0.0)
        .or_else(|| {
            let tbr = format.get("tbr").and_then(|v| v.as_f64()).filter(|v| *v > 0.0)?;
            if duration > 0.0 {
                Some(tbr * duration * 125.0)
            } else {
                None
            }
        })
        .map(|v| v.round() as u64)
}

fn extract_format_sizes(value: &serde_json::Value, duration: f64) -> HashMap<String, u64> {
    let mut sizes = HashMap::new();
    let Some(formats) = value.get("formats").and_then(|f| f.as_array()) else {
        return sizes;
    };

    let mut best_audio_bytes: u64 = 0;
    for format in formats {
        let vcodec = format.get("vcodec").and_then(|v| v.as_str()).unwrap_or("");
        let acodec = format.get("acodec").and_then(|v| v.as_str()).unwrap_or("");
        if vcodec == "none" && !acodec.is_empty() && acodec != "none" {
            if let Some(bytes) = format_byte_size(format, duration) {
                if bytes > best_audio_bytes {
                    best_audio_bytes = bytes;
                }
            }
        }
    }
    if best_audio_bytes > 0 {
        sizes.insert("audio".to_string(), best_audio_bytes);
    }

    let canonical = [240_u32, 360, 480, 720, 1080];
    let mut best_overall: u64 = 0;

    for target in canonical {
        let mut chosen: Option<u64> = None;
        for format in formats {
            let Some(height) = format.get("height").and_then(|h| h.as_u64()).map(|h| h as u32) else {
                continue;
            };
            if height > target || height < target.saturating_sub(80) {
                continue;
            }
            let Some(bytes) = format_byte_size(format, duration) else {
                continue;
            };
            let acodec = format.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let total = if acodec == "none" {
                bytes.saturating_add(best_audio_bytes)
            } else {
                bytes
            };
            chosen = Some(chosen.map_or(total, |prev| prev.max(total)));
        }
        if let Some(total) = chosen {
            sizes.insert(target.to_string(), total);
            best_overall = best_overall.max(total);
        }
    }

    // Also compute "best" from the highest available video stream if larger than 1080p.
    for format in formats {
        if format.get("height").and_then(|h| h.as_u64()).is_none() {
            continue;
        }
        if let Some(bytes) = format_byte_size(format, duration) {
            let acodec = format.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let total = if acodec == "none" {
                bytes.saturating_add(best_audio_bytes)
            } else {
                bytes
            };
            best_overall = best_overall.max(total);
        }
    }
    if best_overall > 0 {
        sizes.insert("best".to_string(), best_overall);
    }

    sizes
}

fn inspect_url_sync(
    app: &AppHandle,
    url: &str,
    proxy: Option<&str>,
    cookies_file: Option<&str>,
    relax_ssl: &Arc<AtomicBool>,
) -> Result<MediaInfo, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Paste a valid YouTube link.")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Only http and https links can be inspected.".into());
    }

    let is_playlist = parsed
        .query_pairs()
        .any(|(key, value)| key == "list" && !value.is_empty())
        || parsed.path().contains("playlist");
    let ytdlp =
        resolve(app, "yt-dlp").ok_or("Set up the download engine before reading video details.")?;
    let mut args: Vec<String> = vec![
        "--ignore-config".into(),
        "--dump-single-json".into(),
        "--no-warnings".into(),
        "--retries".into(),
        "3".into(),
        "--extractor-retries".into(),
        "3".into(),
        "--socket-timeout".into(),
        "15".into(),
    ];
    if let Some(deno) = resolve(app, "deno") {
        args.push("--js-runtimes".into());
        args.push(format!("deno:{deno}"));
    }
    if let Some(cookies_path) = cookies_file {
        args.push("--cookies".into());
        args.push(cookies_path.to_string());
    }
    if is_playlist {
        args.push("--flat-playlist".into());
    } else {
        args.push("--no-playlist".into());
    }
    let output = run_ytdlp_capture(
        &ytdlp,
        &args,
        url,
        proxy,
        relax_ssl,
        "Could not read this link",
    )?;
    if !output.status.success() {
        return Err(first_error_line(
            &output.stderr,
            "Could not read this YouTube link.",
        ));
    }

    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "The download engine returned unreadable video details.".to_string())?;
    let entries = value.get("entries").and_then(|entries| entries.as_array());
    let first_entry = entries.and_then(|entries| entries.first());
    let mut heights: Vec<u32> = value
        .get("formats")
        .and_then(|formats| formats.as_array())
        .into_iter()
        .flatten()
        .filter_map(|format| {
            format
                .get("height")
                .and_then(|height| height.as_u64())
                .map(|height| height as u32)
        })
        .collect();
    heights.sort_unstable();
    heights.dedup();
    let canonical = [240_u32, 360, 480, 720, 1080];
    let available_heights = if is_playlist {
        canonical.to_vec()
    } else {
        canonical
            .into_iter()
            .filter(|height| heights.iter().any(|found| found >= height))
            .collect()
    };

    let duration_f64 = value
        .get("duration")
        .or_else(|| first_entry.and_then(|entry| entry.get("duration")))
        .and_then(|item| item.as_f64())
        .unwrap_or(0.0)
        .max(0.0);
    let duration = duration_f64 as u64;

    let video_count = if is_playlist {
        entries
            .map(|items| items.len() as u32)
            .filter(|count| *count > 0)
            .or_else(|| {
                value
                    .get("playlist_count")
                    .and_then(|count| count.as_u64())
                    .map(|count| count as u32)
            })
            .unwrap_or(1)
    } else {
        1
    };

    let total_duration = if is_playlist {
        let summed: u64 = entries
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.get("duration").and_then(|d| d.as_f64()))
            .map(|d| d.max(0.0) as u64)
            .sum();
        if summed > 0 {
            summed
        } else {
            duration.saturating_mul(video_count as u64)
        }
    } else {
        duration
    };

    let thumbnail = pick_thumbnail(&value)
        .or_else(|| first_entry.and_then(pick_thumbnail))
        .unwrap_or_default();

    let view_count = value
        .get("view_count")
        .or_else(|| first_entry.and_then(|entry| entry.get("view_count")))
        .and_then(|v| v.as_u64());

    let upload_date = value
        .get("upload_date")
        .and_then(|v| v.as_str())
        .filter(|s| s.len() == 8)
        .map(String::from);

    let format_sizes = if is_playlist {
        HashMap::new()
    } else {
        extract_format_sizes(&value, duration_f64)
    };

    let parsed_entries = if is_playlist {
        parse_playlist_entries(&value)
    } else {
        Vec::new()
    };

    Ok(MediaInfo {
        title: value
            .get("title")
            .and_then(|item| item.as_str())
            .unwrap_or("Untitled video")
            .to_string(),
        channel: value
            .get("channel")
            .or_else(|| value.get("uploader"))
            .or_else(|| first_entry.and_then(|entry| entry.get("channel")))
            .or_else(|| first_entry.and_then(|entry| entry.get("uploader")))
            .and_then(|item| item.as_str())
            .unwrap_or("YouTube")
            .to_string(),
        duration,
        thumbnail,
        is_playlist,
        available_heights,
        video_count,
        total_duration,
        view_count,
        upload_date,
        format_sizes,
        entries: parsed_entries,
    })
}

fn parse_playlist_entries(value: &serde_json::Value) -> Vec<PlaylistEntry> {
    value
        .get("entries")
        .and_then(|entries| entries.as_array())
        .map(|entries| {
            entries
                .iter()
                .enumerate()
                .map(|(position, entry)| {
                    let id = entry
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let raw_url = entry
                        .get("webpage_url")
                        .or_else(|| entry.get("url"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                        raw_url.to_string()
                    } else if !id.is_empty() {
                        format!("https://www.youtube.com/watch?v={id}")
                    } else {
                        raw_url.to_string()
                    };
                    let thumbnail = pick_thumbnail(entry).unwrap_or_else(|| {
                        if !id.is_empty() {
                            format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")
                        } else {
                            String::new()
                        }
                    });
                    let duration = entry
                        .get("duration")
                        .and_then(|d| d.as_f64())
                        .unwrap_or(0.0)
                        .max(0.0) as u64;
                    let channel = entry
                        .get("channel")
                        .or_else(|| entry.get("uploader"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let view_count = entry.get("view_count").and_then(|v| v.as_u64());
                    PlaylistEntry {
                        index: position as u32 + 1,
                        id,
                        url,
                        title: entry
                            .get("title")
                            .and_then(|title| title.as_str())
                            .unwrap_or("Untitled video")
                            .to_string(),
                        duration,
                        thumbnail,
                        channel,
                        view_count,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
async fn inspect_url(
    app: AppHandle,
    state: State<'_, Running>,
    url: String,
) -> Result<MediaInfo, String> {
    let relax_ssl = state.relax_ssl.clone();
    let proxy = current_proxy(&state);
    let cookies = current_cookies(&state);
    tauri::async_runtime::spawn_blocking(move || {
        inspect_url_sync(&app, &url, proxy.as_deref(), cookies.as_deref(), &relax_ssl)
    })
    .await
    .map_err(|error| format!("Video inspection failed: {error}"))?
}

/// Returns every video title in a playlist, in order (index starts at 1).
fn list_playlist_sync(
    app: &AppHandle,
    url: &str,
    proxy: Option<&str>,
    cookies_file: Option<&str>,
    relax_ssl: &Arc<AtomicBool>,
) -> Result<Vec<PlaylistEntry>, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Paste a valid playlist link.")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Only http and https links can be inspected.".into());
    }
    let ytdlp =
        resolve(app, "yt-dlp").ok_or("Set up the download engine before reading the playlist.")?;
    let mut args: Vec<String> = vec![
        "--ignore-config".into(),
        "--flat-playlist".into(),
        "--dump-single-json".into(),
        "--no-warnings".into(),
        "--retries".into(),
        "3".into(),
        "--extractor-retries".into(),
        "3".into(),
        "--socket-timeout".into(),
        "15".into(),
    ];
    if let Some(deno) = resolve(app, "deno") {
        args.push("--js-runtimes".into());
        args.push(format!("deno:{deno}"));
    }
    if let Some(cookies_path) = cookies_file {
        args.push("--cookies".into());
        args.push(cookies_path.to_string());
    }
    let output = run_ytdlp_capture(
        &ytdlp,
        &args,
        url,
        proxy,
        relax_ssl,
        "Could not read this playlist",
    )?;
    if !output.status.success() {
        return Err(first_error_line(
            &output.stderr,
            "Could not read this playlist.",
        ));
    }

    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "The download engine returned an unreadable playlist.".to_string())?;
    Ok(parse_playlist_entries(&value))
}

#[tauri::command]
async fn list_playlist(
    app: AppHandle,
    state: State<'_, Running>,
    url: String,
) -> Result<Vec<PlaylistEntry>, String> {
    let relax_ssl = state.relax_ssl.clone();
    let proxy = current_proxy(&state);
    let cookies = current_cookies(&state);
    tauri::async_runtime::spawn_blocking(move || {
        list_playlist_sync(&app, &url, proxy.as_deref(), cookies.as_deref(), &relax_ssl)
    })
    .await
    .map_err(|error| format!("Playlist reading failed: {error}"))?
}

fn validate_request(
    url: &str,
    mode: &str,
    quality: &str,
    audio_format: &str,
    folder: &str,
) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Paste a valid video or playlist link.")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Only http and https links can be downloaded.".into());
    }
    if !matches!(mode, "audio" | "video") {
        return Err("Choose audio or video format.".into());
    }
    let allowed = if mode == "audio" {
        matches!(quality, "best" | "320" | "256" | "192" | "128")
    } else {
        matches!(quality, "best" | "1080" | "720" | "480" | "360" | "240")
    };
    if !allowed {
        return Err("Choose one of the available quality options.".into());
    }
    if folder.trim().is_empty() {
        return Err("Choose a download folder.".into());
    }
    if mode == "audio" && !matches!(audio_format, "mp3" | "m4a" | "wav" | "opus") {
        return Err("Choose one of the available audio formats.".into());
    }
    Ok(())
}

fn playlist_folder_name(title: &str) -> String {
    let mut name: String = title
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .take(120)
        .collect();
    name = name
        .trim_matches(|character| character == ' ' || character == '.')
        .to_string();
    if name.is_empty() {
        name = "Playlist".to_string();
    }
    let upper = name.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        name.push_str(" playlist");
    }
    name
}

/// Reader threads of one yt-dlp run.
struct Attempt {
    stdout_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
}

fn spawn_reader<R: Read + Send + 'static>(
    stream: Option<R>,
    app: &AppHandle,
    log: &Arc<Mutex<DownloadLog>>,
    job_id: &str,
    offset: u32,
) -> Option<JoinHandle<()>> {
    stream.map(|stream| {
        let app = app.clone();
        let log = log.clone();
        let job_id = job_id.to_string();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                track_line(&app, &job_id, offset, &log, &line);
                emit_line(&app, &job_id, offset, &line);
            }
        })
    })
}

/// Starts yt-dlp. `start_at` is the 1-based playlist item to begin from.
fn spawn_attempt(
    app: &AppHandle,
    children: &Arc<Mutex<HashMap<String, Child>>>,
    log: &Arc<Mutex<DownloadLog>>,
    job_id: &str,
    ytdlp: &str,
    args: &[String],
    url: &str,
    start_at: u32,
) -> Result<Attempt, String> {
    let offset = start_at.saturating_sub(1);
    let mut command = base_command(ytdlp);
    command.args(args);
    if start_at > 1 {
        command.arg("--playlist-items").arg(format!("{start_at}:"));
    }
    let mut child = command
        .arg("--")
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start yt-dlp: {error}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Ok(mut state) = log.lock() {
        state.current_index = None;
    }
    children
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .insert(job_id.to_string(), child);

    Ok(Attempt {
        stdout_thread: spawn_reader(stdout, app, log, job_id, offset),
        stderr_thread: spawn_reader(stderr, app, log, job_id, offset),
    })
}

/// Blocks until the job's yt-dlp process exits. Returns None if the job vanished.
pub(crate) fn wait_for_exit(
    children: &Arc<Mutex<HashMap<String, Child>>>,
    job_id: &str,
) -> Option<std::io::Result<ExitStatus>> {
    loop {
        {
            let mut guard = children.lock().ok()?;
            match guard.get_mut(job_id) {
                Some(child) => match child.try_wait() {
                    Ok(Some(status)) => {
                        guard.remove(job_id);
                        return Some(Ok(status));
                    }
                    Ok(None) => {}
                    Err(error) => {
                        guard.remove(job_id);
                        return Some(Err(error));
                    }
                },
                None => return None,
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(180));
    }
}

fn build_fallback_args(
    base_args: &[String],
    stage: usize,
    audio: bool,
) -> Option<(&'static str, Vec<String>)> {
    match stage {
        1 => {
            let mut next = base_args.to_vec();
            next.extend([
                "--extractor-args".into(),
                "youtube:player_client=android,ios".into(),
            ]);
            Some((
                "[Engine 1/4 · yt-dlp] Retrying with Android/iOS player client…",
                next,
            ))
        }
        2 => {
            let mut next = base_args.to_vec();
            next.extend([
                "--extractor-args".into(),
                "youtube:player_client=tv_embedded,mweb".into(),
                "--force-ipv4".into(),
            ]);
            Some((
                "[Engine 1/4 · yt-dlp] Retrying with embedded player over IPv4…",
                next,
            ))
        }
        _ => {
            let _ = audio;
            None
        }
    }
}

#[tauri::command]
fn start_download(
    app: AppHandle,
    state: State<'_, Running>,
    job_id: String,
    url: String,
    mode: String,
    quality: String,
    audio_format: String,
    folder: String,
    is_playlist: bool,
    playlist_title: String,
    start_index: Option<u32>,
    item_index: Option<u32>,
) -> Result<String, String> {
    validate_request(&url, &mode, &quality, &audio_format, &folder)?;
    if state
        .children
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .contains_key(&job_id)
    {
        return Err("This download is already running.".into());
    }

    let ytdlp = resolve(&app, "yt-dlp").ok_or("The download engine is not set up yet.")?;
    let ffmpeg = resolve(&app, "ffmpeg").ok_or("FFmpeg is not available. Run setup first.")?;
    let deno =
        resolve(&app, "deno").ok_or("The YouTube engine is not available. Run setup first.")?;
    let audio = mode == "audio";
    let in_playlist_folder = (is_playlist || item_index.is_some()) && !playlist_title.trim().is_empty();
    let base_destination = PathBuf::from(&folder);
    let destination = if in_playlist_folder {
        base_destination.join(playlist_folder_name(&playlist_title))
    } else {
        base_destination
    };
    fs::create_dir_all(&destination)
        .map_err(|error| format!("Could not create the download folder: {error}"))?;
    if in_playlist_folder {
        fs::write(destination.join(PLAYLIST_MARKER), playlist_title.as_bytes())
            .map_err(|error| format!("Could not prepare the playlist folder: {error}"))?;
    }

    let filename = if let Some(idx) = item_index {
        if audio {
            format!("{idx:02} - %(title)s.%(ext)s")
        } else {
            format!("{idx:02} - %(title)s [%(height)sp].%(ext)s")
        }
    } else if audio {
        "%(playlist_index&{} - |)s%(title)s.%(ext)s".to_string()
    } else {
        "%(playlist_index&{} - |)s%(title)s [%(height)sp].%(ext)s".to_string()
    };
    let output = destination.join(filename).to_string_lossy().into_owned();

    let tools_directory = tools_dir(&app)?;
    let proxy_setting = current_proxy(&state);
    let cookies_setting = current_cookies(&state);
    let ffmpeg_for_fallback = ffmpeg.clone();
    let deno_for_fallback = deno.clone();

    // Every yt-dlp argument except the playlist range and the URL, so a
    // stopped playlist can be restarted from the next item.
    let mut args: Vec<String> = vec![
        "--ignore-config".into(),
        "--progress-template".into(),
        PROGRESS_TEMPLATE.into(),
        "--output".into(),
        output,
        "--ffmpeg-location".into(),
        ffmpeg,
        "--js-runtimes".into(),
        format!("deno:{deno}"),
        "--concurrent-fragments".into(),
        "8".into(),
        "--http-chunk-size".into(),
        "10M".into(),
        "--buffer-size".into(),
        "16K".into(),
        "--retries".into(),
        "4".into(),
        "--fragment-retries".into(),
        "4".into(),
        "--extractor-retries".into(),
        "2".into(),
        "--retry-sleep".into(),
        "1".into(),
        "--socket-timeout".into(),
        "20".into(),
        "--newline".into(),
        "--no-colors".into(),
        "--continue".into(),
        "--embed-metadata".into(),
        "--embed-thumbnail".into(),
    ];
    if is_playlist && item_index.is_none() {
        args.push("--ignore-errors".into());
    }
    if let Some(ref proxy_url) = proxy_setting {
        args.push("--proxy".into());
        args.push(proxy_url.clone());
    }
    if let Some(ref cookies_path) = cookies_setting {
        args.push("--cookies".into());
        args.push(cookies_path.clone());
    }
    if cfg!(windows) {
        args.push("--windows-filenames".into());
    }
    if item_index.is_some() || !is_playlist {
        args.push("--no-playlist".into());
    }
    if state.relax_ssl.load(Ordering::Relaxed) {
        args.push("--no-check-certificates".into());
    }
    if audio {
        let audio_quality = match quality.as_str() {
            "best" => "0".to_string(),
            bitrate => format!("{bitrate}K"),
        };
        args.extend([
            "--extract-audio".to_string(),
            "--audio-format".to_string(),
            audio_format,
            "--audio-quality".to_string(),
            audio_quality,
        ]);
    } else {
        let format_selector = if quality == "best" {
            "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best"
                .to_string()
        } else {
            format!("bestvideo[height<={quality}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<={quality}]+bestaudio/best[height<={quality}][ext=mp4]/best[height<={quality}]")
        };
        args.extend([
            "--format".to_string(),
            format_selector,
            "--merge-output-format".to_string(),
            "mp4".to_string(),
        ]);
    }

    let download_log = Arc::new(Mutex::new(DownloadLog::default()));
    state
        .cancelled
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .remove(&job_id);
    let initial_start = start_index.unwrap_or(1).max(1);
    let single_track = !is_playlist || item_index.is_some();
    let ranked = ranked_engine_ids(&state.engine_stats);
    let start_with_ytdlp = !single_track || ranked.first().copied() == Some("yt-dlp");

    let first = if start_with_ytdlp {
        Some(spawn_attempt(
            &app,
            &state.children,
            &download_log,
            &job_id,
            &ytdlp,
            &args,
            &url,
            initial_start,
        )?)
    } else {
        None
    };

    let base_args = args.clone();
    let children = state.children.clone();
    let cancelled = state.cancelled.clone();
    let paused = state.paused.clone();
    let relax_ssl = state.relax_ssl.clone();
    let engine_stats = state.engine_stats.clone();
    let watcher_job_id = job_id.clone();
    let destination_for_watcher = destination.clone();
    let mode_for_watcher = mode.clone();
    let quality_for_watcher = quality.clone();
    let audio_format_for_watcher = if audio {
        output_audio_format_clone(&args)
    } else {
        String::from("mp3")
    };
    std::thread::spawn(move || {
        let job_id = watcher_job_id;
        let check_cancelled = || {
            cancelled
                .lock()
                .map(|set| set.contains(&job_id))
                .unwrap_or(false)
        };
        let check_paused = || {
            paused
                .lock()
                .map(|set| set.contains(&job_id))
                .unwrap_or(false)
        };

        let sample_speed = |log: &Arc<Mutex<DownloadLog>>, elapsed_secs: f64| -> Option<f64> {
            log.lock().ok().and_then(|g| {
                if g.speed_samples > 0 {
                    Some(g.speed_sum / g.speed_samples as f64)
                } else if g.max_bytes > 0 && elapsed_secs > 0.1 {
                    Some(g.max_bytes as f64 / elapsed_secs)
                } else {
                    None
                }
            })
        };

        let run_ytdlp_pipeline = |initial_attempt: Option<Attempt>,
                                  rank_pos: usize,
                                  args_in: Vec<String>,
                                  base_args_in: Vec<String>|
         -> Result<std::process::ExitStatus, String> {
            let started = std::time::Instant::now();
            if initial_attempt.is_none() {
                let _ = app.emit(
                    "progress",
                    Progress::new(
                        &job_id,
                        "line",
                        format!("[Engine {rank_pos}/4 · yt-dlp] Using yt-dlp engine…"),
                    ),
                );
            }
            if let Ok(mut g) = download_log.lock() {
                g.last_error = None;
                g.failures.clear();
                g.speed_sum = 0.0;
                g.speed_samples = 0;
                g.max_bytes = 0;
            }
            let mut args = args_in;
            let mut base_args = base_args_in;
            let mut attempt = match initial_attempt {
                Some(a) => a,
                None => spawn_attempt(
                    &app,
                    &children,
                    &download_log,
                    &job_id,
                    &ytdlp,
                    &args,
                    &url,
                    initial_start,
                )?,
            };
            let mut retried_ssl = args.iter().any(|arg| arg == "--no-check-certificates");
            let mut fallback_stage: usize = 0;

            let result = loop {
                let Some(result) = wait_for_exit(&children, &job_id) else {
                    return Err("Download was stopped.".into());
                };
                if let Some(thread) = attempt.stdout_thread.take() {
                    let _ = thread.join();
                }
                if let Some(thread) = attempt.stderr_thread.take() {
                    let _ = thread.join();
                }

                let was_cancelled = check_cancelled();
                let was_paused = check_paused();
                let succeeded = matches!(&result, Ok(status) if status.success());

                if !was_cancelled && !was_paused && !succeeded && !retried_ssl {
                    let ssl_failed = download_log
                        .lock()
                        .map(|log| {
                            log.last_error
                                .as_deref()
                                .is_some_and(is_ssl_cert_error)
                        })
                        .unwrap_or(false);
                    if ssl_failed {
                        retried_ssl = true;
                        relax_ssl.store(true, Ordering::Relaxed);
                        args.push("--no-check-certificates".into());
                        base_args.push("--no-check-certificates".into());
                        if let Ok(mut log) = download_log.lock() {
                            log.last_error = None;
                            log.failures.clear();
                        }
                        if let Ok(next) = spawn_attempt(
                            &app,
                            &children,
                            &download_log,
                            &job_id,
                            &ytdlp,
                            &args,
                            &url,
                            initial_start,
                        ) {
                            attempt = next;
                            continue;
                        }
                    }
                }

                // Try alternate yt-dlp player clients before switching engines.
                if !was_cancelled && !was_paused && !succeeded && fallback_stage < 2 {
                    let perm = download_log
                        .lock()
                        .ok()
                        .and_then(|g| g.last_error.clone());
                    if !fallback_engines::is_permanent_failure(perm.as_deref()) {
                        fallback_stage += 1;
                        if let Some((status_msg, next_args)) =
                            build_fallback_args(&base_args, fallback_stage, audio)
                        {
                            let _ =
                                app.emit("progress", Progress::new(&job_id, "line", status_msg));
                            args = next_args;
                            if let Ok(mut log) = download_log.lock() {
                                log.last_error = None;
                                log.failures.clear();
                            }
                            if let Ok(next) = spawn_attempt(
                                &app,
                                &children,
                                &download_log,
                                &job_id,
                                &ytdlp,
                                &args,
                                &url,
                                initial_start,
                            ) {
                                attempt = next;
                                continue;
                            }
                        }
                    }
                }

                // yt-dlp died before the last playlist item: restart from the next one.
                if is_playlist && !was_cancelled && !was_paused && !succeeded {
                    let (last, total) = download_log
                        .lock()
                        .map(|log| (log.current_index, log.total))
                        .unwrap_or((None, None));
                    let reached_end = total.is_some_and(|count| last.unwrap_or(0) >= count);
                    if let Some(last) = last {
                        if !reached_end {
                            if let Ok(next) = spawn_attempt(
                                &app,
                                &children,
                                &download_log,
                                &job_id,
                                &ytdlp,
                                &args,
                                &url,
                                last + 1,
                            ) {
                                attempt = next;
                                continue;
                            }
                        }
                    }
                }
                break result;
            };

            let elapsed = started.elapsed();
            let succeeded = matches!(&result, Ok(status) if status.success());
            let err_text = download_log
                .lock()
                .ok()
                .and_then(|g| g.last_error.clone());
            if !check_cancelled() && !check_paused() {
                if succeeded {
                    record_engine_outcome(
                        &app,
                        &engine_stats,
                        "yt-dlp",
                        true,
                        sample_speed(&download_log, elapsed.as_secs_f64()),
                        elapsed.as_secs_f64() * 1000.0,
                    );
                } else if !fallback_engines::is_permanent_failure(err_text.as_deref()) {
                    record_engine_outcome(
                        &app,
                        &engine_stats,
                        "yt-dlp",
                        false,
                        None,
                        elapsed.as_secs_f64() * 1000.0,
                    );
                }
            }

            result.map_err(|e| format!("yt-dlp failed: {e}"))
        };

        let mut winning_engine: Option<&'static str> = None;
        let mut engine_errors: Vec<String> = Vec::new();
        let mut ytdlp_result: Option<Result<std::process::ExitStatus, String>> = None;

        if single_track {
            let fb_ctx = fallback_engines::FallbackContext {
                app: app.clone(),
                children: children.clone(),
                cancelled: cancelled.clone(),
                paused: paused.clone(),
                job_id: job_id.clone(),
                url: url.clone(),
                mode: mode_for_watcher,
                quality: quality_for_watcher,
                audio_format: audio_format_for_watcher,
                destination: destination_for_watcher,
                item_index,
                ffmpeg: ffmpeg_for_fallback,
                deno: deno_for_fallback,
                tools_dir: tools_directory,
                proxy: proxy_setting,
                cookies_file: cookies_setting,
                relax_ssl: relax_ssl.load(Ordering::Relaxed),
            };

            let mut first_attempt = first;
            for (idx, engine_id) in ranked.iter().enumerate() {
                if check_cancelled() || check_paused() {
                    break;
                }
                let rank_pos = idx + 1;
                if *engine_id == "yt-dlp" {
                    let res = run_ytdlp_pipeline(
                        first_attempt.take(),
                        rank_pos,
                        args.clone(),
                        base_args.clone(),
                    );
                    let ok = matches!(&res, Ok(status) if status.success());
                    if ok {
                        winning_engine = Some("yt-dlp");
                        ytdlp_result = Some(res);
                        break;
                    }
                    let err_msg = download_log
                        .lock()
                        .ok()
                        .and_then(|g| g.last_error.clone())
                        .or_else(|| res.as_ref().err().cloned())
                        .unwrap_or_else(|| "yt-dlp exited with an error".into());
                    let is_perm = fallback_engines::is_permanent_failure(Some(&err_msg));
                    engine_errors.push(format!("yt-dlp: {err_msg}"));
                    ytdlp_result = Some(res);
                    if is_perm {
                        break;
                    }
                } else {
                    let started = std::time::Instant::now();
                    match fallback_engines::run_fallback_engine(
                        &fb_ctx,
                        engine_id,
                        rank_pos,
                        &download_log,
                    ) {
                        Ok(engine_name) => {
                            let elapsed = started.elapsed();
                            record_engine_outcome(
                                &app,
                                &engine_stats,
                                engine_id,
                                true,
                                sample_speed(&download_log, elapsed.as_secs_f64()),
                                elapsed.as_secs_f64() * 1000.0,
                            );
                            winning_engine = Some(engine_name);
                            break;
                        }
                        Err(err) => {
                            let elapsed = started.elapsed();
                            let is_perm = fallback_engines::is_permanent_failure(Some(&err));
                            if !check_cancelled() && !check_paused() && !is_perm {
                                record_engine_outcome(
                                    &app,
                                    &engine_stats,
                                    engine_id,
                                    false,
                                    None,
                                    elapsed.as_secs_f64() * 1000.0,
                                );
                            }
                            engine_errors.push(format!("{}: {err}", engine_display_name(engine_id)));
                            if is_perm {
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            let res = run_ytdlp_pipeline(first, 1, args, base_args);
            if matches!(&res, Ok(status) if status.success()) {
                winning_engine = Some("yt-dlp");
            }
            ytdlp_result = Some(res);
        }

        let was_cancelled = cancelled
            .lock()
            .map(|mut set| set.remove(&job_id))
            .unwrap_or(false);
        let was_paused = paused
            .lock()
            .map(|mut set| set.remove(&job_id))
            .unwrap_or(false);
        let (last_error, failures, total, last_index) = download_log
            .lock()
            .map(|log| {
                (
                    log.last_error.clone(),
                    log.failures.clone(),
                    log.total,
                    log.current_index,
                )
            })
            .unwrap_or((None, Vec::new(), None, None));

        // Did yt-dlp get as far as the last item?
        let reached_end =
            !is_playlist || total.is_some_and(|count| last_index.unwrap_or(0) >= count);
        // Everything failed (or a single video failed) => real error.
        let all_failed = !is_playlist || total.map_or(true, |count| failures.len() as u32 >= count);

        let (kind, text, failed) = if was_paused {
            ("paused", "Paused".to_string(), None)
        } else if was_cancelled {
            (
                "cancelled",
                "Stopped. Completed files were kept.".to_string(),
                None,
            )
        } else if let Some(engine_name) = winning_engine {
            if engine_name == "yt-dlp" {
                ("done", "Saved via yt-dlp.".to_string(), None)
            } else {
                ("done", format!("Saved via {engine_name}."), None)
            }
        } else if !is_playlist && !engine_errors.is_empty() {
            (
                "error",
                format!("Download failed: {}", engine_errors.join(" | ")),
                None,
            )
        } else {
            match ytdlp_result {
                Some(Ok(status)) if status.success() => {
                    ("done", "Your download is ready.".to_string(), None)
                }
                // Reached the end, only some videos failed => finish and list them.
                Some(Ok(_)) if !failures.is_empty() && !all_failed && reached_end => (
                    "done",
                    format!(
                        "Finished. {} video(s) were skipped because of errors.",
                        failures.len()
                    ),
                    Some(failures),
                ),
                Some(Ok(status)) => {
                    let detail = if !engine_errors.is_empty() {
                        engine_errors.join(" | ")
                    } else {
                        last_error.unwrap_or_else(|| {
                            format!("All 4 engines failed (last status: {status}).")
                        })
                    };
                    ("error", format!("Download failed: {detail}"), None)
                }
                Some(Err(error)) => {
                    let detail = if !engine_errors.is_empty() {
                        engine_errors.join(" | ")
                    } else {
                        error
                    };
                    ("error", format!("Download failed: {detail}"), None)
                }
                None => (
                    "error",
                    format!(
                        "Download failed: {}",
                        if engine_errors.is_empty() {
                            last_error.unwrap_or_else(|| "All 4 engines failed.".into())
                        } else {
                            engine_errors.join(" | ")
                        }
                    ),
                    None,
                ),
            }
        };
        let _ = app.emit(
            "progress",
            Progress {
                failed,
                ..Progress::new(&job_id, kind, text)
            },
        );
    });
    Ok(destination.to_string_lossy().into_owned())
}

fn output_audio_format_clone(args: &[String]) -> String {
    args.windows(2)
        .find_map(|pair| (pair[0] == "--audio-format").then(|| pair[1].clone()))
        .unwrap_or_else(|| "mp3".to_string())
}

#[tauri::command]
fn list_playlist_files(playlist_path: String) -> Result<Vec<PlaylistFile>, String> {
    let dir = PathBuf::from(&playlist_path);
    if !dir.is_dir() {
        return Err("This playlist folder could not be found on disk.".into());
    }
    let mut files = Vec::new();
    let entries =
        fs::read_dir(&dir).map_err(|error| format!("Could not read playlist folder: {error}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
            continue;
        };
        if name == PLAYLIST_MARKER || name.ends_with(".part") || name.ends_with(".ytdl") {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        let modified_ms = meta
            .modified()
            .or_else(|_| meta.created())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as u64);
        files.push(PlaylistFile {
            name,
            path: path.to_string_lossy().into_owned(),
            size: meta.len(),
            modified_ms,
        });
    }
    files.sort_by(|a, b| {
        let num_a = a
            .name
            .split(" - ")
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok());
        let num_b = b
            .name
            .split(" - ")
            .next()
            .and_then(|s| s.trim().parse::<u32>().ok());
        match (num_a, num_b) {
            (Some(na), Some(nb)) => na.cmp(&nb).then_with(|| a.name.cmp(&b.name)),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });
    Ok(files)
}

#[tauri::command]
fn open_playlist_file(app: AppHandle, file_path: String) -> Result<(), String> {
    let requested = PathBuf::from(&file_path);
    if !requested.is_file() {
        return Err("This file could not be found on disk.".into());
    }
    let target = requested
        .canonicalize()
        .map_err(|error| format!("Could not access this file: {error}"))?;
    let in_ytgrab_playlist = target
        .parent()
        .is_some_and(|parent| parent.join(PLAYLIST_MARKER).is_file());
    if !in_ytgrab_playlist {
        return Err("This file is not inside a YtGrab playlist folder.".into());
    }
    app.opener()
        .open_path(target.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|error| format!("Could not open file: {error}"))
}

#[tauri::command]
fn delete_playlist(playlist_path: String) -> Result<(), String> {
    let requested = PathBuf::from(&playlist_path);
    if !requested.is_dir() {
        return Ok(());
    }
    let target = requested
        .canonicalize()
        .map_err(|error| format!("Could not open the playlist folder: {error}"))?;
    if !target.join(PLAYLIST_MARKER).is_file() {
        return Err("This folder was not created by YtGrab, so it was left untouched.".into());
    }
    fs::remove_dir_all(&target)
        .map_err(|error| format!("Could not delete the playlist folder: {error}"))
}

#[tauri::command]
fn pause_download(state: State<'_, Running>, job_id: String) -> Result<(), String> {
    state
        .paused
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .insert(job_id.clone());
    let mut children = state
        .children
        .lock()
        .map_err(|_| "The downloader is busy.")?;
    if let Some(child) = children.get_mut(&job_id) {
        child
            .kill()
            .map_err(|error| format!("Could not pause the download: {error}"))?;
    }
    Ok(())
}

#[tauri::command]
fn cancel_download(state: State<'_, Running>, job_id: String) -> Result<(), String> {
    state
        .cancelled
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .insert(job_id.clone());
    let mut children = state
        .children
        .lock()
        .map_err(|_| "The downloader is busy.")?;
    if let Some(child) = children.get_mut(&job_id) {
        child
            .kill()
            .map_err(|error| format!("Could not stop the download: {error}"))?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Running::default())
        .setup(|app| {
            let saved = load_saved_settings(app.handle());
            let state = app.state::<Running>();
            if let Some(saved_proxy) = saved.proxy.clone() {
                if let Ok(mut guard) = state.proxy.lock() {
                    *guard = Some(saved_proxy);
                }
            }
            let resolved_cookies = saved.cookies_file.or_else(|| {
                managed_cookies_file(app.handle())
                    .ok()
                    .filter(|p| p.is_file())
                    .map(|p| p.to_string_lossy().to_string())
            });
            if let Some(saved_cookies) = resolved_cookies {
                if let Ok(managed) = managed_cookies_file(app.handle()) {
                    if PathBuf::from(&saved_cookies) == managed {
                        repair_netscape_cookies_file(&saved_cookies);
                    }
                }
                if let Ok(mut guard) = state.cookies_file.lock() {
                    *guard = Some(saved_cookies);
                }
            }
            let loaded_stats = load_engine_stats(app.handle());
            if let Ok(mut guard) = state.engine_stats.lock() {
                *guard = loaded_stats;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_tools,
            default_folder,
            get_proxy,
            set_proxy,
            get_cookies_file,
            set_cookies_file,
            get_engine_stats,
            reset_engine_stats,
            open_youtube_login,
            sync_youtube_login_cookies,
            setup_tools,
            inspect_url,
            list_playlist,
            start_download,
            list_playlist_files,
            open_playlist_file,
            delete_playlist,
            pause_download,
            cancel_download
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
