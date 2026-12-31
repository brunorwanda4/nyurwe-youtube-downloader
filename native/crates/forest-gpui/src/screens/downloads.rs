use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::app::ForestRootView;
use crate::common::{
    Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Empty, EmptyDescription, EmptyTitle,
    Input, InputState,
};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::components::job_card::render_job_card;
use crate::state::DownloadsFilter;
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
                                .child("Active downloads on top; queued items wait their turn.")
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
                        // Simultaneous concurrency selector (1..5)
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
        // Filter pills + Pause all / Resume all controls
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
                            .when(resumable_count > 0 && (paused_count > 0 || active_count == 0), |d| {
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
                            })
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
        // Job list or empty state (cap visible render to 60 at a time for instant 120fps scrolling!)
        .child(if sorted.is_empty() {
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
            let total_matched = sorted.len();
            let capped = sorted.into_iter().take(60);
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .children(capped.map(|job| {
                    let handle = view_handle.clone();
                    render_job_card(job, theme, move |id, action, _, _, cx| {
                        handle.update(cx, |this, cx| {
                            this.handle_job_action(&id, action, cx);
                        });
                    })
                }))
                .when(total_matched > 60, |d| {
                    d.child(
                        div()
                            .py(px(10.0))
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(format!(
                                "Showing top 60 of {total_matched} items — use Search or filters above to jump to any track."
                            )),
                    )
                })
                .into_any_element()
        })
}
