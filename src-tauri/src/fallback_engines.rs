use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::{base_command, emit_line, track_line, wait_for_exit, DownloadLog, Progress};

const DENO_RUNNER_SOURCE: &str = include_str!("deno_engines.mjs");

#[derive(Clone)]
pub struct FallbackContext {
    pub app: AppHandle,
    pub children: Arc<Mutex<HashMap<String, Child>>>,
    pub cancelled: Arc<Mutex<HashSet<String>>>,
    pub paused: Arc<Mutex<HashSet<String>>>,
    pub job_id: String,
    pub url: String,
    pub mode: String,
    pub quality: String,
    pub audio_format: String,
    pub destination: PathBuf,
    pub item_index: Option<u32>,
    pub ffmpeg: String,
    pub deno: String,
    pub tools_dir: PathBuf,
    pub proxy: Option<String>,
    pub cookies_file: Option<String>,
    pub relax_ssl: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DenoEngineConfig<'a> {
    engine: &'a str,
    url: &'a str,
    mode: &'a str,
    quality: &'a str,
    audio_format: &'a str,
    destination_dir: String,
    item_index: Option<u32>,
    ffmpeg_path: &'a str,
    cookies_file: Option<&'a str>,
}

pub fn ensure_deno_runner_script(tools_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(tools_dir)
        .map_err(|err| format!("Could not prepare tools directory: {err}"))?;
    let script_path = tools_dir.join("deno_engines.mjs");
    let needs_write = match fs::read_to_string(&script_path) {
        Ok(existing) => existing != DENO_RUNNER_SOURCE,
        Err(_) => true,
    };
    if needs_write {
        fs::write(&script_path, DENO_RUNNER_SOURCE)
            .map_err(|err| format!("Could not write fallback engine runner: {err}"))?;
    }
    Ok(script_path)
}

/// Pre-warms `npm:youtubei.js` and `npm:@distube/ytdl-core` in `tools/deno_cache` during setup.
pub fn precache_deno_engines(
    deno_path: &str,
    tools_dir: &Path,
    proxy: Option<&str>,
    relax_ssl: bool,
) {
    let Ok(script_path) = ensure_deno_runner_script(tools_dir) else {
        return;
    };
    let deno_cache = tools_dir.join("deno_cache");
    let _ = fs::create_dir_all(&deno_cache);
    let config_json = serde_json::to_string(&DenoEngineConfig {
        engine: "precache",
        url: "",
        mode: "audio",
        quality: "best",
        audio_format: "mp3",
        destination_dir: String::new(),
        item_index: None,
        ffmpeg_path: "",
        cookies_file: None,
    })
    .unwrap_or_default();

    let mut cmd = base_command(deno_path);
    cmd.arg("run")
        .arg("--no-config")
        .arg("--node-modules-dir=none")
        .arg("--no-prompt")
        .arg("--allow-net")
        .arg("--allow-read")
        .arg("--allow-write")
        .arg("--allow-env");
    if relax_ssl {
        cmd.arg("--unsafely-ignore-certificate-errors");
    }
    cmd.arg(&script_path)
        .env("DENO_DIR", &deno_cache)
        .env("YTGRAB_ENGINE_CONFIG", config_json)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(proxy_url) = proxy.filter(|p| !p.trim().is_empty()) {
        cmd.env("HTTP_PROXY", proxy_url)
            .env("HTTPS_PROXY", proxy_url);
    }
    let _ = cmd.status();
}

pub fn is_permanent_failure(error_text: Option<&str>) -> bool {
    let Some(raw) = error_text else {
        return false;
    };
    let lower = raw.to_ascii_lowercase();
    lower.contains("http error 404")
        || lower.contains("video unavailable: this video has been removed")
        || lower.contains("this video is private")
        || lower.contains("private video")
        || lower.contains("members-only")
        || lower.contains("no space left")
        || lower.contains("disk full")
}

fn is_stopped(ctx: &FallbackContext) -> bool {
    let was_cancelled = ctx
        .cancelled
        .lock()
        .map(|set| set.contains(&ctx.job_id))
        .unwrap_or(false);
    let was_paused = ctx
        .paused
        .lock()
        .map(|set| set.contains(&ctx.job_id))
        .unwrap_or(false);
    was_cancelled || was_paused
}

fn emit_engine_switch(ctx: &FallbackContext, label: &str) {
    let _ = ctx
        .app
        .emit("progress", Progress::new(&ctx.job_id, "line", label));
}

fn run_deno_engine(
    ctx: &FallbackContext,
    engine_key: &str,
    log: &Arc<Mutex<DownloadLog>>,
) -> Result<(), String> {
    if is_stopped(ctx) {
        return Err("Stopped".into());
    }
    let script_path = ensure_deno_runner_script(&ctx.tools_dir)?;
    let deno_cache = ctx.tools_dir.join("deno_cache");
    let _ = fs::create_dir_all(&deno_cache);

    let config_json = serde_json::to_string(&DenoEngineConfig {
        engine: engine_key,
        url: &ctx.url,
        mode: &ctx.mode,
        quality: &ctx.quality,
        audio_format: &ctx.audio_format,
        destination_dir: ctx.destination.to_string_lossy().into_owned(),
        item_index: ctx.item_index,
        ffmpeg_path: &ctx.ffmpeg,
        cookies_file: ctx.cookies_file.as_deref(),
    })
    .map_err(|err| format!("Could not serialize fallback engine config: {err}"))?;

    let mut cmd = base_command(&ctx.deno);
    cmd.arg("run")
        .arg("--no-config")
        .arg("--node-modules-dir=none")
        .arg("--no-prompt")
        .arg("--allow-net")
        .arg("--allow-read")
        .arg("--allow-write")
        .arg("--allow-run")
        .arg("--allow-env");
    if ctx.relax_ssl {
        cmd.arg("--unsafely-ignore-certificate-errors");
    }
    cmd.arg(&script_path)
        .env("DENO_DIR", &deno_cache)
        .env("YTGRAB_ENGINE_CONFIG", config_json)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(proxy_url) = ctx.proxy.as_deref().filter(|p| !p.trim().is_empty()) {
        cmd.env("HTTP_PROXY", proxy_url)
            .env("HTTPS_PROXY", proxy_url);
    }

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Could not launch Deno fallback engine: {err}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    ctx.children
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .insert(ctx.job_id.clone(), child);

    let stdout_handle = stdout.map(|stream| {
        let app = ctx.app.clone();
        let job_id = ctx.job_id.clone();
        let log_clone = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                track_line(&app, &job_id, 0, &log_clone, &line);
                emit_line(&app, &job_id, 0, &line);
            }
        })
    });

    let stderr_handle = stderr.map(|stream| {
        let app = ctx.app.clone();
        let job_id = ctx.job_id.clone();
        let log_clone = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                track_line(&app, &job_id, 0, &log_clone, &line);
                emit_line(&app, &job_id, 0, &line);
            }
        })
    });

    let status = wait_for_exit(&ctx.children, &ctx.job_id);
    if let Some(h) = stdout_handle {
        let _ = h.join();
    }
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }

    match status {
        Some(Ok(exit)) if exit.success() => Ok(()),
        Some(Ok(exit)) => {
            let reason = log
                .lock()
                .ok()
                .and_then(|g| g.last_error.clone())
                .unwrap_or_else(|| format!("Engine {engine_key} exited with {exit}"));
            Err(reason)
        }
        Some(Err(err)) => Err(format!("Engine {engine_key} process error: {err}")),
        None => Err("Engine stopped.".into()),
    }
}

fn extract_video_id(raw_url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(raw_url.trim()).ok()?;
    let host = parsed.host_str()?.trim_start_matches("www.");
    if host == "youtu.be" {
        return parsed
            .path_segments()?
            .find(|seg| !seg.is_empty())
            .map(String::from);
    }
    if let Some((_, v)) = parsed.query_pairs().find(|(k, _)| k == "v") {
        if !v.is_empty() {
            return Some(v.into_owned());
        }
    }
    let segments: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
    if segments.len() >= 2 && matches!(segments[0], "shorts" | "embed" | "live") {
        return Some(segments[1].to_string());
    }
    None
}

fn load_cookie_header(cookies_file: Option<&str>) -> Option<String> {
    let path = cookies_file?.trim();
    if path.is_empty() {
        return None;
    }
    let contents = fs::read_to_string(path).ok()?;
    let mut yt_cookies: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut google_cookies: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || (line.starts_with('#') && !line.starts_with("#HttpOnly_")) {
            continue;
        }
        let normalized = line.strip_prefix("#HttpOnly_").unwrap_or(line);
        let cols: Vec<&str> = normalized.split('\t').collect();
        if cols.len() < 7 {
            continue;
        }
        let domain = cols[0].trim_start_matches('.').to_ascii_lowercase();
        let name = cols[5].trim();
        let value = cols[6].trim();
        if name.is_empty() {
            continue;
        }
        if domain == "youtube.com" || domain.ends_with(".youtube.com") {
            yt_cookies.insert(name.to_string(), value.to_string());
        } else if domain == "google.com" || domain.ends_with(".google.com") {
            google_cookies.insert(name.to_string(), value.to_string());
        }
    }
    let source = if !yt_cookies.is_empty() {
        yt_cookies
    } else {
        google_cookies
    };
    let pairs: Vec<String> = source
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

fn sanitize_filename(title: &str) -> String {
    let mut clean: String = title
        .chars()
        .map(|ch| {
            if ch.is_control()
                || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .take(140)
        .collect();
    clean = clean
        .trim_matches(|c| c == ' ' || c == '.')
        .to_string();
    if clean.is_empty() {
        clean = "Untitled video".to_string();
    }
    clean
}

fn build_output_path(
    destination: &Path,
    item_index: Option<u32>,
    title: &str,
    audio: bool,
    audio_format: &str,
    height: Option<u64>,
) -> PathBuf {
    let clean = sanitize_filename(title);
    let prefix = item_index
        .filter(|idx| *idx > 0)
        .map(|idx| format!("{idx:02} - "))
        .unwrap_or_default();
    let filename = if audio {
        format!("{prefix}{clean}.{audio_format}")
    } else if let Some(h) = height {
        format!("{prefix}{clean} [{h}p].mp4")
    } else {
        format!("{prefix}{clean}.mp4")
    };
    destination.join(filename)
}

fn download_stream_to_file(
    client: &reqwest::blocking::Client,
    ctx: &FallbackContext,
    stream_url: &str,
    user_agent: &str,
    cookie_header: Option<&str>,
    part_path: &Path,
    title: &str,
    expected_total: Option<u64>,
    progress_offset: u64,
    combined_total: Option<u64>,
) -> Result<u64, String> {
    let mut req = client.get(stream_url).header("User-Agent", user_agent);
    if let Some(cookie) = cookie_header {
        req = req.header("Cookie", cookie);
    }
    let mut res = req
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|err| format!("Native stream HTTP error: {err}"))?;

    let stream_len = res.content_length().or(expected_total);
    let overall_total = combined_total.or(stream_len);
    let mut out = File::create(part_path)
        .map_err(|err| format!("Could not write temporary media file: {err}"))?;
    let mut buf = [0_u8; 64 * 1024];
    let mut written: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now();

    loop {
        if is_stopped(ctx) {
            drop(out);
            let _ = fs::remove_file(part_path);
            return Err("Stopped".into());
        }
        let n = res
            .read(&mut buf)
            .map_err(|err| format!("Stream read interrupted: {err}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|err| format!("Disk write error: {err}"))?;
        written += n as u64;

        if last_emit.elapsed().as_millis() >= 220 {
            last_emit = Instant::now();
            let current_dl = progress_offset + written;
            let elapsed = started.elapsed().as_secs_f64().max(0.2);
            let speed = written as f64 / elapsed;
            let percent = overall_total
                .filter(|tot| *tot > 0)
                .map(|tot| ((current_dl as f64 / tot as f64) * 95.0).min(95.0))
                .unwrap_or(50.0);
            let eta = overall_total
                .filter(|tot| *tot > current_dl && speed > 1.0)
                .map(|tot| ((tot - current_dl) as f64 / speed).round() as u64);

            let _ = ctx.app.emit(
                "progress",
                Progress {
                    percent: Some(percent),
                    downloaded_bytes: Some(current_dl),
                    total_bytes: overall_total,
                    speed: Some(speed),
                    eta,
                    ..Progress::new(&ctx.job_id, "percent", title)
                },
            );
        }
    }
    Ok(written)
}

fn run_ffmpeg_tracked(ctx: &FallbackContext, args: &[String]) -> Result<(), String> {
    if is_stopped(ctx) {
        return Err("Stopped".into());
    }
    let mut cmd = base_command(&ctx.ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Could not start FFmpeg: {err}"))?;
    let stderr = child.stderr.take();

    ctx.children
        .lock()
        .map_err(|_| "The downloader is busy.")?
        .insert(ctx.job_id.clone(), child);

    let err_thread = stderr.map(|stream| {
        std::thread::spawn(move || {
            let mut msg = String::new();
            let _ = BufReader::new(stream).read_to_string(&mut msg);
            msg
        })
    });

    let exit = wait_for_exit(&ctx.children, &ctx.job_id);
    let err_text = err_thread
        .and_then(|t| t.join().ok())
        .unwrap_or_default();

    match exit {
        Some(Ok(status)) if status.success() => Ok(()),
        Some(Ok(status)) => Err(format!(
            "FFmpeg failed ({status}): {}",
            err_text.lines().next().unwrap_or("conversion error")
        )),
        Some(Err(err)) => Err(format!("FFmpeg process error: {err}")),
        None => Err("Stopped".into()),
    }
}

/// Engine 4: Native Rust InnerTube extractor + FFmpeg muxer/converter.
fn run_rust_innertube_engine(ctx: &FallbackContext) -> Result<(), String> {
    if is_stopped(ctx) {
        return Err("Stopped".into());
    }
    let video_id = extract_video_id(&ctx.url)
        .ok_or_else(|| "Could not parse YouTube video ID for native engine.".to_string())?;
    let cookie_header = load_cookie_header(ctx.cookies_file.as_deref());

    let mut builder = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .danger_accept_invalid_certs(ctx.relax_ssl);
    if let Some(proxy_url) = ctx.proxy.as_deref().filter(|p| !p.trim().is_empty()) {
        if let Ok(px) = reqwest::Proxy::all(proxy_url) {
            builder = builder.proxy(px);
        }
    }
    let client = builder
        .build()
        .map_err(|err| format!("Could not initialize native HTTP client: {err}"))?;

    // InnerTube client profiles (avoid sending browser Origin header on mobile/VR clients).
    let profiles = [
        (
            "ANDROID_VR",
            "1.61.48",
            "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
            "28",
            false,
            serde_json::json!({
                "client": {
                    "clientName": "ANDROID_VR",
                    "clientVersion": "1.61.48",
                    "deviceMake": "Oculus",
                    "deviceModel": "Quest 3",
                    "osName": "Android",
                    "osVersion": "12L",
                    "androidSdkVersion": 32,
                    "hl": "en",
                    "gl": "US"
                }
            }),
        ),
        (
            "IOS",
            "20.10.4",
            "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            "5",
            false,
            serde_json::json!({
                "client": {
                    "clientName": "IOS",
                    "clientVersion": "20.10.4",
                    "deviceMake": "Apple",
                    "deviceModel": "iPhone16,2",
                    "osName": "iPhone",
                    "osVersion": "18.3.2.22D82",
                    "hl": "en",
                    "gl": "US"
                }
            }),
        ),
        (
            "TV_EMBEDDED",
            "2.0",
            "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
            "85",
            true,
            serde_json::json!({
                "client": {
                    "clientName": "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
                    "clientVersion": "2.0",
                    "clientScreen": "EMBED",
                    "hl": "en",
                    "gl": "US"
                },
                "thirdParty": {
                    "embedUrl": "https://www.youtube.com/"
                }
            }),
        ),
    ];

    let audio_only = ctx.mode == "audio";
    let max_height: u64 = if ctx.quality == "best" {
        u64::MAX
    } else {
        ctx.quality.parse::<u64>().unwrap_or(1080)
    };
    let mut last_error = String::from("Native Rust InnerTube engine found no playable streams.");

    for (_name, version, ua, client_id, send_origin, context_obj) in profiles {
        if is_stopped(ctx) {
            return Err("Stopped".into());
        }
        let body = serde_json::json!({
            "videoId": video_id,
            "context": context_obj,
            "contentCheckOk": true,
            "racyCheckOk": true
        });
        let Ok(payload_str) = serde_json::to_string(&body) else {
            continue;
        };

        let mut req = client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("Content-Type", "application/json")
            .header("User-Agent", ua)
            .header("X-YouTube-Client-Name", client_id)
            .header("X-YouTube-Client-Version", version)
            .body(payload_str);
        if send_origin {
            req = req.header("Origin", "https://www.youtube.com");
        }
        if let Some(ref cookie) = cookie_header {
            req = req.header("Cookie", cookie.as_str());
        }

        let resp = match req.send() {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_error = format!("InnerTube HTTP {}", r.status());
                continue;
            }
            Err(err) => {
                last_error = format!("InnerTube connection error: {err}");
                continue;
            }
        };

        let Ok(body_text) = resp.text() else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&body_text) else {
            continue;
        };

        let playability = json
            .pointer("/playabilityStatus/status")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if playability != "OK" {
            if let Some(reason) = json
                .pointer("/playabilityStatus/reason")
                .and_then(|v| v.as_str())
            {
                last_error = reason.to_string();
            }
            continue;
        }

        let title = json
            .pointer("/videoDetails/title")
            .and_then(|v| v.as_str())
            .unwrap_or("YouTube Video");
        let author = json
            .pointer("/videoDetails/author")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let adaptive = json
            .pointer("/streamingData/adaptiveFormats")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let progressive = json
            .pointer("/streamingData/formats")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let hls_url = json
            .pointer("/streamingData/hlsManifestUrl")
            .and_then(|v| v.as_str());

        if audio_only {
            let best_audio = adaptive
                .iter()
                .chain(progressive.iter())
                .filter(|f| {
                    f.get("url").and_then(|u| u.as_str()).is_some()
                        && f.get("mimeType")
                            .and_then(|m| m.as_str())
                            .is_some_and(|m| m.starts_with("audio/"))
                })
                .max_by_key(|f| f.get("bitrate").and_then(|b| b.as_u64()).unwrap_or(0));

            if let Some(fmt) = best_audio {
                let url = fmt.get("url").and_then(|u| u.as_str()).unwrap();
                let est = fmt
                    .get("contentLength")
                    .and_then(|c| c.as_str())
                    .and_then(|s| s.parse::<u64>().ok());
                let out_path = build_output_path(
                    &ctx.destination,
                    ctx.item_index,
                    title,
                    true,
                    &ctx.audio_format,
                    None,
                );
                let part_path = out_path.with_extension("rust.part");

                if let Err(err) = download_stream_to_file(
                    &client,
                    ctx,
                    url,
                    ua,
                    cookie_header.as_deref(),
                    &part_path,
                    title,
                    est,
                    0,
                    est,
                ) {
                    let _ = fs::remove_file(&part_path);
                    last_error = err;
                    continue;
                }

                let mut ff_args = vec![
                    "-i".to_string(),
                    part_path.to_string_lossy().into_owned(),
                    "-vn".to_string(),
                ];
                let bitrate = (ctx.quality != "best").then(|| format!("{}k", ctx.quality));
                match ctx.audio_format.as_str() {
                    "mp3" => {
                        ff_args.extend(["-c:a".into(), "libmp3lame".into()]);
                        if let Some(b) = bitrate {
                            ff_args.extend(["-b:a".into(), b]);
                        } else {
                            ff_args.extend(["-q:a".into(), "0".into()]);
                        }
                    }
                    "m4a" => {
                        ff_args.extend([
                            "-c:a".into(),
                            "aac".into(),
                            "-b:a".into(),
                            bitrate.unwrap_or_else(|| "256k".into()),
                        ]);
                    }
                    "wav" => {
                        ff_args.extend(["-c:a".into(), "pcm_s16le".into()]);
                    }
                    "opus" => {
                        ff_args.extend([
                            "-c:a".into(),
                            "libopus".into(),
                            "-b:a".into(),
                            bitrate.unwrap_or_else(|| "192k".into()),
                        ]);
                    }
                    _ => {}
                }
                if !title.is_empty() {
                    ff_args.extend(["-metadata".into(), format!("title={title}")]);
                }
                if !author.is_empty() {
                    ff_args.extend(["-metadata".into(), format!("artist={author}")]);
                }
                ff_args.push(out_path.to_string_lossy().into_owned());

                let res = run_ffmpeg_tracked(ctx, &ff_args);
                let _ = fs::remove_file(&part_path);
                if res.is_ok() {
                    return Ok(());
                }
                if let Err(err) = res {
                    last_error = err;
                }
                continue;
            }
        } else {
            let best_video = adaptive
                .iter()
                .filter(|f| {
                    f.get("url").and_then(|u| u.as_str()).is_some()
                        && f.get("mimeType")
                            .and_then(|m| m.as_str())
                            .is_some_and(|m| m.starts_with("video/"))
                        && f.get("height")
                            .and_then(|h| h.as_u64())
                            .is_some_and(|h| h <= max_height)
                })
                .max_by_key(|f| {
                    (
                        f.get("height").and_then(|h| h.as_u64()).unwrap_or(0),
                        f.get("bitrate").and_then(|b| b.as_u64()).unwrap_or(0),
                    )
                });
            let best_audio = adaptive
                .iter()
                .filter(|f| {
                    f.get("url").and_then(|u| u.as_str()).is_some()
                        && f.get("mimeType")
                            .and_then(|m| m.as_str())
                            .is_some_and(|m| m.starts_with("audio/"))
                })
                .max_by_key(|f| f.get("bitrate").and_then(|b| b.as_u64()).unwrap_or(0));

            if let (Some(v_fmt), Some(a_fmt)) = (best_video, best_audio) {
                let v_url = v_fmt.get("url").and_then(|u| u.as_str()).unwrap();
                let a_url = a_fmt.get("url").and_then(|u| u.as_str()).unwrap();
                let v_height = v_fmt.get("height").and_then(|h| h.as_u64());
                let v_len = v_fmt
                    .get("contentLength")
                    .and_then(|c| c.as_str())
                    .and_then(|s| s.parse::<u64>().ok());
                let a_len = a_fmt
                    .get("contentLength")
                    .and_then(|c| c.as_str())
                    .and_then(|s| s.parse::<u64>().ok());
                let combined_total = match (v_len, a_len) {
                    (Some(v), Some(a)) => Some(v + a),
                    _ => None,
                };

                let out_path = build_output_path(
                    &ctx.destination,
                    ctx.item_index,
                    title,
                    false,
                    &ctx.audio_format,
                    v_height,
                );
                let v_part = out_path.with_extension("v.rust.part");
                let a_part = out_path.with_extension("a.rust.part");

                let v_written = match download_stream_to_file(
                    &client,
                    ctx,
                    v_url,
                    ua,
                    cookie_header.as_deref(),
                    &v_part,
                    title,
                    v_len,
                    0,
                    combined_total,
                ) {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        let _ = fs::remove_file(&v_part);
                        last_error = err;
                        continue;
                    }
                };

                if let Err(err) = download_stream_to_file(
                    &client,
                    ctx,
                    a_url,
                    ua,
                    cookie_header.as_deref(),
                    &a_part,
                    title,
                    a_len,
                    v_written,
                    combined_total,
                ) {
                    let _ = fs::remove_file(&v_part);
                    let _ = fs::remove_file(&a_part);
                    last_error = err;
                    continue;
                }

                let ff_args = vec![
                    "-i".into(),
                    v_part.to_string_lossy().into_owned(),
                    "-i".into(),
                    a_part.to_string_lossy().into_owned(),
                    "-c:v".into(),
                    "copy".into(),
                    "-c:a".into(),
                    "aac".into(),
                    "-movflags".into(),
                    "+faststart".into(),
                    out_path.to_string_lossy().into_owned(),
                ];
                let res = run_ffmpeg_tracked(ctx, &ff_args);
                let _ = fs::remove_file(&v_part);
                let _ = fs::remove_file(&a_part);
                if res.is_ok() {
                    return Ok(());
                }
                if let Err(err) = res {
                    last_error = err;
                }
                continue;
            }
        }

        // Fallback to HLS manifest via FFmpeg if direct adaptive URLs weren't present.
        if let Some(hls) = hls_url {
            let out_path = build_output_path(
                &ctx.destination,
                ctx.item_index,
                title,
                audio_only,
                &ctx.audio_format,
                None,
            );
            let mut ff_args = vec!["-i".to_string(), hls.to_string()];
            if audio_only {
                ff_args.push("-vn".into());
                match ctx.audio_format.as_str() {
                    "mp3" => ff_args.extend(["-c:a".into(), "libmp3lame".into(), "-q:a".into(), "0".into()]),
                    "m4a" => ff_args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "256k".into()]),
                    "wav" => ff_args.extend(["-c:a".into(), "pcm_s16le".into()]),
                    "opus" => ff_args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), "192k".into()]),
                    _ => {}
                }
            } else {
                ff_args.extend([
                    "-c:v".into(),
                    "copy".into(),
                    "-c:a".into(),
                    "aac".into(),
                    "-movflags".into(),
                    "+faststart".into(),
                ]);
            }
            ff_args.push(out_path.to_string_lossy().into_owned());
            match run_ffmpeg_tracked(ctx, &ff_args) {
                Ok(()) => return Ok(()),
                Err(err) => last_error = err,
            }
        }
    }

    Err(last_error)
}

/// Runs a single fallback engine by ID (`"youtubejs"`, `"ytdl_core"`, or `"rust_native"`),
/// returning its display name on success.
pub fn run_fallback_engine(
    ctx: &FallbackContext,
    engine_id: &str,
    rank_pos: usize,
    log: &Arc<Mutex<DownloadLog>>,
) -> Result<&'static str, String> {
    if is_stopped(ctx) {
        return Err("Stopped".into());
    }
    if let Ok(mut guard) = log.lock() {
        guard.last_error = None;
        guard.failures.clear();
        guard.speed_sum = 0.0;
        guard.speed_samples = 0;
        guard.max_bytes = 0;
    }
    match engine_id {
        "youtubejs" => {
            emit_engine_switch(
                ctx,
                &format!("[Engine {rank_pos}/4 · YouTube.js] Using YouTube.js engine…"),
            );
            run_deno_engine(ctx, "youtubejs", log)?;
            Ok("YouTube.js")
        }
        "ytdl_core" => {
            emit_engine_switch(
                ctx,
                &format!("[Engine {rank_pos}/4 · ytdl-core] Using ytdl-core engine…"),
            );
            run_deno_engine(ctx, "ytdl_core", log)?;
            Ok("ytdl-core")
        }
        "rust_native" => {
            emit_engine_switch(
                ctx,
                &format!("[Engine {rank_pos}/4 · Rust Native] Using Rust native engine…"),
            );
            run_rust_innertube_engine(ctx)?;
            Ok("Rust Native")
        }
        other => Err(format!("Unknown engine: {other}")),
    }
}

/// Runs Engine 2 (YouTube.js), Engine 3 (@distube/ytdl-core), and Engine 4 (Native Rust InnerTube)
/// sequentially when Engine 1 (yt-dlp) fails on a video/track.
#[allow(dead_code)]
pub fn run_multi_engine_fallbacks(
    ctx: &FallbackContext,
    log: &Arc<Mutex<DownloadLog>>,
) -> Result<&'static str, String> {
    let mut errors = Vec::new();
    for (idx, engine_id) in ["youtubejs", "ytdl_core", "rust_native"].iter().enumerate() {
        if is_stopped(ctx) {
            break;
        }
        match run_fallback_engine(ctx, engine_id, idx + 2, log) {
            Ok(name) => return Ok(name),
            Err(err) => errors.push(format!("{engine_id}: {err}")),
        }
    }

    if is_stopped(ctx) {
        return Err("Stopped".into());
    }
    Err(errors.join(" | "))
}
