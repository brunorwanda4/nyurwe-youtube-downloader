use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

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
struct Progress {
    job_id: String,
    kind: &'static str,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failed: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failed_index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    downloaded_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    eta: Option<u64>,
}

impl Progress {
    fn new(job_id: &str, kind: &'static str, text: impl Into<String>) -> Self {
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
}

#[derive(Serialize)]
struct PlaylistEntry {
    index: u32,
    title: String,
}

#[derive(Default, Serialize, Deserialize)]
struct AppSettings {
    #[serde(default)]
    proxy: Option<String>,
}

/// All running downloads, keyed by job id.
#[derive(Default)]
pub struct Running {
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    paused: Arc<Mutex<HashSet<String>>>,
    relax_ssl: Arc<AtomicBool>,
    proxy: Arc<Mutex<Option<String>>>,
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

fn load_saved_proxy(app: &AppHandle) -> Option<String> {
    let path = settings_file(app).ok()?;
    let contents = fs::read_to_string(path).ok()?;
    let settings: AppSettings = serde_json::from_str(&contents).ok()?;
    settings
        .proxy
        .as_deref()
        .and_then(|raw| validate_proxy_url(raw).ok().flatten())
}

fn save_proxy_file(app: &AppHandle, proxy: Option<String>) -> Result<(), String> {
    let path = settings_file(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create the settings folder: {error}"))?;
    }
    let serialized = serde_json::to_string_pretty(&AppSettings { proxy })
        .map_err(|error| format!("Could not encode settings: {error}"))?;
    fs::write(path, serialized).map_err(|error| format!("Could not save settings: {error}"))
}

fn current_proxy(state: &Running) -> Option<String> {
    state.proxy.lock().ok().and_then(|guard| guard.clone())
}

#[tauri::command]
fn get_proxy(state: State<'_, Running>) -> String {
    current_proxy(&state).unwrap_or_default()
}

#[tauri::command]
fn set_proxy(app: AppHandle, state: State<'_, Running>, proxy: String) -> Result<String, String> {
    let validated = validate_proxy_url(&proxy)?;
    save_proxy_file(&app, validated.clone())?;
    if let Ok(mut guard) = state.proxy.lock() {
        *guard = validated.clone();
    }
    Ok(validated.unwrap_or_default())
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
struct DownloadLog {
    current_index: Option<u32>,
    total: Option<u32>,
    last_error: Option<String>,
    failures: Vec<String>,
}

fn base_command(program: &str) -> Command {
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

    emit_setup(app, "Download engine is ready.");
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

fn emit_line(app: &AppHandle, job_id: &str, offset: u32, raw: &str) {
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
fn track_line(
    app: &AppHandle,
    job_id: &str,
    offset: u32,
    log: &Arc<Mutex<DownloadLog>>,
    raw: &str,
) {
    let line = raw.trim();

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
    })
}

#[tauri::command]
async fn inspect_url(
    app: AppHandle,
    state: State<'_, Running>,
    url: String,
) -> Result<MediaInfo, String> {
    let relax_ssl = state.relax_ssl.clone();
    let proxy = current_proxy(&state);
    tauri::async_runtime::spawn_blocking(move || {
        inspect_url_sync(&app, &url, proxy.as_deref(), &relax_ssl)
    })
    .await
    .map_err(|error| format!("Video inspection failed: {error}"))?
}

/// Returns every video title in a playlist, in order (index starts at 1).
fn list_playlist_sync(
    app: &AppHandle,
    url: &str,
    proxy: Option<&str>,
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
    let entries: Vec<PlaylistEntry> = value
        .get("entries")
        .and_then(|entries| entries.as_array())
        .map(|entries| {
            entries
                .iter()
                .enumerate()
                .map(|(position, entry)| PlaylistEntry {
                    index: position as u32 + 1,
                    title: entry
                        .get("title")
                        .and_then(|title| title.as_str())
                        .unwrap_or("Untitled video")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(entries)
}

#[tauri::command]
async fn list_playlist(
    app: AppHandle,
    state: State<'_, Running>,
    url: String,
) -> Result<Vec<PlaylistEntry>, String> {
    let relax_ssl = state.relax_ssl.clone();
    let proxy = current_proxy(&state);
    tauri::async_runtime::spawn_blocking(move || {
        list_playlist_sync(&app, &url, proxy.as_deref(), &relax_ssl)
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
fn wait_for_exit(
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
    let base_destination = PathBuf::from(&folder);
    let destination = if is_playlist {
        base_destination.join(playlist_folder_name(&playlist_title))
    } else {
        base_destination
    };
    fs::create_dir_all(&destination)
        .map_err(|error| format!("Could not create the download folder: {error}"))?;
    if is_playlist {
        fs::write(destination.join(PLAYLIST_MARKER), playlist_title.as_bytes())
            .map_err(|error| format!("Could not prepare the playlist folder: {error}"))?;
    }

    let filename = if audio {
        "%(playlist_index&{} - |)s%(title)s.%(ext)s"
    } else {
        "%(playlist_index&{} - |)s%(title)s [%(height)sp].%(ext)s"
    };
    let output = destination.join(filename).to_string_lossy().into_owned();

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
        "4".into(),
        "--retries".into(),
        "5".into(),
        "--fragment-retries".into(),
        "5".into(),
        "--extractor-retries".into(),
        "3".into(),
        "--retry-sleep".into(),
        "1".into(),
        "--socket-timeout".into(),
        "20".into(),
        "--newline".into(),
        "--no-colors".into(),
        "--ignore-errors".into(),
        "--continue".into(),
        "--embed-metadata".into(),
        "--embed-thumbnail".into(),
    ];
    if let Some(proxy_url) = current_proxy(&state) {
        args.push("--proxy".into());
        args.push(proxy_url);
    }
    if cfg!(windows) {
        args.push("--windows-filenames".into());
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
    let first = spawn_attempt(
        &app,
        &state.children,
        &download_log,
        &job_id,
        &ytdlp,
        &args,
        &url,
        initial_start,
    )?;

    let children = state.children.clone();
    let cancelled = state.cancelled.clone();
    let paused = state.paused.clone();
    let relax_ssl = state.relax_ssl.clone();
    let watcher_job_id = job_id.clone();
    std::thread::spawn(move || {
        let job_id = watcher_job_id;
        let mut attempt = first;
        let mut args = args;
        let mut retried_ssl = args.iter().any(|arg| arg == "--no-check-certificates");

        let result = loop {
            let Some(result) = wait_for_exit(&children, &job_id) else {
                return;
            };
            if let Some(thread) = attempt.stdout_thread.take() {
                let _ = thread.join();
            }
            if let Some(thread) = attempt.stderr_thread.take() {
                let _ = thread.join();
            }

            let was_cancelled = cancelled
                .lock()
                .map(|set| set.contains(&job_id))
                .unwrap_or(false);
            let was_paused = paused
                .lock()
                .map(|set| set.contains(&job_id))
                .unwrap_or(false);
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

        let (kind, text, failed) = match result {
            _ if was_paused => ("paused", "Paused".to_string(), None),
            _ if was_cancelled => (
                "cancelled",
                "Stopped. Completed files were kept.".to_string(),
                None,
            ),
            Ok(status) if status.success() => ("done", "Your download is ready.".to_string(), None),
            // Reached the end, only some videos failed => finish and list them.
            Ok(_) if !failures.is_empty() && !all_failed && reached_end => (
                "done",
                format!(
                    "Finished. {} video(s) were skipped because of errors.",
                    failures.len()
                ),
                Some(failures),
            ),
            Ok(status) => {
                let detail = last_error
                    .unwrap_or_else(|| format!("The download engine stopped with {status}."));
                ("error", format!("Download failed: {detail}"), None)
            }
            Err(error) => ("error", format!("yt-dlp failed: {error}"), None),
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
            if let Some(saved_proxy) = load_saved_proxy(app.handle()) {
                let state = app.state::<Running>();
                if let Ok(mut guard) = state.proxy.lock() {
                    *guard = Some(saved_proxy);
                };
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_tools,
            default_folder,
            get_proxy,
            set_proxy,
            setup_tools,
            inspect_url,
            list_playlist,
            start_download,
            delete_playlist,
            pause_download,
            cancel_download
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
