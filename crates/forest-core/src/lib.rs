pub mod cookies;
pub mod engine;
pub mod models;
pub mod playlists;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::cookies::repair_netscape_cookies_file;
use crate::engine::{
    RunCtx, base_command, build_engine_status_views, execute_smart_download, is_ssl_cert_error,
};
use crate::models::{
    AppSettings, CustomPlaylist, DownloadEvent, DownloadRequest, EngineMetric, EngineStatus,
    HistoryItem, JobStatus, MediaInfo, PersistedJob, PlaylistTrack, extract_video_id, now_ms,
};
use crate::playlists::deduplicate_tracks;

/// Shared, UI-agnostic Forest Download core.
/// Designed to power both the Windows GPUI desktop app and future Android builds.
#[derive(Clone)]
pub struct ForestCore {
    data_dir: PathBuf,
    settings: Arc<Mutex<AppSettings>>,
    engine_stats: Arc<Mutex<HashMap<String, EngineMetric>>>,
    playlists: Arc<Mutex<Vec<CustomPlaylist>>>,
    history: Arc<Mutex<Vec<HistoryItem>>>,
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    paused: Arc<Mutex<HashSet<String>>>,
    relax_ssl: Arc<AtomicBool>,
}

pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("com.brunorwanda.ytgrab")
}

impl ForestCore {
    pub fn open_default() -> Self {
        let data_dir = default_data_dir();
        let _ = fs::create_dir_all(&data_dir);

        let settings_path = data_dir.join("settings.json");
        let mut settings: AppSettings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        if settings.download_folder.as_deref().unwrap_or("").is_empty() {
            let dl = dirs::download_dir()
                .unwrap_or_else(|| data_dir.clone())
                .to_string_lossy()
                .into_owned();
            settings.download_folder = Some(dl);
        }

        // Auto-detect managed youtube-cookies.txt and repair host-only domain flags.
        let managed_cookies = data_dir.join("youtube-cookies.txt");
        if settings.cookies_file.is_none() && managed_cookies.is_file() {
            settings.cookies_file = Some(managed_cookies.to_string_lossy().into_owned());
        }
        if let Some(ref cpath) = settings.cookies_file {
            if Path::new(cpath).is_file() {
                repair_netscape_cookies_file(cpath);
            }
        }

        let engine_stats: HashMap<String, EngineMetric> =
            fs::read_to_string(data_dir.join("engine-stats.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();

        let playlists: Vec<CustomPlaylist> =
            fs::read_to_string(data_dir.join("custom-playlists.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();

        let history: Vec<HistoryItem> = fs::read_to_string(data_dir.join("history.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Self {
            data_dir,
            settings: Arc::new(Mutex::new(settings)),
            engine_stats: Arc::new(Mutex::new(engine_stats)),
            playlists: Arc::new(Mutex::new(playlists)),
            history: Arc::new(Mutex::new(history)),
            children: Arc::new(Mutex::new(HashMap::new())),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
            paused: Arc::new(Mutex::new(HashSet::new())),
            relax_ssl: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn tools_dir(&self) -> PathBuf {
        self.data_dir.join("tools")
    }

    pub fn resolve_tool(&self, name: &str) -> Option<String> {
        let exe = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        let local = self.tools_dir().join(&exe);
        if local.is_file() {
            return Some(local.to_string_lossy().into_owned());
        }
        None
    }

    pub fn settings(&self) -> AppSettings {
        self.settings.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn update_settings(&self, mutate: impl FnOnce(&mut AppSettings)) {
        if let Ok(mut guard) = self.settings.lock() {
            mutate(&mut guard);
            if let Ok(json) = serde_json::to_string_pretty(&*guard) {
                let _ = fs::write(self.data_dir.join("settings.json"), json);
            }
        }
    }

    pub fn set_cookies_file(&self, path: Option<String>) -> Result<Option<String>, String> {
        let normalized = match path {
            Some(raw) if !raw.trim().is_empty() => {
                let p = raw.trim().to_string();
                if !Path::new(&p).is_file() {
                    return Err("Selected cookies.txt file was not found on disk.".into());
                }
                repair_netscape_cookies_file(&p);
                Some(p)
            }
            _ => None,
        };
        self.update_settings(|s| s.cookies_file = normalized.clone());
        Ok(normalized)
    }

    /// Exports YouTube cookies from a local browser (`edge`, `chrome`, `firefox`, `brave`)
    /// into the managed `youtube-cookies.txt` using `yt-dlp --cookies-from-browser`.
    pub fn import_cookies_from_browser(&self, browser: &str) -> Result<String, String> {
        let ytdlp = self
            .resolve_tool("yt-dlp")
            .ok_or("yt-dlp is not installed yet.")?;
        let dest = self.data_dir.join("youtube-cookies.txt");
        let dest_str = dest.to_string_lossy().into_owned();
        let output = base_command(&ytdlp)
            .args([
                "--ignore-config",
                "--cookies-from-browser",
                browser,
                "--cookies",
                &dest_str,
                "--skip-download",
                "--no-playlist",
                "--no-warnings",
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            ])
            .output()
            .map_err(|e| format!("Could not run yt-dlp: {e}"))?;

        if !dest.is_file() || fs::metadata(&dest).map(|m| m.len()).unwrap_or(0) < 64 {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr
                .lines()
                .map(str::trim)
                .find(|l| l.starts_with("ERROR:"))
                .unwrap_or("Could not read cookies from that browser. Close the browser or use Import cookies.txt.");
            return Err(msg.to_string());
        }

        repair_netscape_cookies_file(&dest_str);
        self.update_settings(|s| s.cookies_file = Some(dest_str.clone()));
        Ok(dest_str)
    }

    pub fn engine_stats(&self) -> Vec<EngineStatus> {
        self.engine_stats
            .lock()
            .map(|g| build_engine_status_views(&g))
            .unwrap_or_else(|_| build_engine_status_views(&HashMap::new()))
    }

    pub fn reset_engine_stats(&self) -> Vec<EngineStatus> {
        if let Ok(mut guard) = self.engine_stats.lock() {
            guard.clear();
            let _ = fs::write(self.data_dir.join("engine-stats.json"), "{}");
            return build_engine_status_views(&guard);
        }
        build_engine_status_views(&HashMap::new())
    }

    pub fn playlists(&self) -> Vec<CustomPlaylist> {
        self.playlists.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn save_playlists_locked(&self, list: &[CustomPlaylist]) {
        if let Ok(json) = serde_json::to_string_pretty(list) {
            let _ = fs::write(self.data_dir.join("custom-playlists.json"), json);
        }
    }

    pub fn create_playlist(
        &self,
        title: String,
        mode: String,
        audio_format: String,
        quality: String,
        tracks: Vec<PlaylistTrack>,
    ) -> CustomPlaylist {
        let pl = CustomPlaylist {
            id: format!("pl-{}", now_ms()),
            title: if title.trim().is_empty() {
                "Untitled Playlist".into()
            } else {
                title.trim().to_string()
            },
            mode,
            audio_format,
            quality,
            folder: self
                .settings()
                .download_folder
                .unwrap_or_default(),
            created_at_ms: now_ms(),
            tracks,
        };
        if let Ok(mut guard) = self.playlists.lock() {
            guard.insert(0, pl.clone());
            self.save_playlists_locked(&guard);
        }
        pl
    }

    pub fn add_tracks_to_playlist(
        &self,
        playlist_id: &str,
        incoming: &[PlaylistTrack],
    ) -> (usize, usize, usize) {
        if let Ok(mut guard) = self.playlists.lock() {
            if let Some(pl) = guard.iter_mut().find(|p| p.id == playlist_id) {
                let (merged, added, skipped) = deduplicate_tracks(&pl.tracks, incoming);
                let total = merged.len();
                pl.tracks = merged;
                self.save_playlists_locked(&guard);
                return (added, skipped, total);
            }
        }
        (0, 0, 0)
    }

    pub fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) {
        if let Ok(mut guard) = self.playlists.lock() {
            if let Some(pl) = guard.iter_mut().find(|p| p.id == playlist_id) {
                pl.tracks.retain(|t| t.id != track_id);
                self.save_playlists_locked(&guard);
            }
        }
    }

    pub fn combine_playlists(
        &self,
        source_ids: &[String],
        title: String,
        mode: String,
    ) -> (CustomPlaylist, usize, usize) {
        let existing = self.playlists();
        let mut combined: Vec<PlaylistTrack> = Vec::new();
        let mut skipped_total = 0_usize;
        for pl in existing.iter().filter(|p| source_ids.contains(&p.id)) {
            let (merged, _, skipped) = deduplicate_tracks(&combined, &pl.tracks);
            combined = merged;
            skipped_total += skipped;
        }
        let total = combined.len();
        let created = self.create_playlist(title, mode, "mp3".into(), "best".into(), combined);
        (created, total, skipped_total)
    }

    pub fn delete_playlist(&self, playlist_id: &str) {
        if let Ok(mut guard) = self.playlists.lock() {
            guard.retain(|p| p.id != playlist_id);
            self.save_playlists_locked(&guard);
        }
    }

    pub fn history(&self) -> Vec<HistoryItem> {
        self.history.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn record_history(&self, item: HistoryItem) {
        if let Ok(mut guard) = self.history.lock() {
            guard.retain(|h| h.id != item.id);
            guard.insert(0, item);
            guard.truncate(200);
            if let Ok(json) = serde_json::to_string_pretty(&*guard) {
                let _ = fs::write(self.data_dir.join("history.json"), json);
            }
        }
    }

    pub fn clear_history(&self) {
        if let Ok(mut guard) = self.history.lock() {
            guard.clear();
            let _ = fs::write(self.data_dir.join("history.json"), "[]");
        }
    }

    /// Loads the saved download queue from disk. Any job that was actively running
    /// when the app closed is restored as `Paused` so the user can resume cleanly.
    pub fn load_queue(&self) -> Vec<PersistedJob> {
        let path = self.data_dir.join("queue.json");
        let mut jobs: Vec<PersistedJob> = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        for job in &mut jobs {
            if job.status == JobStatus::Running {
                job.status = JobStatus::Paused;
                job.status_text = "Paused when app closed — click Resume to continue".into();
            }
        }
        jobs
    }

    pub fn save_queue(&self, jobs: &[PersistedJob]) {
        let capped = if jobs.len() > 600 { &jobs[..600] } else { jobs };
        if let Ok(json) = serde_json::to_string(capped) {
            let _ = fs::write(self.data_dir.join("queue.json"), json);
        }
    }

    pub fn inspect_url(&self, raw_url: &str) -> Result<MediaInfo, String> {
        let trimmed = raw_url.trim();
        let parsed = url::Url::parse(trimmed).map_err(|_| "Paste a valid YouTube URL.")?;
        let is_playlist = parsed.query_pairs().any(|(k, v)| k == "list" && !v.is_empty())
            || parsed.path().contains("playlist");

        let ytdlp = self
            .resolve_tool("yt-dlp")
            .ok_or("yt-dlp is not installed yet in AppData/Local/com.brunorwanda.ytgrab/tools.")?;
        let settings = self.settings();
        let mut args: Vec<String> = vec![
            "--ignore-config".into(),
            "--dump-single-json".into(),
            "--no-warnings".into(),
            "--retries".into(),
            "2".into(),
            "--socket-timeout".into(),
            "15".into(),
        ];
        if let Some(deno) = self.resolve_tool("deno") {
            args.push("--js-runtimes".into());
            args.push(format!("deno:{deno}"));
        }
        if let Some(ref cookies) = settings.cookies_file {
            if Path::new(cookies).is_file() {
                args.push("--cookies".into());
                args.push(cookies.clone());
            }
        }
        if let Some(ref proxy) = settings.proxy {
            args.push("--proxy".into());
            args.push(proxy.clone());
        }
        if is_playlist {
            args.push("--flat-playlist".into());
        } else {
            args.push("--no-playlist".into());
        }
        if self.relax_ssl.load(std::sync::atomic::Ordering::Relaxed) {
            args.push("--no-check-certificates".into());
        }
        args.push(trimmed.to_string());

        let mut output = base_command(&ytdlp)
            .args(&args)
            .output()
            .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if is_ssl_cert_error(&stderr) {
                self.relax_ssl
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                args.insert(0, "--no-check-certificates".into());
                output = base_command(&ytdlp)
                    .args(&args)
                    .output()
                    .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;
            }
        }

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let line = stderr
                .lines()
                .map(str::trim)
                .find(|l| l.starts_with("ERROR:"))
                .unwrap_or("Could not inspect this YouTube link.");
            return Err(line.to_string());
        }

        let val: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|_| "Unreadable JSON returned by yt-dlp.")?;

        let entries: Vec<PlaylistTrack> = val
            .get("entries")
            .and_then(|e| e.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|item| {
                        let id = item
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let u = item
                            .get("webpage_url")
                            .or_else(|| item.get("url"))
                            .and_then(|v| v.as_str())
                            .map(|s| {
                                if s.starts_with("http") {
                                    s.to_string()
                                } else {
                                    format!("https://www.youtube.com/watch?v={id}")
                                }
                            })
                            .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}"));
                        PlaylistTrack {
                            id: id.clone(),
                            url: u,
                            title: item
                                .get("title")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Untitled")
                                .to_string(),
                            channel: item
                                .get("channel")
                                .or_else(|| item.get("uploader"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            duration: item
                                .get("duration")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0) as u64,
                            thumbnail: if !id.is_empty() {
                                format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")
                            } else {
                                String::new()
                            },
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let channel = val
            .get("channel")
            .or_else(|| val.get("uploader"))
            .and_then(|v| v.as_str())
            .unwrap_or("YouTube")
            .to_string();
        let duration = val
            .get("duration")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as u64;
        let video_id = val
            .get("id")
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| extract_video_id(trimmed));
        let thumb_video_id = if is_playlist {
            let url_vid = extract_video_id(trimmed);
            if !url_vid.is_empty() {
                url_vid
            } else {
                entries
                    .first()
                    .map(|e| e.id.clone())
                    .unwrap_or_else(|| video_id.clone())
            }
        } else {
            video_id.clone()
        };
        let thumbnail = val
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                if !thumb_video_id.is_empty() {
                    format!("https://i.ytimg.com/vi/{thumb_video_id}/mqdefault.jpg")
                } else {
                    String::new()
                }
            });
        let thumbnail_path = self.cache_thumbnail(&thumb_video_id, &thumbnail);
        let video_count = if is_playlist {
            entries.len().max(1) as u32
        } else {
            1
        };

        let view_count = val.get("view_count").and_then(|v| v.as_u64());
        let duration_f64 = val.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let (available_heights, format_sizes) = if is_playlist {
            (vec![240, 360, 480, 720, 1080, 1440, 2160], HashMap::new())
        } else {
            extract_video_formats(&val, duration_f64)
        };

        Ok(MediaInfo {
            title,
            channel,
            url: trimmed.to_string(),
            video_id,
            duration,
            thumbnail,
            thumbnail_path,
            is_playlist,
            available_heights,
            video_count,
            view_count,
            format_sizes,
            entries,
        })
    }

    pub fn start_download(
        &self,
        req: DownloadRequest,
        on_event: Arc<dyn Fn(DownloadEvent) + Send + Sync>,
    ) -> Result<String, String> {
        let ytdlp = self
            .resolve_tool("yt-dlp")
            .ok_or("yt-dlp is not installed yet.")?;
        let ffmpeg = self
            .resolve_tool("ffmpeg")
            .ok_or("FFmpeg is not installed yet.")?;
        let deno = self.resolve_tool("deno");

        let base = PathBuf::from(&req.folder);
        let destination = if let Some(ref pl) = req.playlist_title {
            let safe: String = pl
                .chars()
                .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' })
                .take(80)
                .collect();
            base.join(safe.trim())
        } else {
            base
        };
        fs::create_dir_all(&destination)
            .map_err(|e| format!("Could not create download folder: {e}"))?;

        let settings = self.settings();
        if let Ok(mut c) = self.cancelled.lock() {
            c.remove(&req.job_id);
        }
        if let Ok(mut p) = self.paused.lock() {
            p.remove(&req.job_id);
        }

        let ctx = RunCtx {
            ytdlp,
            ffmpeg,
            deno,
            tools_dir: self.tools_dir(),
            proxy: settings.proxy,
            cookies_file: settings.cookies_file,
            relax_ssl: Arc::clone(&self.relax_ssl),
            children: Arc::clone(&self.children),
            cancelled: Arc::clone(&self.cancelled),
            paused: Arc::clone(&self.paused),
            engine_stats: Arc::clone(&self.engine_stats),
            engine_stats_path: self.data_dir.join("engine-stats.json"),
        };

        let dest_str = destination.to_string_lossy().into_owned();
        std::thread::spawn(move || {
            execute_smart_download(ctx, req, destination, on_event);
        });
        Ok(dest_str)
    }

    pub fn cancel_job(&self, job_id: &str) {
        if let Ok(mut c) = self.cancelled.lock() {
            c.insert(job_id.to_string());
        }
        if let Ok(mut guard) = self.children.lock() {
            if let Some(mut child) = guard.remove(job_id) {
                let _ = child.kill();
            }
        }
    }

    pub fn pause_job(&self, job_id: &str) {
        if let Ok(mut p) = self.paused.lock() {
            p.insert(job_id.to_string());
        }
        if let Ok(mut guard) = self.children.lock() {
            if let Some(mut child) = guard.remove(job_id) {
                let _ = child.kill();
            }
        }
    }

    pub fn cached_thumbnail_path(&self, video_id: &str) -> Option<String> {
        let safe_id: String = video_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        if safe_id.is_empty() {
            return None;
        }
        let dest = self.data_dir.join("thumb-cache").join(format!("{safe_id}.jpg"));
        dest.is_file().then(|| dest.to_string_lossy().into_owned())
    }

    pub fn cache_thumbnail(&self, video_id: &str, remote_url: &str) -> Option<String> {
        let safe_id: String = video_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        if safe_id.is_empty() {
            return None;
        }
        let cache_dir = self.data_dir.join("thumb-cache");
        let _ = fs::create_dir_all(&cache_dir);
        let dest = cache_dir.join(format!("{safe_id}.jpg"));
        if dest.is_file() {
            return Some(dest.to_string_lossy().into_owned());
        }
        // Prefer fast medium-res YouTube JPEG thumbnail (~15 KB) over giant webp/maxres.
        let fetch_url = if !safe_id.is_empty() && (remote_url.contains("ytimg.com") || remote_url.is_empty()) {
            format!("https://i.ytimg.com/vi/{safe_id}/mqdefault.jpg")
        } else {
            remote_url.to_string()
        };
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(6))
            .build()
            .ok()?;
        let resp = client.get(&fetch_url).send().ok()?;
        if !resp.status().is_success() {
            // Fall back to the exact remote URL if ytimg mqdefault returned 404.
            if fetch_url != remote_url && !remote_url.is_empty() {
                let fallback = client.get(remote_url).send().ok()?;
                if !fallback.status().is_success() {
                    return None;
                }
                let bytes = fallback.bytes().ok()?;
                if bytes.len() < 128 {
                    return None;
                }
                fs::write(&dest, &bytes).ok()?;
                return Some(dest.to_string_lossy().into_owned());
            }
            return None;
        }
        let bytes = resp.bytes().ok()?;
        if bytes.len() < 128 {
            return None;
        }
        fs::write(&dest, &bytes).ok()?;
        Some(dest.to_string_lossy().into_owned())
    }
}

fn format_byte_size(fmt: &serde_json::Value, duration: f64) -> Option<u64> {
    fmt.get("filesize")
        .or_else(|| fmt.get("filesize_approx"))
        .and_then(|v| v.as_f64())
        .filter(|v| *v > 0.0)
        .or_else(|| {
            let tbr = fmt.get("tbr").and_then(|v| v.as_f64()).filter(|v| *v > 0.0)?;
            (duration > 0.0).then_some(tbr * duration * 125.0)
        })
        .map(|v| v.round() as u64)
}

fn extract_video_formats(val: &serde_json::Value, duration: f64) -> (Vec<u32>, HashMap<String, u64>) {
    let mut sizes: HashMap<String, u64> = HashMap::new();
    let Some(formats) = val.get("formats").and_then(|f| f.as_array()) else {
        return (vec![240, 360, 480, 720, 1080], sizes);
    };

    let mut best_audio: u64 = 0;
    let mut found_heights: Vec<u32> = Vec::new();
    for fmt in formats {
        if let Some(h) = fmt.get("height").and_then(|v| v.as_u64()) {
            found_heights.push(h as u32);
        }
        let vcodec = fmt.get("vcodec").and_then(|v| v.as_str()).unwrap_or("");
        let acodec = fmt.get("acodec").and_then(|v| v.as_str()).unwrap_or("");
        if vcodec == "none" && !acodec.is_empty() && acodec != "none" {
            if let Some(bytes) = format_byte_size(fmt, duration) {
                best_audio = best_audio.max(bytes);
            }
        }
    }
    if best_audio > 0 {
        sizes.insert("audio".into(), best_audio);
    }

    let canonical = [240_u32, 360, 480, 720, 1080, 1440, 2160];
    let available: Vec<u32> = canonical
        .into_iter()
        .filter(|h| found_heights.iter().any(|found| *found >= *h))
        .collect();

    let mut best_overall: u64 = 0;
    for target in canonical {
        let mut chosen: Option<u64> = None;
        for fmt in formats {
            let Some(h) = fmt.get("height").and_then(|v| v.as_u64()).map(|v| v as u32) else {
                continue;
            };
            if h > target || h < target.saturating_sub(100) {
                continue;
            }
            let Some(bytes) = format_byte_size(fmt, duration) else {
                continue;
            };
            let acodec = fmt.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let total = if acodec == "none" {
                bytes.saturating_add(best_audio)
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
    if best_overall > 0 {
        sizes.insert("best".into(), best_overall);
    }

    let heights = if available.is_empty() {
        vec![240, 360, 480, 720, 1080]
    } else {
        available
    };
    (heights, sizes)
}
