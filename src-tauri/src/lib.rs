use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde::Serialize;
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
const PROGRESS_TEMPLATE: &str = "download:@@%(progress._percent_str)s@@%(info.title)s";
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
}

#[derive(Serialize)]
struct PlaylistEntry {
    index: u32,
    title: String,
}

/// All running downloads, keyed by job id.
#[derive(Default)]
pub struct Running {
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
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

fn install_tools(app: &AppHandle) -> Result<Tools, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("Automatic setup is currently available for 64-bit Windows only.".into());
    }

    let directory = tools_dir(app)?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the tools folder: {error}"))?;
    let client = reqwest::blocking::Client::builder()
        .user_agent("YtGrab/1.1")
        .build()
        .map_err(|error| error.to_string())?;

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
async fn setup_tools(app: AppHandle) -> Result<Tools, String> {
    tauri::async_runtime::spawn_blocking(move || install_tools(&app))
        .await
        .map_err(|error| format!("Setup task failed: {error}"))?
}

fn emit_line(app: &AppHandle, job_id: &str, offset: u32, raw: &str) {
    let line = raw.trim_end();
    if line.is_empty() {
        return;
    }
    if let Some(rest) = line.strip_prefix("@@") {
        let (percent, title) = rest.split_once("@@").unwrap_or((rest, ""));
        let value = percent
            .trim()
            .trim_end_matches('%')
            .parse::<f64>()
            .unwrap_or(0.0);
        let _ = app.emit(
            "progress",
            Progress {
                percent: Some(value),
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

fn inspect_url_sync(app: &AppHandle, url: &str) -> Result<MediaInfo, String> {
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
    let mut command = base_command(&ytdlp);
    command.args(["--ignore-config", "--dump-single-json", "--no-warnings"]);
    if is_playlist {
        command.args(["--flat-playlist", "--playlist-items", "1"]);
    } else {
        command.arg("--no-playlist");
    }
    let output = command
        .arg("--")
        .arg(url)
        .output()
        .map_err(|error| format!("Could not read this link: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(message
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("Could not read this YouTube link.")
            .to_string());
    }

    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "The download engine returned unreadable video details.".to_string())?;
    let first_entry = value
        .get("entries")
        .and_then(|entries| entries.as_array())
        .and_then(|entries| entries.first());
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
        duration: value
            .get("duration")
            .or_else(|| first_entry.and_then(|entry| entry.get("duration")))
            .and_then(|item| item.as_f64())
            .unwrap_or(0.0)
            .max(0.0) as u64,
        thumbnail: value
            .get("thumbnail")
            .or_else(|| first_entry.and_then(|entry| entry.get("thumbnail")))
            .and_then(|item| item.as_str())
            .unwrap_or_default()
            .to_string(),
        is_playlist,
        available_heights,
    })
}

#[tauri::command]
async fn inspect_url(app: AppHandle, url: String) -> Result<MediaInfo, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_url_sync(&app, &url))
        .await
        .map_err(|error| format!("Video inspection failed: {error}"))?
}

/// Returns every video title in a playlist, in order (index starts at 1).
fn list_playlist_sync(app: &AppHandle, url: &str) -> Result<Vec<PlaylistEntry>, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Paste a valid playlist link.")?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Only http and https links can be inspected.".into());
    }
    let ytdlp =
        resolve(app, "yt-dlp").ok_or("Set up the download engine before reading the playlist.")?;
    let output = base_command(&ytdlp)
        .args([
            "--ignore-config",
            "--flat-playlist",
            "--dump-single-json",
            "--no-warnings",
        ])
        .arg("--")
        .arg(url)
        .output()
        .map_err(|error| format!("Could not read this playlist: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(message
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("Could not read this playlist.")
            .to_string());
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
async fn list_playlist(app: AppHandle, url: String) -> Result<Vec<PlaylistEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || list_playlist_sync(&app, &url))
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
        "--newline".into(),
        "--no-colors".into(),
        "--ignore-errors".into(),
        "--continue".into(),
        "--embed-metadata".into(),
        "--embed-thumbnail".into(),
    ];
    if cfg!(windows) {
        args.push("--windows-filenames".into());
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
            "bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best".to_string()
        } else {
            format!("bestvideo[height<={quality}][ext=mp4]+bestaudio[ext=m4a]/best[height<={quality}][ext=mp4]/best[height<={quality}]")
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
    let first = spawn_attempt(
        &app,
        &state.children,
        &download_log,
        &job_id,
        &ytdlp,
        &args,
        &url,
        1,
    )?;

    let children = state.children.clone();
    let cancelled = state.cancelled.clone();
    let watcher_job_id = job_id.clone();
    std::thread::spawn(move || {
        let job_id = watcher_job_id;
        let mut attempt = first;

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
            let succeeded = matches!(&result, Ok(status) if status.success());

            // yt-dlp died before the last playlist item: restart from the next one.
            if is_playlist && !was_cancelled && !succeeded {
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
        .invoke_handler(tauri::generate_handler![
            check_tools,
            default_folder,
            setup_tools,
            inspect_url,
            list_playlist,
            start_download,
            delete_playlist,
            cancel_download
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
