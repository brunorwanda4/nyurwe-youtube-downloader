use std::path::PathBuf;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::ForestRootView;
use crate::common::{Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Empty, EmptyDescription, EmptyTitle};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn render_history(
    view: &ForestRootView,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let history = &view.model.history;

    div()
        .w_full()
        .max_w(px(920.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .font_family(FONT_FAMILY)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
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
                                .child("History"),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(theme.text_muted)
                                .child("Recent completed and stopped downloads."),
                        ),
                )
                .when(!history.is_empty(), |el| {
                    el.child(
                        Button::new("clear-history-btn")
                            .label("Clear history")
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon_start(AppIcon::Trash)
                            .theme(theme)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.core.clear_history();
                                this.model.history.clear();
                                cx.notify();
                            })),
                    )
                }),
        )
        .child(if history.is_empty() {
            Empty::new()
                .theme(theme)
                .child(EmptyTitle::new("No history yet").theme(theme))
                .child(
                    EmptyDescription::new("Completed downloads will be logged here.").theme(theme),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(history.iter().enumerate().map(|(idx, item)| {
                    let folder = item.folder.clone();
                    div()
                        .rounded(px(12.0))
                        .bg(theme.bg_surface)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .px(px(14.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(if let Some(path) = item.thumbnail_path.clone() {
                            gpui_kit::img(PathBuf::from(path))
                                .w(px(84.0))
                                .h(px(48.0))
                                .rounded(px(8.0))
                                .flex_shrink_0()
                                .into_any_element()
                        } else {
                            div()
                                .w(px(84.0))
                                .h(px(48.0))
                                .rounded(px(8.0))
                                .bg(theme.bg_canvas.opacity(0.65))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(app_icon(
                                    AppIcon::Play,
                                    IconSize::Sm,
                                    IconTone::Muted,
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
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(item.title.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child(item.detail.clone())
                                        .when_some(item.engine.clone(), |el, eng| {
                                            el.child(
                                                Badge::new(format!("via {eng}"))
                                                    .variant(BadgeVariant::Secondary)
                                                    .theme(theme),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            Button::new(("hist-open", idx))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::IconSm)
                                .icon_start(AppIcon::Folder)
                                .theme(theme)
                                .on_click(move |_, _, _| {
                                    let _ = open::that(&folder);
                                }),
                        )
                }))
                .into_any_element()
        })
}
