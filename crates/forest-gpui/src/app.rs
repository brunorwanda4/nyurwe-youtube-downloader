use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forest_core::models::{
    DownloadEvent, DownloadRequest, HistoryItem, JobStatus, PlaylistTrack, extract_video_id, now_ms,
};
use gpui_kit::component::input::InputEvent;
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, ScrollHandle, Styled,
    Subscription, Task, Window, div, px,
};

use crate::common::scroll_area::ScrollbarMode;
use crate::common::sidebar::{SidebarContextState, SidebarInset, SidebarProvider};
use crate::common::{InputState, ScrollArea};
use crate::components::footer::render_footer;
use crate::components::job_card::JobAction;
use crate::components::sidebar::{SidebarProps, render_sidebar};
use crate::screens::{
    downloads::render_downloads, history::render_history, home::render_home,
    playlists::render_playlists, settings::render_settings,
};
use crate::state::{AppModel, AppRoute, CoreMessage, UiJob};
use crate::theme::SemanticTheme;
use crate::window_state::{self, SavedWindowState};

pub struct ForestRootView {
    pub model: AppModel,
    pub theme: SemanticTheme,
    pub sidebar_state: Entity<SidebarContextState>,
    pub scroll_handle: ScrollHandle,
    pub url_input: Entity<InputState>,
    pub download_search_input: Entity<InputState>,
    pub history_search_input: Entity<InputState>,
    pub new_playlist_input: Entity<InputState>,
    pub add_to_playlist_input: Entity<InputState>,
    pub last_inspected_url: String,
    pub inspect_seq: u64,
    shared_window_state: Option<Arc<Mutex<SavedWindowState>>>,
    _window_state_save_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn is_youtube_link(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    let has_host = lower.contains("youtube.com/") || lower.contains("youtu.be/");
    if !has_host {
        return false;
    }
    // Make sure it's a complete watch/shorts/playlist/youtu.be link, not just "https://youtube.com/"
    lower.contains("v=")
        || lower.contains("list=")
        || lower.contains("/shorts/")
        || lower.contains("/live/")
        || lower.contains("youtu.be/")
}

impl ForestRootView {
    pub fn new(
        shared_window_state: Option<Arc<Mutex<SavedWindowState>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Paste a YouTube video, song, or playlist link…")
        });
        let download_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search downloads…")
        });
        let history_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search history…")
        });
        let new_playlist_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("New playlist name (e.g. Road Trip Mix)…")
        });
        let add_to_playlist_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Paste YouTube song or playlist URL (duplicates skipped)…")
        });

        // Lightweight event pump: only notifies GPUI when core sends an event.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let ok = this.update(cx, |view, cx| {
                    if view.drain_core_messages() {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut model = AppModel::new();
        // Hydrate per-video thumbnails for existing history items (also repairing any old shared cover).
        let mut missing_history_thumbs: Vec<(String, String)> = Vec::new();
        for item in &mut model.history {
            if item.video_id.is_empty() {
                continue;
            }
            let expected_suffix = format!("{}.jpg", item.video_id);
            let has_own = item
                .thumbnail_path
                .as_deref()
                .is_some_and(|p| p.ends_with(&expected_suffix));
            if !has_own {
                if let Some(cached) = model.core.cached_thumbnail_path(&item.video_id) {
                    item.thumbnail_path = Some(cached);
                } else {
                    item.thumbnail_path = None;
                    missing_history_thumbs.push((item.id.clone(), item.video_id.clone()));
                }
            }
        }
        if !missing_history_thumbs.is_empty() {
            let core_bg = model.core.clone();
            let tx_bg = model.tx.clone();
            std::thread::spawn(move || {
                let mut resolved = Vec::new();
                for (id, vid) in missing_history_thumbs.into_iter().take(40) {
                    if let Some(path) = core_bg.cache_thumbnail(&vid, "") {
                        resolved.push((id, path));
                    }
                }
                if !resolved.is_empty() {
                    let _ = tx_bg.send(CoreMessage::HistoryThumbnailsUpdated(resolved));
                }
            });
        }

        // Hydrate per-track thumbnails for restored queue jobs, prioritizing Running/Paused/Queued first!
        let mut missing_job_thumbs: Vec<(u8, usize, String, String)> = Vec::new();
        for job in &mut model.jobs {
            let vid = extract_video_id(&job.url);
            if vid.is_empty() {
                continue;
            }
            let expected_suffix = format!("{vid}.jpg");
            let has_own = job
                .thumbnail_path
                .as_deref()
                .is_some_and(|p| p.ends_with(&expected_suffix));
            if !has_own {
                if let Some(cached) = model.core.cached_thumbnail_path(&vid) {
                    job.thumbnail_path = Some(cached);
                } else {
                    job.thumbnail_path = None;
                    missing_job_thumbs.push((job.status.sort_rank(), job.seq, job.id.clone(), vid));
                }
            }
        }
        missing_job_thumbs.sort_by_key(|(rank, seq, _, _)| (*rank, *seq));
        if !missing_job_thumbs.is_empty() {
            let core_bg = model.core.clone();
            let tx_bg = model.tx.clone();
            std::thread::spawn(move || {
                let mut batch = Vec::new();
                for (_, _, id, vid) in missing_job_thumbs.into_iter().take(60) {
                    if let Some(path) = core_bg.cache_thumbnail(&vid, "") {
                        batch.push((id, path));
                        if batch.len() >= 4 {
                            let _ = tx_bg.send(CoreMessage::JobThumbnailsUpdated(
                                std::mem::take(&mut batch),
                            ));
                        }
                    }
                }
                if !batch.is_empty() {
                    let _ = tx_bg.send(CoreMessage::JobThumbnailsUpdated(batch));
                }
            });
        }

        let url_sub = cx.subscribe_in(&url_input, window, |this, input, event: &InputEvent, window, cx| {
            match event {
                InputEvent::Change => {
                    let raw = input.read(cx).value().trim().to_string();
                    if raw.is_empty() {
                        this.last_inspected_url.clear();
                        this.model.media = None;
                        this.model.inspecting = false;
                        this.model.notice = None;
                        cx.notify();
                    } else if is_youtube_link(&raw) && raw != this.last_inspected_url {
                        this.trigger_inspect(window, cx);
                    }
                }
                InputEvent::PressEnter { .. } => {
                    this.trigger_inspect(window, cx);
                }
                _ => {}
            }
        });

        let initial_viewport_w = f32::from(window.viewport_size().width);
        let initial_sidebar_open = window_state::should_auto_expand_sidebar(initial_viewport_w);
        let sidebar_state = cx.new(|_| SidebarContextState::new(initial_sidebar_open));

        let bounds_sub = cx.observe_window_bounds(window, |this, window, cx| {
            this.record_window_bounds(window, cx);
        });

        let weak_self = cx.weak_entity();
        let key_sub = cx.intercept_keystrokes(move |event, _window, cx| {
            let ks = &event.keystroke;
            if !(ks.modifiers.control || ks.modifiers.platform)
                || ks.modifiers.alt
                || ks.modifiers.shift
            {
                return;
            }
            let key = ks.key.to_ascii_lowercase();
            let target_route = match key.as_str() {
                "1" => Some(AppRoute::Home),
                "2" => Some(AppRoute::Downloads),
                "3" => Some(AppRoute::History),
                "4" => Some(AppRoute::Playlists),
                "5" => Some(AppRoute::Settings),
                _ => None,
            };

            if key == "b" {
                let _ = weak_self.update(cx, |this, cx| {
                    this.sidebar_state.update(cx, |s, cx| {
                        s.open = !s.open;
                        cx.notify();
                    });
                    cx.notify();
                });
                cx.stop_propagation();
            } else if let Some(route) = target_route {
                let _ = weak_self.update(cx, |this, cx| {
                    this.model.route = route;
                    this.model.notice = None;
                    cx.notify();
                });
                cx.stop_propagation();
            }
        });

        let mut view = Self {
            model,
            theme: SemanticTheme::forest_dark(),
            sidebar_state,
            scroll_handle: ScrollHandle::new(),
            url_input,
            download_search_input,
            history_search_input,
            new_playlist_input,
            add_to_playlist_input,
            last_inspected_url: String::new(),
            inspect_seq: 0,
            shared_window_state,
            _window_state_save_task: None,
            _subscriptions: vec![url_sub, key_sub, bounds_sub],
        };
        view.record_window_bounds(window, cx);
        view
    }

    fn record_window_bounds(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(ref shared) = self.shared_window_state else {
            return;
        };
        let bounds = window.bounds();
        let is_maximized = window.is_maximized();
        let is_fullscreen = window.is_fullscreen();

        let changed = shared
            .lock()
            .map(|mut locked| locked.update_from_bounds(bounds, is_maximized, is_fullscreen))
            .unwrap_or(false);

        if changed {
            let state_arc = Arc::clone(shared);
            self._window_state_save_task = Some(cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(
                        window_state::WINDOW_STATE_SAVE_DEBOUNCE_MS,
                    ))
                    .await;
                if let Ok(snapshot) = state_arc.lock().map(|s| s.clone()) {
                    let _ = window_state::save_window_state(&snapshot);
                }
            }));
        }
    }

    fn drain_core_messages(&mut self) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.model.rx.try_recv() {
            changed = true;
            match msg {
                CoreMessage::Inspected { seq, result } => {
                    if seq != self.inspect_seq {
                        continue;
                    }
                    self.model.inspecting = false;
                    match result {
                        Ok(info) => {
                            self.model.media = Some(info);
                            self.model.notice = None;
                        }
                        Err(err) => {
                            self.model.media = None;
                            self.model.notice = Some((false, err));
                        }
                    }
                }
                CoreMessage::PlaylistUrlAdded { playlist_id, result } => match result {
                    Ok((added, skipped, _, source_title)) => {
                        self.model.playlists = self.model.core.playlists();
                        self.model.selected_playlist_id = Some(playlist_id);
                        let msg = if added == 0 {
                            format!("All {skipped} songs from \"{source_title}\" are already in this playlist.")
                        } else if skipped > 0 {
                            format!("Added {added} new songs from \"{source_title}\" ({skipped} duplicates skipped).")
                        } else {
                            format!("Added {added} songs from \"{source_title}\".")
                        };
                        self.model.notice = Some((true, msg));
                    }
                    Err(err) => {
                        self.model.notice = Some((false, err));
                    }
                },
                CoreMessage::Download(ev) => self.apply_download_event(ev),
                CoreMessage::HistoryThumbnailsUpdated(pairs) => {
                    for (id, path) in pairs {
                        if let Some(item) = self.model.history.iter_mut().find(|h| h.id == id) {
                            item.thumbnail_path = Some(path);
                        }
                    }
                }
                CoreMessage::JobThumbnailsUpdated(pairs) => {
                    for (id, path) in pairs {
                        if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == id) {
                            job.thumbnail_path = Some(path);
                        }
                    }
                }
                CoreMessage::CookiesSynced(res) => match res {
                    Ok(path) => {
                        self.model.notice = Some((
                            true,
                            format!("Signed in! YouTube cookies saved to {path}"),
                        ));
                    }
                    Err(err) => {
                        self.model.notice = Some((false, err));
                    }
                },
            }
        }
        changed
    }

    fn apply_download_event(&mut self, ev: DownloadEvent) {
        match ev {
            DownloadEvent::EngineChanged {
                job_id,
                engine,
                message,
            } => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.engine = Some(engine);
                    job.status_text = message;
                }
            }
            DownloadEvent::Progress {
                job_id,
                percent,
                status_text,
                downloaded_bytes,
                total_bytes,
                speed_bps,
                eta_secs,
            } => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.percent = percent;
                    if !status_text.is_empty() {
                        job.status_text = status_text;
                    }
                    if downloaded_bytes.is_some() {
                        job.downloaded_bytes = downloaded_bytes;
                    }
                    if total_bytes.is_some() {
                        job.total_bytes = total_bytes;
                    }
                    job.speed_bps = speed_bps;
                    job.eta_secs = eta_secs;
                }
            }
            DownloadEvent::Done {
                job_id,
                engine,
                folder,
            } => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Success;
                    job.percent = 100.0;
                    job.engine = Some(engine.clone());
                    job.folder = folder.clone();
                    job.speed_bps = None;
                    job.eta_secs = Some(0);
                    let vid = extract_video_id(&job.url);
                    let thumb_path = self
                        .model
                        .core
                        .cached_thumbnail_path(&vid)
                        .or_else(|| job.thumbnail_path.clone());
                    let hist_id = job.id.clone();
                    let hist = HistoryItem {
                        id: hist_id.clone(),
                        video_id: vid.clone(),
                        url: job.url.clone(),
                        title: job.title.clone(),
                        detail: job.detail.clone(),
                        folder,
                        thumbnail_path: thumb_path.clone(),
                        status: JobStatus::Success,
                        engine: Some(engine),
                        updated_at_ms: now_ms(),
                    };
                    self.model.core.record_history(hist);
                    self.model.history = self.model.core.history();
                    // Fetch this track's own unique thumbnail in background if not cached yet.
                    if thumb_path.is_none() && !vid.is_empty() {
                        let core_bg = self.model.core.clone();
                        let tx_bg = self.model.tx.clone();
                        std::thread::spawn(move || {
                            if let Some(path) = core_bg.cache_thumbnail(&vid, "") {
                                let _ = tx_bg.send(CoreMessage::HistoryThumbnailsUpdated(vec![(
                                    hist_id, path,
                                )]));
                            }
                        });
                    }
                }
                self.model.engine_stats = self.model.core.engine_stats();
                self.pump_queue();
                self.model.save_queue_to_disk();
            }
            DownloadEvent::Paused { job_id } => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Paused;
                    job.speed_bps = None;
                }
                self.pump_queue();
                self.model.save_queue_to_disk();
            }
            DownloadEvent::Cancelled { job_id } => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Cancelled;
                    job.speed_bps = None;
                }
                self.pump_queue();
                self.model.save_queue_to_disk();
            }
            DownloadEvent::Failed { job_id, error } => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Error;
                    job.error = Some(error);
                    job.speed_bps = None;
                }
                self.model.engine_stats = self.model.core.engine_stats();
                self.pump_queue();
                self.model.save_queue_to_disk();
            }
        }
    }

    pub fn trigger_inspect(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.url_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.model.notice = Some((false, "Paste a YouTube link first.".into()));
            cx.notify();
            return;
        }
        self.last_inspected_url = raw.clone();
        self.inspect_seq = self.inspect_seq.wrapping_add(1);
        let seq = self.inspect_seq;
        self.model.inspecting = true;
        self.model.notice = None;
        let core = self.model.core.clone();
        let tx = self.model.tx.clone();
        std::thread::spawn(move || {
            let result = core.inspect_url(&raw);
            let _ = tx.send(CoreMessage::Inspected { seq, result });
        });
        cx.notify();
    }

    pub fn start_current_download(&mut self, cx: &mut Context<Self>) {
        let Some(media) = self.model.media.clone() else {
            return;
        };
        let folder = self
            .model
            .core
            .settings()
            .download_folder
            .unwrap_or_else(|| ".".into());

        if media.is_playlist && !media.entries.is_empty() {
            let mut to_fetch_thumbs: Vec<(String, String)> = Vec::new();
            for (idx, entry) in media.entries.iter().enumerate() {
                let own_thumb = self.model.core.cached_thumbnail_path(&entry.id);
                let job_id = self.enqueue_single_download(
                    entry.title.clone(),
                    entry.url.clone(),
                    own_thumb.clone(),
                    folder.clone(),
                    Some(media.title.clone()),
                    Some((idx + 1) as u32),
                );
                if own_thumb.is_none() && !entry.id.is_empty() && to_fetch_thumbs.len() < 40 {
                    to_fetch_thumbs.push((job_id, entry.id.clone()));
                }
            }
            if !to_fetch_thumbs.is_empty() {
                let core_bg = self.model.core.clone();
                let tx_bg = self.model.tx.clone();
                std::thread::spawn(move || {
                    let mut batch = Vec::new();
                    for (jid, vid) in to_fetch_thumbs {
                        if let Some(path) = core_bg.cache_thumbnail(&vid, "") {
                            batch.push((jid, path));
                            if batch.len() >= 6 {
                                let _ = tx_bg.send(CoreMessage::JobThumbnailsUpdated(
                                    std::mem::take(&mut batch),
                                ));
                            }
                        }
                    }
                    if !batch.is_empty() {
                        let _ = tx_bg.send(CoreMessage::JobThumbnailsUpdated(batch));
                    }
                });
            }
        } else {
            self.enqueue_single_download(
                media.title,
                media.url,
                media.thumbnail_path,
                folder,
                None,
                None,
            );
        }
        self.pump_queue();
        self.model.save_queue_to_disk();
        self.model.route = AppRoute::Downloads;
        cx.notify();
    }

    fn enqueue_single_download(
        &mut self,
        title: String,
        url: String,
        thumbnail_path: Option<String>,
        folder: String,
        playlist_title: Option<String>,
        item_index: Option<u32>,
    ) -> String {
        let seq = self.model.next_seq;
        self.model.next_seq += 1;
        let job_id = format!("job-{}-{}", now_ms(), seq);
        let detail = if self.model.mode == "audio" {
            format!(
                "Audio · {} · {}",
                self.model.audio_format.to_uppercase(),
                if self.model.quality == "best" {
                    "Best".to_string()
                } else {
                    format!("{} kbps", self.model.quality)
                }
            )
        } else {
            format!(
                "Video · {} · {}",
                if self.model.quality == "best" {
                    "Best".to_string()
                } else {
                    format!("{}p", self.model.quality)
                },
                self.model.video_format.to_uppercase()
            )
        };

        let request = DownloadRequest {
            job_id: job_id.clone(),
            url: url.clone(),
            title: title.clone(),
            mode: self.model.mode.clone(),
            quality: self.model.quality.clone(),
            video_format: self.model.video_format.clone(),
            audio_format: self.model.audio_format.clone(),
            embed_subtitles: self.model.embed_subtitles,
            embed_thumbnail: self.model.embed_thumbnail,
            embed_metadata: self.model.embed_metadata,
            sponsorblock: self.model.sponsorblock,
            folder: folder.clone(),
            playlist_title,
            item_index,
        };

        let returned_id = job_id.clone();
        self.model.jobs.push(UiJob {
            seq,
            id: job_id,
            title,
            detail,
            url,
            thumbnail_path,
            folder,
            status: JobStatus::Queued,
            percent: 0.0,
            status_text: "Queued".into(),
            engine: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            error: None,
            request,
        });
        returned_id
    }

    fn launch_job_by_id(&mut self, job_id: &str) {
        let primary_engine = self.model.primary_engine_name();
        let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) else {
            return;
        };
        job.status = JobStatus::Running;
        job.status_text = "Starting…".into();
        job.error = None;
        job.engine = Some(primary_engine);
        let need_thumb = job.thumbnail_path.is_none();
        let vid = extract_video_id(&job.url);
        let jid_bg = job.id.clone();
        let req = job.request.clone();

        if need_thumb && !vid.is_empty() {
            let core_bg = self.model.core.clone();
            let tx_bg = self.model.tx.clone();
            std::thread::spawn(move || {
                if let Some(path) = core_bg.cache_thumbnail(&vid, "") {
                    let _ = tx_bg.send(CoreMessage::JobThumbnailsUpdated(vec![(jid_bg, path)]));
                }
            });
        }

        let tx = self.model.tx.clone();
        let cb: Arc<dyn Fn(DownloadEvent) + Send + Sync> = Arc::new(move |ev| {
            let _ = tx.send(CoreMessage::Download(ev));
        });

        if let Err(err) = self.model.core.start_download(req, cb) {
            if let Some(j) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                j.status = JobStatus::Error;
                j.error = Some(err);
            }
        }
    }

    /// Starts queued jobs up to `self.model.concurrency` (1..=5 simultaneous).
    fn pump_queue(&mut self) {
        let limit = self.model.concurrency.clamp(1, 5);
        while self.model.active_download_count() < limit {
            let next_id = self
                .model
                .jobs
                .iter()
                .find(|j| j.status == JobStatus::Queued)
                .map(|j| j.id.clone());
            match next_id {
                Some(id) => self.launch_job_by_id(&id),
                None => break,
            }
        }
    }

    pub fn set_concurrency(&mut self, value: usize, cx: &mut Context<Self>) {
        let clamped = value.clamp(1, 5);
        self.model.concurrency = clamped;
        self.model.core.update_settings(|s| s.concurrency = clamped);
        self.pump_queue();
        cx.notify();
    }

    pub fn pause_all_downloads(&mut self, cx: &mut Context<Self>) {
        let running_ids: Vec<String> = self
            .model
            .jobs
            .iter()
            .filter(|j| j.status == JobStatus::Running)
            .map(|j| j.id.clone())
            .collect();
        for job in &mut self.model.jobs {
            if job.status == JobStatus::Queued {
                job.status = JobStatus::Paused;
                job.status_text = "Paused".into();
            }
        }
        for id in running_ids {
            self.model.core.pause_job(&id);
        }
        self.model.save_queue_to_disk();
        cx.notify();
    }

    pub fn resume_all_downloads(&mut self, cx: &mut Context<Self>) {
        for job in &mut self.model.jobs {
            if job.status == JobStatus::Paused {
                job.status = JobStatus::Queued;
                job.error = None;
                job.status_text = "Queued".into();
            }
        }
        self.pump_queue();
        self.model.save_queue_to_disk();
        cx.notify();
    }

    pub fn pause_playlist_jobs(&mut self, playlist_title: &str, cx: &mut Context<Self>) {
        let mut running_ids = Vec::new();
        for job in &mut self.model.jobs {
            if job.request.playlist_title.as_deref() != Some(playlist_title) {
                continue;
            }
            if job.status == JobStatus::Running {
                running_ids.push(job.id.clone());
                job.status = JobStatus::Paused;
                job.speed_bps = None;
            } else if job.status == JobStatus::Queued {
                job.status = JobStatus::Paused;
                job.status_text = "Paused".into();
            }
        }
        for id in running_ids {
            self.model.core.pause_job(&id);
        }
        self.pump_queue();
        self.model.save_queue_to_disk();
        cx.notify();
    }

    pub fn resume_playlist_jobs(&mut self, playlist_title: &str, cx: &mut Context<Self>) {
        for job in &mut self.model.jobs {
            if job.request.playlist_title.as_deref() != Some(playlist_title) {
                continue;
            }
            if matches!(job.status, JobStatus::Paused | JobStatus::Error) {
                job.status = JobStatus::Queued;
                job.error = None;
                job.status_text = "Queued".into();
            }
        }
        self.pump_queue();
        self.model.save_queue_to_disk();
        cx.notify();
    }

    pub fn assign_inspected_to_playlist(&mut self, cx: &mut Context<Self>) {
        let Some(media) = self.model.media.clone() else {
            return;
        };
        let tracks: Vec<PlaylistTrack> = if media.is_playlist && !media.entries.is_empty() {
            media.entries
        } else {
            vec![PlaylistTrack {
                id: media.video_id,
                url: media.url,
                title: media.title.clone(),
                channel: media.channel,
                duration: media.duration,
                thumbnail: media.thumbnail,
            }]
        };

        if let Some(first_pl) = self.model.playlists.first().cloned() {
            let (added, skipped, _) = self
                .model
                .core
                .add_tracks_to_playlist(&first_pl.id, &tracks);
            self.model.playlists = self.model.core.playlists();
            self.model.notice = Some((
                true,
                if added == 0 {
                    format!("Already in \"{}\" ({skipped} skipped).", first_pl.title)
                } else {
                    format!("Added {added} to \"{}\" ({skipped} duplicates skipped).", first_pl.title)
                },
            ));
        } else {
            let pl = self.model.core.create_playlist(
                media.title,
                self.model.mode.clone(),
                self.model.audio_format.clone(),
                self.model.quality.clone(),
                tracks,
            );
            self.model.playlists = self.model.core.playlists();
            self.model.notice = Some((true, format!("Created playlist \"{}\".", pl.title)));
        }
        cx.notify();
    }

    pub fn create_playlist_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.new_playlist_input.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.model.notice = Some((false, "Enter a playlist name first.".into()));
            cx.notify();
            return;
        }
        let pl = self.model.core.create_playlist(
            title,
            "audio".into(),
            "mp3".into(),
            "best".into(),
            Vec::new(),
        );
        self.model.playlists = self.model.core.playlists();
        self.model.selected_playlist_id = Some(pl.id);
        self.new_playlist_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.model.notice = Some((true, format!("Created playlist \"{}\".", pl.title)));
        cx.notify();
    }

    pub fn add_url_to_selected_playlist(
        &mut self,
        playlist_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.add_to_playlist_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        self.add_to_playlist_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.model.notice = Some((true, "Inspecting link and checking duplicates…".into()));

        let core = self.model.core.clone();
        let pid = playlist_id.to_string();
        let tx = self.model.tx.clone();
        std::thread::spawn(move || {
            let result = core.inspect_url(&raw).map(|info| {
                let tracks = if info.is_playlist && !info.entries.is_empty() {
                    info.entries
                } else {
                    vec![PlaylistTrack {
                        id: info.video_id,
                        url: info.url,
                        title: info.title.clone(),
                        channel: info.channel,
                        duration: info.duration,
                        thumbnail: info.thumbnail,
                    }]
                };
                let (added, skipped, total) = core.add_tracks_to_playlist(&pid, &tracks);
                (added, skipped, total, info.title)
            });
            let _ = tx.send(CoreMessage::PlaylistUrlAdded {
                playlist_id: pid,
                result,
            });
        });
        cx.notify();
    }

    pub fn combine_selected_playlists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_title = self.new_playlist_input.read(cx).value().trim().to_string();
        let title = if raw_title.is_empty() {
            "Combined Playlist".into()
        } else {
            raw_title
        };
        let (created, total, skipped) = self.model.core.combine_playlists(
            &self.model.combine_selected,
            title,
            "audio".into(),
        );
        self.model.combine_selected.clear();
        self.model.playlists = self.model.core.playlists();
        self.model.selected_playlist_id = Some(created.id);
        self.new_playlist_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.model.notice = Some((
            true,
            format!(
                "Combined into \"{}\" with {total} unique songs ({skipped} duplicates skipped).",
                created.title
            ),
        ));
        cx.notify();
    }

    pub fn download_playlist_missing(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        let Some(pl) = self
            .model
            .playlists
            .iter()
            .find(|p| p.id == playlist_id)
            .cloned()
        else {
            return;
        };

        let mut already_done: HashSet<String> = HashSet::new();
        for h in &self.model.history {
            if h.status == JobStatus::Success && !h.video_id.is_empty() {
                already_done.insert(h.video_id.clone());
            }
        }
        for j in &self.model.jobs {
            if matches!(j.status, JobStatus::Running | JobStatus::Success) {
                let vid = extract_video_id(&j.url);
                if !vid.is_empty() {
                    already_done.insert(vid);
                }
            }
        }

        let folder = self
            .model
            .core
            .settings()
            .download_folder
            .unwrap_or_else(|| ".".into());
        self.model.mode = pl.mode.clone();
        self.model.audio_format = pl.audio_format.clone();
        self.model.quality = pl.quality.clone();

        let mut queued = 0_usize;
        let mut skipped = 0_usize;
        for (idx, track) in pl.tracks.iter().enumerate() {
            if !track.id.is_empty() && already_done.contains(&track.id) {
                skipped += 1;
                continue;
            }
            self.enqueue_single_download(
                track.title.clone(),
                track.url.clone(),
                None,
                folder.clone(),
                Some(pl.title.clone()),
                Some((idx + 1) as u32),
            );
            queued += 1;
        }
        self.pump_queue();
        self.model.save_queue_to_disk();

        if queued == 0 {
            self.model.notice = Some((
                true,
                format!("All {skipped} songs in \"{}\" are already downloaded!", pl.title),
            ));
        } else {
            self.model.notice = Some((
                true,
                format!("Downloading {queued} new songs ({skipped} already downloaded skipped)."),
            ));
            self.model.route = AppRoute::Downloads;
        }
        cx.notify();
    }

    pub fn pick_download_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            let path_str = folder.to_string_lossy().into_owned();
            self.model
                .core
                .update_settings(|s| s.download_folder = Some(path_str.clone()));
            self.model.notice = Some((true, format!("Save location updated to {path_str}")));
            cx.notify();
        }
    }

    pub fn pick_cookies_file(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = rfd::FileDialog::new()
            .add_filter("Netscape Cookies", &["txt"])
            .pick_file()
        {
            let path_str = file.to_string_lossy().into_owned();
            match self.model.core.set_cookies_file(Some(path_str)) {
                Ok(Some(saved)) => {
                    self.model.notice = Some((
                        true,
                        format!("Loaded YouTube cookies from {saved} for all 4 engines."),
                    ));
                }
                Ok(None) => {}
                Err(err) => self.model.notice = Some((false, err)),
            }
            cx.notify();
        }
    }

    pub fn clear_cookies_file(&mut self, cx: &mut Context<Self>) {
        let _ = self.model.core.set_cookies_file(None);
        self.model.notice = Some((true, "YouTube cookies cleared.".into()));
        cx.notify();
    }

    pub fn sync_cookies_from_browser(&mut self, browser: &'static str, cx: &mut Context<Self>) {
        self.model.notice = Some((
            true,
            format!("Syncing YouTube login cookies from {browser}…"),
        ));
        let core = self.model.core.clone();
        let tx = self.model.tx.clone();
        std::thread::spawn(move || {
            let res = core.import_cookies_from_browser(browser);
            let _ = tx.send(CoreMessage::CookiesSynced(res));
        });
        cx.notify();
    }

    pub fn handle_job_action(&mut self, job_id: &str, action: JobAction, cx: &mut Context<Self>) {
        match action {
            JobAction::StartNow => {
                self.launch_job_by_id(job_id);
            }
            JobAction::Pause => {
                self.model.core.pause_job(job_id);
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Paused;
                    job.speed_bps = None;
                }
                self.pump_queue();
            }
            JobAction::Resume => {
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Queued;
                    job.error = None;
                    job.status_text = "Queued".into();
                }
                self.pump_queue();
            }
            JobAction::Skip => {
                self.model.core.cancel_job(job_id);
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Cancelled;
                    job.status_text = "Skipped".into();
                    job.speed_bps = None;
                }
                self.pump_queue();
            }
            JobAction::Cancel => {
                self.model.core.cancel_job(job_id);
                if let Some(job) = self.model.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Cancelled;
                    job.status_text = "Cancelled".into();
                    job.speed_bps = None;
                }
                self.pump_queue();
            }
            JobAction::OpenFolder => {
                if let Some(job) = self.model.jobs.iter().find(|j| j.id == job_id) {
                    let _ = open::that(&job.folder);
                }
            }
            JobAction::Remove => {
                self.model.jobs.retain(|j| j.id != job_id);
            }
        }
        self.model.save_queue_to_disk();
        cx.notify();
    }
}

impl Render for ForestRootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let sidebar_props = SidebarProps {
            active: self.model.route,
            active_downloads: self.model.active_download_count(),
            playlist_count: self.model.playlists.len(),
            primary_engine: self.model.primary_engine_name(),
            state: self.sidebar_state.clone(),
        };

        let view_handle = cx.entity().clone();
        let content = match self.model.route {
            AppRoute::Home => {
                let input = self.url_input.clone();
                render_home(self, &input, &theme, window, cx).into_any_element()
            }
            AppRoute::Downloads => {
                let search = self.download_search_input.clone();
                render_downloads(self, &search, &theme, window, cx).into_any_element()
            }
            AppRoute::History => {
                let search = self.history_search_input.clone();
                render_history(self, &search, &theme, window, cx).into_any_element()
            }
            AppRoute::Playlists => {
                let new_in = self.new_playlist_input.clone();
                let add_in = self.add_to_playlist_input.clone();
                render_playlists(self, &new_in, &add_in, &theme, window, cx).into_any_element()
            }
            AppRoute::Settings => render_settings(self, &theme, window, cx).into_any_element(),
        };

        SidebarProvider::new("forest-sidebar")
            .state(&self.sidebar_state)
            .theme(&theme)
            .size_full()
            .bg(theme.bg_canvas)
            .text_color(theme.text_primary)
            .child(render_sidebar(
                sidebar_props,
                &theme,
                cx,
                move |route, _, _, cx| {
                    view_handle.update(cx, |this, cx| {
                        this.model.route = route;
                        this.model.notice = None;
                        cx.notify();
                    });
                },
            ))
            .child(
                SidebarInset::new()
                    .theme(&theme)
                    .bg(theme.bg_canvas)
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        ScrollArea::new("main-scroll")
                            .vertical()
                            .track_scroll(&self.scroll_handle)
                            .scrollbar_mode(ScrollbarMode::Always)
                            .theme(&theme)
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .child(div().w_full().p(px(28.0)).child(content)),
                    )
                    .child(render_footer(&theme)),
            )
    }
}
