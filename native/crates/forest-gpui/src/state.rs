use std::sync::mpsc::{self, Receiver, Sender};

use forest_core::ForestCore;
use forest_core::models::{
    CustomPlaylist, DownloadEvent, EngineStatus, HistoryItem, JobStatus, MediaInfo,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRoute {
    Home,
    Downloads,
    History,
    Playlists,
    Settings,
}

#[derive(Debug, Clone)]
pub struct UiJob {
    pub seq: usize,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub url: String,
    pub thumbnail_path: Option<String>,
    pub folder: String,
    pub status: JobStatus,
    pub percent: f64,
    pub status_text: String,
    pub engine: Option<String>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed_bps: Option<f64>,
    pub eta_secs: Option<u64>,
    pub error: Option<String>,
}

pub enum CoreMessage {
    Inspected(Result<MediaInfo, String>),
    Download(DownloadEvent),
    PlaylistUrlAdded {
        playlist_id: String,
        result: Result<(usize, usize, usize, String), String>,
    },
}

pub struct AppModel {
    pub core: ForestCore,
    pub route: AppRoute,
    pub mode: String,         // "video" | "audio"
    pub quality: String,      // "best" | "2160" | "1440" | "1080" | "720" | "480" | "360" | "240" | "320" ...
    pub video_format: String, // "mp4" | "mkv" | "webm"
    pub audio_format: String, // "mp3" | "m4a" | "opus" | "flac" | "wav"
    pub embed_subtitles: bool,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub sponsorblock: bool,
    pub inspecting: bool,
    pub media: Option<MediaInfo>,
    pub notice: Option<(bool, String)>,
    pub jobs: Vec<UiJob>,
    pub next_seq: usize,
    pub playlists: Vec<CustomPlaylist>,
    pub selected_playlist_id: Option<String>,
    pub combine_selected: Vec<String>,
    pub history: Vec<HistoryItem>,
    pub engine_stats: Vec<EngineStatus>,
    pub tx: Sender<CoreMessage>,
    pub rx: Receiver<CoreMessage>,
}

impl AppModel {
    pub fn new() -> Self {
        let core = ForestCore::open_default();
        let playlists = core.playlists();
        let history = core.history();
        let engine_stats = core.engine_stats();
        let (tx, rx) = mpsc::channel();
        Self {
            core,
            route: AppRoute::Home,
            mode: "video".into(),
            quality: "best".into(),
            video_format: "mp4".into(),
            audio_format: "mp3".into(),
            embed_subtitles: false,
            embed_thumbnail: true,
            embed_metadata: true,
            sponsorblock: false,
            inspecting: false,
            media: None,
            notice: None,
            jobs: Vec::new(),
            next_seq: 1,
            playlists,
            selected_playlist_id: None,
            combine_selected: Vec::new(),
            history,
            engine_stats,
            tx,
            rx,
        }
    }

    pub fn active_download_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.status == JobStatus::Running)
            .count()
    }

    pub fn primary_engine_name(&self) -> String {
        self.engine_stats
            .first()
            .map(|e| e.name.clone())
            .unwrap_or_else(|| "yt-dlp".into())
    }

    pub fn sorted_jobs(&self, search_query: &str) -> Vec<&UiJob> {
        let q = search_query.trim().to_ascii_lowercase();
        let mut list: Vec<&UiJob> = self
            .jobs
            .iter()
            .filter(|j| {
                q.is_empty()
                    || j.title.to_ascii_lowercase().contains(&q)
                    || j.detail.to_ascii_lowercase().contains(&q)
            })
            .collect();
        list.sort_by_key(|j| j.status.sort_rank());
        list
    }
}
