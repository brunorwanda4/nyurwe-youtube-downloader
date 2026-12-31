use std::sync::mpsc::{self, Receiver, Sender};

use forest_core::ForestCore;
use forest_core::models::{
    CustomPlaylist, DownloadEvent, DownloadRequest, EngineStatus, HistoryItem, JobStatus,
    MediaInfo, PersistedJob,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRoute {
    Home,
    Downloads,
    History,
    Playlists,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadsFilter {
    All,
    Active,
    Queued,
    Done,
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
    pub request: DownloadRequest,
}

impl UiJob {
    pub fn from_persisted(p: PersistedJob) -> Self {
        Self {
            seq: p.seq,
            id: p.id,
            title: p.title,
            detail: p.detail,
            url: p.url,
            thumbnail_path: p.thumbnail_path,
            folder: p.folder,
            status: p.status,
            percent: p.percent,
            status_text: p.status_text,
            engine: p.engine,
            downloaded_bytes: p.downloaded_bytes,
            total_bytes: p.total_bytes,
            speed_bps: None,
            eta_secs: None,
            error: p.error,
            request: p.request,
        }
    }

    pub fn to_persisted(&self) -> PersistedJob {
        PersistedJob {
            seq: self.seq,
            id: self.id.clone(),
            title: self.title.clone(),
            detail: self.detail.clone(),
            url: self.url.clone(),
            thumbnail_path: self.thumbnail_path.clone(),
            folder: self.folder.clone(),
            status: self.status.clone(),
            percent: self.percent,
            status_text: self.status_text.clone(),
            engine: self.engine.clone(),
            downloaded_bytes: self.downloaded_bytes,
            total_bytes: self.total_bytes,
            error: self.error.clone(),
            request: self.request.clone(),
        }
    }
}

pub enum CoreMessage {
    Inspected {
        seq: u64,
        result: Result<MediaInfo, String>,
    },
    Download(DownloadEvent),
    PlaylistUrlAdded {
        playlist_id: String,
        result: Result<(usize, usize, usize, String), String>,
    },
    HistoryThumbnailsUpdated(Vec<(String, String)>),
    JobThumbnailsUpdated(Vec<(String, String)>),
    CookiesSynced(Result<String, String>),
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
    pub concurrency: usize,
    pub downloads_filter: DownloadsFilter,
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
        let concurrency = core.settings().concurrency.clamp(1, 5);
        let playlists = core.playlists();
        let history = core.history();
        let engine_stats = core.engine_stats();
        let restored_jobs: Vec<UiJob> = core
            .load_queue()
            .into_iter()
            .map(UiJob::from_persisted)
            .collect();
        let next_seq = restored_jobs
            .iter()
            .map(|j| j.seq)
            .max()
            .unwrap_or(0)
            + 1;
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
            jobs: restored_jobs,
            concurrency,
            downloads_filter: DownloadsFilter::All,
            next_seq,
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

    pub fn queued_download_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.status == JobStatus::Queued)
            .count()
    }

    pub fn paused_download_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.status == JobStatus::Paused)
            .count()
    }

    pub fn resumable_download_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| matches!(j.status, JobStatus::Paused | JobStatus::Queued))
            .count()
    }

    pub fn save_queue_to_disk(&self) {
        let persisted: Vec<PersistedJob> = self.jobs.iter().map(UiJob::to_persisted).collect();
        self.core.save_queue(&persisted);
    }

    pub fn done_download_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.status == JobStatus::Success)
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
            .filter(|j| match self.downloads_filter {
                DownloadsFilter::All => true,
                DownloadsFilter::Active => matches!(j.status, JobStatus::Running | JobStatus::Paused),
                DownloadsFilter::Queued => j.status == JobStatus::Queued,
                DownloadsFilter::Done => j.status == JobStatus::Success,
            })
            .filter(|j| {
                q.is_empty()
                    || j.title.to_ascii_lowercase().contains(&q)
                    || j.detail.to_ascii_lowercase().contains(&q)
            })
            .collect();
        list.sort_by_key(|j| (j.status.sort_rank(), j.seq));
        list
    }
}
