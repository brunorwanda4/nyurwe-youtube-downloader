use std::collections::BTreeMap;
use std::path::PathBuf;

use forest_core::models::JobStatus;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::app::ForestRootView;
use crate::common::{
    Accordion, AccordionContent, AccordionItem, AccordionTrigger, Badge, BadgeVariant, Button,
    ButtonSize, ButtonVariant, Empty, EmptyDescription, EmptyTitle, Input, InputState, Progress,
};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::components::job_card::render_job_card;
use crate::state::{DownloadsFilter, UiJob};
use crate::theme::{FONT_FAMILY, SemanticTheme};

enum DownloadEntry<'a> {
    Single(&'a UiJob),
    Playlist {
        title: String,
        jobs: Vec<&'a UiJob>,
        rank: u8,
        first_seq: usize,
    },
}

impl<'a> DownloadEntry<'a> {
    fn sort_key(&self) -> (u8, usize) {
        match self {
            DownloadEntry::Single(j) => (j.status.sort_rank(), j.seq),
            DownloadEntry::Playlist {
                rank, first_seq, ..
            } => (*rank, *first_seq),
        }
    }
}

pub fn render_downloads(
    view: &ForestRootView,
    search_input: &Entity<InputState>,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let query = search_input.read(cx).value().to_string();
    let active_count = view.model.active_download_count();
    let paused_count = view.model.paused_download_count();
    let queued_count = view.model.queued_download_count();
    let resumable_count = view.model.resumable_download_count();
    let done_count = view.model.done_download_count();
    let total_count = view.model.jobs.len();
    let concurrency = view.model.concurrency;
    let current_filter = view.model.downloads_filter;
    let sorted = view.model.sorted_jobs(&query);

    let view_handle = cx.entity().clone();

    let filters: [(DownloadsFilter, String); 4] = [
        (DownloadsFilter::All, format!("All ({total_count})")),
        (DownloadsFilter::Active, format!("Downloading ({active_count})")),
        (DownloadsFilter::Queued, format!("Queued ({queued_count})")),
        (DownloadsFilter::Done, format!("Done ({done_count})")),
    ];

    // Group playlist jobs together and merge with standalone singles into ONE unified sorted list
    // so downloading/paused/queued items ALWAYS appear on top and completed items go to the bottom.
    let mut entries: Vec<DownloadEntry<'_>> = Vec::new();
    let mut playlist_map: BTreeMap<String, Vec<&UiJob>> = BTreeMap::new();
    for job in sorted {
        if let Some(ref pl_name) = job.request.playlist_title {
            if !pl_name.trim().is_empty() {
                playlist_map.entry(pl_name.clone()).or_default().push(job);
                continue;
            }
        }
        entries.push(DownloadEntry::Single(job));
    }

    for (title, jobs) in playlist_map {
        let rank = jobs
            .iter()
            .map(|j| j.status.sort_rank())
            .min()
            .unwrap_or(5);
        let first_seq = jobs.iter().map(|j| j.seq).min().unwrap_or(0);
        entries.push(DownloadEntry::Playlist {
            title,
            jobs,
            rank,
            first_seq,
        });
    }
    entries.sort_by_key(DownloadEntry::sort_key);

    div()
        .w_full()
        .max_w(px(960.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .font_family(FONT_FAMILY)
        // Header row: title + search + Simultaneous 1..5
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(26.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child("Downloads"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.5))
                                .text_color(theme.text_muted)
                                .child("Active downloads on top; completed items move to the bottom.")
                                .child(
                                    Badge::new(if active_count > 0 {
                                        format!("{active_count} active · {queued_count} queued")
                                    } else {
                                        "Idle".to_string()
                                    })
                                    .variant(BadgeVariant::Secondary)
                                    .theme(theme),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(240.0))
                                .child(Input::new(search_input).search().theme(theme)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(10.0))
                                .bg(theme.bg_surface)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(app_icon(
                                    AppIcon::Layers,
                                    IconSize::Xs,
                                    IconTone::Brand,
                                    theme,
                                ))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child("Simultaneous:"),
                                )
                                .children((1..=5_usize).map(|n| {
                                    Button::new(("conc", n))
                                        .label(n.to_string())
                                        .variant(if concurrency == n {
                                            ButtonVariant::Default
                                        } else {
                                            ButtonVariant::Ghost
                                        })
                                        .size(ButtonSize::Xs)
                                        .theme(theme)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_concurrency(n, cx);
                                        }))
                                })),
                        ),
                ),
        )
        // Filter pills + global Resume all / Pause all
        .when(total_count > 0, |el| {
            el.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .children(filters.into_iter().enumerate().map(|(i, (f, label))| {
                                Button::new(("dl-flt", i))
                                    .label(label)
                                    .variant(if current_filter == f {
                                        ButtonVariant::Default
                                    } else {
                                        ButtonVariant::Secondary
                                    })
                                    .size(ButtonSize::Xs)
                                    .theme(theme)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.model.downloads_filter = f;
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when(
                                resumable_count > 0 && (paused_count > 0 || active_count == 0),
                                |d| {
                                    d.child(
                                        Button::new("resume-all-btn")
                                            .label(format!("Resume all ({resumable_count})"))
                                            .variant(ButtonVariant::Default)
                                            .size(ButtonSize::Xs)
                                            .icon_start(AppIcon::Play)
                                            .theme(theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.resume_all_downloads(cx);
                                            })),
                                    )
                                },
                            )
                            .when(active_count > 0, |d| {
                                d.child(
                                    Button::new("pause-all-btn")
                                        .label("Pause all")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Xs)
                                        .icon_start(AppIcon::Pause)
                                        .theme(theme)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pause_all_downloads(cx);
                                        })),
                                )
                            }),
                    ),
            )
        })
        // Unified sorted list: active/paused/queued playlists & singles on top, completed at bottom
        .child(if entries.is_empty() {
            div()
                .pt(px(24.0))
                .child(
                    Empty::new()
                        .theme(theme)
                        .child(
                            EmptyTitle::new(if query.trim().is_empty() {
                                "Your queue is peaceful"
                            } else {
                                "No matching downloads"
                            })
                            .theme(theme),
                        )
                        .child(
                            EmptyDescription::new(if query.trim().is_empty() {
                                "Paste a YouTube link on Home to start downloading."
                            } else {
                                "Try a different search term or filter."
                            })
                            .theme(theme),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .children(entries.into_iter().enumerate().map(|(entry_idx, entry)| match entry {
                    DownloadEntry::Single(job) => {
                        let handle = view_handle.clone();
                        render_job_card(job, theme, move |id, action, _, _, cx| {
                            handle.update(cx, |this, cx| {
                                this.handle_job_action(&id, action, cx);
                            });
                        })
                        .into_any_element()
                    }
                    DownloadEntry::Playlist {
                        title,
                        jobs,
                        ..
                    } => {
                        let total_in_pl = jobs.len();
                        let active_in_pl = jobs
                            .iter()
                            .filter(|j| j.status == JobStatus::Running)
                            .count();
                        let paused_in_pl = jobs
                            .iter()
                            .filter(|j| j.status == JobStatus::Paused)
                            .count();
                        let done_in_pl = jobs
                            .iter()
                            .filter(|j| j.status == JobStatus::Success)
                            .count();
                        let queued_in_pl = jobs
                            .iter()
                            .filter(|j| j.status == JobStatus::Queued)
                            .count();
                        let is_all_done = done_in_pl == total_in_pl && total_in_pl > 0;
                        let pct = if total_in_pl > 0 {
                            (done_in_pl as f32 / total_in_pl as f32) * 100.0
                        } else {
                            0.0
                        };
                        let cover_path = jobs.iter().find_map(|j| j.thumbnail_path.clone());
                        let pl_folder = jobs.first().map(|j| j.folder.clone()).unwrap_or_default();
                        let title_pause = title.clone();
                        let title_resume = title.clone();

                        let capped = jobs.into_iter().take(50);
                        let tracks_body = div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .children(capped.map(|job| {
                                let handle = view_handle.clone();
                                render_job_card(job, theme, move |id, action, _, _, cx| {
                                    handle.update(cx, |this, cx| {
                                        this.handle_job_action(&id, action, cx);
                                    });
                                })
                            }))
                            .when(total_in_pl > 50, |d| {
                                d.child(
                                    div()
                                        .py(px(6.0))
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "Showing top 50 of {total_in_pl} tracks — use Search above to find any track."
                                        )),
                                )
                            });

                        // Rich playlist card: Cover + Title + Stats + Pause/Resume/Folder + Accordion
                        div()
                            .rounded(px(14.0))
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(if active_in_pl > 0 {
                                theme.primary.opacity(0.35)
                            } else {
                                theme.border_subtle
                            })
                            .p(px(14.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            // Top header with cover image & playlist controls
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(12.0))
                                            .flex_1()
                                            .min_w_0()
                                            .child(if let Some(path) = cover_path {
                                                gpui_kit::img(PathBuf::from(path))
                                                    .w(px(64.0))
                                                    .h(px(48.0))
                                                    .rounded(px(8.0))
                                                    .flex_shrink_0()
                                                    .into_any_element()
                                            } else {
                                                div()
                                                    .w(px(64.0))
                                                    .h(px(48.0))
                                                    .rounded(px(8.0))
                                                    .bg(theme.bg_canvas.opacity(0.7))
                                                    .border_1()
                                                    .border_color(theme.border_subtle)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .flex_shrink_0()
                                                    .child(app_icon(
                                                        AppIcon::Playlist,
                                                        IconSize::Md,
                                                        IconTone::Brand,
                                                        theme,
                                                    ))
                                                    .into_any_element()
                                            })
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(4.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(14.5))
                                                                    .font_weight(FontWeight::BOLD)
                                                                    .text_color(theme.text_primary)
                                                                    .truncate()
                                                                    .child(title.clone()),
                                                            )
                                                            .child(
                                                                Badge::new(format!(
                                                                    "{total_in_pl} tracks"
                                                                ))
                                                                .variant(BadgeVariant::Secondary)
                                                                .theme(theme),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(if is_all_done {
                                                                theme.income_color
                                                            } else {
                                                                theme.text_muted
                                                            })
                                                            .child(if is_all_done {
                                                                format!(
                                                                    "All {total_in_pl} tracks downloaded."
                                                                )
                                                            } else {
                                                                format!(
                                                                    "{active_in_pl} downloading · {done_in_pl}/{total_in_pl} done · {queued_in_pl} queued{}",
                                                                    if paused_in_pl > 0 {
                                                                        format!(" · {paused_in_pl} paused")
                                                                    } else {
                                                                        String::new()
                                                                    }
                                                                )
                                                            }),
                                                    ),
                                            ),
                                    )
                                    // Per-playlist Pause / Resume / Open Folder buttons
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .flex_shrink_0()
                                            .when(paused_in_pl > 0 || (queued_in_pl > 0 && active_in_pl == 0), |d| {
                                                d.child(
                                                    Button::new(("pl-res", entry_idx))
                                                        .label("Resume")
                                                        .variant(ButtonVariant::Default)
                                                        .size(ButtonSize::Xs)
                                                        .icon_start(AppIcon::Play)
                                                        .theme(theme)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.resume_playlist_jobs(
                                                                &title_resume,
                                                                cx,
                                                            );
                                                        })),
                                                )
                                            })
                                            .when(active_in_pl > 0, |d| {
                                                d.child(
                                                    Button::new(("pl-pau", entry_idx))
                                                        .label("Pause")
                                                        .variant(ButtonVariant::Secondary)
                                                        .size(ButtonSize::Xs)
                                                        .icon_start(AppIcon::Pause)
                                                        .theme(theme)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.pause_playlist_jobs(
                                                                &title_pause,
                                                                cx,
                                                            );
                                                        })),
                                                )
                                            })
                                            .when(!pl_folder.is_empty(), |d| {
                                                d.child(
                                                    Button::new(("pl-dir", entry_idx))
                                                        .variant(ButtonVariant::Ghost)
                                                        .size(ButtonSize::IconSm)
                                                        .icon_start(AppIcon::Folder)
                                                        .theme(theme)
                                                        .on_click(move |_, _, _| {
                                                            let _ = open::that(&pl_folder);
                                                        }),
                                                )
                                            }),
                                    ),
                            )
                            // Overall playlist progress bar (hidden when 100% done!)
                            .when(!is_all_done, |d| {
                                d.child(
                                    Progress::new(pct)
                                        .indicator_color(theme.primary)
                                        .theme(theme),
                                )
                            })
                            // Collapsible Accordion of tracks inside this playlist
                            .child(
                                Accordion::new(("pl-acc", entry_idx))
                                    .default_open(if active_in_pl > 0 || paused_in_pl > 0 {
                                        vec![0]
                                    } else {
                                        vec![]
                                    })
                                    .theme(theme)
                                    .item(AccordionItem::new(
                                        AccordionTrigger::new(format!(
                                            "Tracks ({total_in_pl})"
                                        )),
                                        AccordionContent::new().child(tracks_body),
                                    )),
                            )
                            .into_any_element()
                    }
                }))
                .into_any_element()
        })
}
