use std::path::PathBuf;

use forest_core::models::{JobStatus, format_bytes, format_duration, format_speed};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, ClickEvent, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::common::{Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Progress};
use crate::components::icon::AppIcon;
use crate::state::UiJob;
use crate::theme::{FONT_FAMILY, SemanticTheme};

#[derive(Clone, Copy)]
pub enum JobAction {
    Pause,
    Cancel,
    OpenFolder,
    Remove,
}

pub fn render_job_card(
    job: &UiJob,
    theme: &SemanticTheme,
    on_action: impl Fn(String, JobAction, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let job_id = job.id.clone();
    let is_running = job.status == JobStatus::Running;
    let is_done = job.status == JobStatus::Success;
    let is_error = job.status == JobStatus::Error;

    let size_text = match (job.downloaded_bytes, job.total_bytes) {
        (Some(dl), Some(tot)) if tot > 0 => format!("{} / {}", format_bytes(dl), format_bytes(tot)),
        (Some(dl), None) if dl > 0 => format_bytes(dl),
        _ => String::new(),
    };

    let status_line = if is_done {
        "Your download is ready.".to_string()
    } else if is_error {
        job.error
            .clone()
            .unwrap_or_else(|| "Download failed.".to_string())
    } else if job.status == JobStatus::Paused {
        "Paused".to_string()
    } else if job.status == JobStatus::Cancelled {
        "Cancelled".to_string()
    } else if !job.status_text.is_empty() {
        job.status_text.clone()
    } else {
        "Starting…".to_string()
    };

    let speed_eta = if is_running {
        let mut parts = Vec::new();
        if let Some(spd) = job.speed_bps {
            let s = format_speed(spd);
            if !s.is_empty() {
                parts.push(s);
            }
        }
        if let Some(eta) = job.eta_secs.filter(|e| *e > 0) {
            parts.push(format!("{} left", format_duration(eta)));
        }
        parts.push(format!("{}%", job.percent.round() as u32));
        parts.join(" · ")
    } else if is_done {
        "100%".to_string()
    } else {
        format!("{}%", job.percent.round() as u32)
    };

    let on_pause = on_action.clone();
    let on_cancel = on_action.clone();
    let on_open = on_action.clone();
    let on_remove = on_action;
    let id_pause = job_id.clone();
    let id_cancel = job_id.clone();
    let id_open = job_id.clone();
    let id_remove = job_id;

    div()
        .w_full()
        .rounded(px(12.0))
        .bg(theme.bg_surface)
        .border_1()
        .border_color(if is_error {
            theme.expense_color.opacity(0.4)
        } else {
            theme.border_subtle
        })
        .p(px(14.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .font_family(FONT_FAMILY)
        // Top row: title + meta + action buttons
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(12.0))
                .when_some(job.thumbnail_path.clone(), |d, path| {
                    d.child(
                        gpui_kit::img(PathBuf::from(path))
                            .w(px(84.0))
                            .h(px(48.0))
                            .rounded(px(8.0))
                            .flex_shrink_0(),
                    )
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
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(job.title.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(11.5))
                                .text_color(theme.text_muted)
                                .child(job.detail.clone())
                                .when(!size_text.is_empty(), |el| {
                                    el.child(format!("· {size_text}"))
                                })
                                .when_some(job.engine.clone(), |el, eng| {
                                    el.child(
                                        Badge::new(if is_done {
                                            format!("via {eng}")
                                        } else {
                                            eng
                                        })
                                        .variant(BadgeVariant::Secondary)
                                        .theme(theme),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .when(is_running, |el| {
                            el.child(
                                Button::new(("pause", job.seq))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::IconSm)
                                    .icon_start(AppIcon::Pause)
                                    .theme(theme)
                                    .on_click(move |ev, win, cx| {
                                        on_pause(id_pause.clone(), JobAction::Pause, ev, win, cx)
                                    }),
                            )
                            .child(
                                Button::new(("cancel", job.seq))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::IconSm)
                                    .icon_start(AppIcon::Close)
                                    .theme(theme)
                                    .on_click(move |ev, win, cx| {
                                        on_cancel(id_cancel.clone(), JobAction::Cancel, ev, win, cx)
                                    }),
                            )
                        })
                        .when(is_done, |el| {
                            el.child(
                                Button::new(("open", job.seq))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::IconSm)
                                    .icon_start(AppIcon::Folder)
                                    .theme(theme)
                                    .on_click(move |ev, win, cx| {
                                        on_open(id_open.clone(), JobAction::OpenFolder, ev, win, cx)
                                    }),
                            )
                        })
                        .when(!is_running, |el| {
                            el.child(
                                Button::new(("remove", job.seq))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::IconSm)
                                    .icon_start(AppIcon::Trash)
                                    .theme(theme)
                                    .on_click(move |ev, win, cx| {
                                        on_remove(id_remove.clone(), JobAction::Remove, ev, win, cx)
                                    }),
                            )
                        }),
                ),
        )
        // Progress bar — hidden once done!
        .when(!is_done, |el| {
            el.child(
                Progress::new(job.percent as f32)
                    .indicator_color(theme.primary)
                    .theme(theme),
            )
        })
        // Bottom status line
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .text_size(px(11.5))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(if is_error {
                            theme.expense_color
                        } else if is_done {
                            theme.income_color
                        } else {
                            theme.text_secondary
                        })
                        .child(status_line),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(speed_eta),
                ),
        )
}
