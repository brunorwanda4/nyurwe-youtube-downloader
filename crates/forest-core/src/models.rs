use std::collections::HashMap;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Video,
    Audio,
    Playlist,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobStatus {
    Running,
    Paused,
    Queued,
    Success,
    Error,
    Cancelled,
}

impl JobStatus {
    pub fn sort_rank(&self) -> u8 {
        match self {
            JobStatus::Running => 0,
            JobStatus::Paused => 1,
            JobStatus::Queued => 2,
            JobStatus::Error => 3,
            JobStatus::Cancelled => 4,
            JobStatus::Success => 5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistTrack {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration: u64,
    pub thumbnail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub title: String,
    pub channel: String,
    pub url: String,
    pub video_id: String,
    pub duration: u64,
    pub thumbnail: String,
    pub thumbnail_path: Option<String>,
    pub is_playlist: bool,
    pub available_heights: Vec<u32>,
    pub video_count: u32,
    pub view_count: Option<u64>,
    pub format_sizes: HashMap<String, u64>,
    pub entries: Vec<PlaylistTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPlaylist {
    pub id: String,
    pub title: String,
    pub mode: String,         // "audio" | "video"
    pub audio_format: String, // "mp3" | "m4a" | "opus" | "wav"
    pub quality: String,      // "best" | "1080" | "720" | "320" ...
    pub folder: String,
    pub created_at_ms: u64,
    pub tracks: Vec<PlaylistTrack>,
}

impl CustomPlaylist {
    pub fn detail_label(&self) -> String {
        if self.mode == "audio" {
            let q = if self.quality == "best" {
                "Best quality".to_string()
            } else {
                format!("{} kbps", self.quality)
            };
            format!("{} · {}", self.audio_format.to_uppercase(), q)
        } else {
            let q = if self.quality == "best" {
                "Best available".to_string()
            } else {
                format!("{}p", self.quality)
            };
            format!("{q} · MP4")
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMetric {
    pub successes: u32,
    pub failures: u32,
    pub consecutive_failures: u32,
    pub avg_speed_bps: f64,
    pub avg_duration_ms: f64,
    pub last_used_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub download_folder: Option<String>,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub cookies_file: Option<String>,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
}

fn default_concurrency() -> usize {
    3
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub job_id: String,
    pub url: String,
    pub title: String,
    pub mode: String,         // "audio" | "video"
    pub quality: String,      // "best" | "2160" | "1440" | "1080" | "720" | "480" | "360" | "240" | "320" ...
    #[serde(default = "default_mp4")]
    pub video_format: String, // "mp4" | "mkv" | "webm"
    #[serde(default = "default_mp3")]
    pub audio_format: String, // "mp3" | "m4a" | "opus" | "flac" | "wav"
    #[serde(default)]
    pub embed_subtitles: bool,
    #[serde(default = "default_true")]
    pub embed_thumbnail: bool,
    #[serde(default = "default_true")]
    pub embed_metadata: bool,
    #[serde(default)]
    pub sponsorblock: bool,
    pub folder: String,
    #[serde(default)]
    pub playlist_title: Option<String>,
    #[serde(default)]
    pub item_index: Option<u32>,
}

fn default_mp4() -> String {
    "mp4".into()
}
fn default_mp3() -> String {
    "mp3".into()
}
fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedJob {
    pub seq: usize,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub url: String,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    pub folder: String,
    pub status: JobStatus,
    pub percent: f64,
    pub status_text: String,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub downloaded_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
    pub request: DownloadRequest,
}

#[derive(Clone, Debug)]
pub enum DownloadEvent {
    EngineChanged {
        job_id: String,
        engine: String,
        message: String,
    },
    Progress {
        job_id: String,
        percent: f64,
        status_text: String,
        downloaded_bytes: Option<u64>,
        total_bytes: Option<u64>,
        speed_bps: Option<f64>,
        eta_secs: Option<u64>,
    },
    Done {
        job_id: String,
        engine: String,
        folder: String,
    },
    Paused {
        job_id: String,
    },
    Cancelled {
        job_id: String,
    },
    Failed {
        job_id: String,
        error: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: String,
    pub video_id: String,
    pub url: String,
    pub title: String,
    pub detail: String,
    pub folder: String,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    pub status: JobStatus,
    pub engine: Option<String>,
    pub updated_at_ms: u64,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx <= 1 {
        format!("{:.0} {}", val, UNITS[idx])
    } else {
        format!("{:.1} {}", val, UNITS[idx])
    }
}

pub fn format_speed(bps: f64) -> String {
    if !bps.is_finite() || bps <= 0.0 {
        return String::new();
    }
    format!("{}/s", format_bytes(bps.round() as u64))
}

pub fn format_views(views: u64) -> String {
    if views >= 1_000_000_000 {
        format!("{:.1}B views", views as f64 / 1_000_000_000.0)
    } else if views >= 1_000_000 {
        format!("{:.1}M views", views as f64 / 1_000_000.0)
    } else if views >= 1_000 {
        format!("{:.0}K views", views as f64 / 1_000.0)
    } else {
        format!("{views} views")
    }
}

pub fn format_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn extract_video_id(raw_url: &str) -> String {
    if let Ok(parsed) = url::Url::parse(raw_url.trim()) {
        if let Some(host) = parsed.host_str() {
            if host.contains("youtu.be") {
                if let Some(seg) = parsed.path_segments().and_then(|mut s| s.next()) {
                    if !seg.is_empty() {
                        return seg.to_string();
                    }
                }
            }
            for (k, v) in parsed.query_pairs() {
                if k == "v" && !v.is_empty() {
                    return v.to_string();
                }
            }
            let segs: Vec<&str> = parsed
                .path_segments()
                .map(|s| s.filter(|p| !p.is_empty()).collect())
                .unwrap_or_default();
            if segs.len() >= 2 && matches!(segs[0], "shorts" | "embed" | "live") {
                return segs[1].to_string();
            }
        }
    }
    String::new()
}
