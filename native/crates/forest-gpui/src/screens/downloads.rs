use std::collections::BTreeMap;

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

    // Partition into standalone single downloads and grouped playlist accordions.
    let mut singles: Vec<&UiJob> = Vec::new();
    let mut playlist_groups: BTreeMap<String, Vec<&UiJob>> = BTreeMap::new();
    for job in sorted {
        if let Some(ref pl_name) = job.request.playlist_title {
            if !pl_name.trim().is_empty() {
                playlist_groups
                    .entry(pl_name.clone())
                    .or_default()
                    .push(job);
                continue;
            }
        }
        singles.push(job);
    }

    let has_any_visible = !singles.is_empty() || !playlist_groups.is_empty();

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
                                .child("Active downloads on top; playlists grouped cleanly below.")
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
        // Filter pills + Resume all / Pause all controls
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
        // Content: standalone downloads + grouped Playlist Accordions
        .child(if !has_any_visible {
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
            let mut accordion_items: Vec<AccordionItem> = Vec::new();
            for (pl_title, jobs_in_pl) in playlist_groups {
                let total_in_pl = jobs_in_pl.len();
                let active_in_pl = jobs_in_pl
                    .iter()
                    .filter(|j| j.status == JobStatus::Running)
                    .count();
                let done_in_pl = jobs_in_pl
                    .iter()
                    .filter(|j| j.status == JobStatus::Success)
                    .count();
                let queued_in_pl = jobs_in_pl
                    .iter()
                    .filter(|j| j.status == JobStatus::Queued)
                    .count();
                let pct = if total_in_pl > 0 {
                    (done_in_pl as f32 / total_in_pl as f32) * 100.0
                } else {
                    0.0
                };

                let header_label = format!(
                    "{pl_title}  ·  {active_in_pl} downloading · {done_in_pl}/{total_in_pl} done · {queued_in_pl} queued"
                );

                let capped = jobs_in_pl.into_iter().take(50);
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when(done_in_pl < total_in_pl, |d| {
                        d.child(
                            Progress::new(pct)
                                .indicator_color(theme.primary)
                                .theme(theme),
                        )
                    })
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
                                    "Showing top 50 of {total_in_pl} tracks in this playlist — use Search above to find any track."
                                )),
                        )
                    });

                accordion_items.push(AccordionItem::new(
                    AccordionTrigger::new(header_label),
                    AccordionContent::new().child(body),
                ));
            }

            let has_accordions = !accordion_items.is_empty();
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                // Standalone single downloads
                .children(singles.into_iter().take(40).map(|job| {
                    let handle = view_handle.clone();
                    render_job_card(job, theme, move |id, action, _, _, cx| {
                        handle.update(cx, |this, cx| {
                            this.handle_job_action(&id, action, cx);
                        });
                    })
                }))
                // Collapsible playlist download groups using familion Accordion
                .when(has_accordions, |d| {
                    d.child(
                        div()
                            .rounded(px(12.0))
                            .bg(theme.bg_surface.opacity(0.65))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .px(px(16.0))
                            .py(px(4.0))
                            .child(
                                Accordion::new("dl-playlists-accordion")
                                    .multiple()
                                    .default_open([0])
                                    .theme(theme)
                                    .items(accordion_items),
                            ),
                    )
                })
                .into_any_element()
        })
}
