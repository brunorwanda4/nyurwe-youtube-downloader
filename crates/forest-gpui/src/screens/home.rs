use std::path::PathBuf;

use forest_core::models::{format_bytes, format_duration, format_views};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::app::ForestRootView;
use crate::common::{
    Alert, AlertDescription, AlertVariant, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant,
    Card, CardContent, CardTitle, Input, InputState,
};
use crate::components::format_selector::{estimated_selected_bytes, render_format_selector};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn render_home(
    view: &ForestRootView,
    url_input: &Entity<InputState>,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let model = &view.model;
    let save_folder = model.core.settings().download_folder.unwrap_or_default();

    div()
        .w_full()
        .max_w(px(760.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .font_family(FONT_FAMILY)
        // Hero title
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(px(16.0))
                .child(
                    div()
                        .text_size(px(30.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child("What would you like to save?"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.text_muted)
                        .child("Paste any YouTube video, song, or playlist link — Smart Engine Auto-Select picks your fastest engine."),
                ),
        )
        // URL input bar
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(
                    CardContent::new().child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(url_input).search().theme(theme)),
                            )
                            .child(
                                Button::new("inspect-btn")
                                    .label(if model.inspecting { "Loading…" } else { "Inspect" })
                                    .variant(ButtonVariant::Default)
                                    .size(ButtonSize::Sm)
                                    .icon_start(AppIcon::Search)
                                    .loading(model.inspecting)
                                    .theme(theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.trigger_inspect(window, cx);
                                    })),
                            ),
                    ),
                ),
        )
        // Notice / error alert
        .when_some(model.notice.clone(), |el, (ok, msg)| {
            el.child(
                Alert::new()
                    .variant(if ok {
                        AlertVariant::Default
                    } else {
                        AlertVariant::Destructive
                    })
                    .theme(theme)
                    .child(AlertDescription::new(msg).theme(theme)),
            )
        })
        // Inspected media preview + rich format & extras selector + download CTA
        .when_some(model.media.clone(), |el, media| {
            let playlists = model.playlists.clone();
            let est_bytes = estimated_selected_bytes(view, &media);
            let dl_label = if media.is_playlist {
                format!("Download {} tracks", media.video_count)
            } else if let Some(b) = est_bytes {
                format!("Download  ·  {}", format_bytes(b))
            } else {
                "Download now".to_string()
            };
            let folder_click = save_folder.clone();

            el.child(
                Card::new()
                    .sm()
                    .theme(theme)
                    .child(
                        CardContent::new().child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                // Video thumbnail + title + channel/duration/views header
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(14.0))
                                        .when_some(media.thumbnail_path.clone(), |d, path| {
                                            d.child(
                                                gpui_kit::img(PathBuf::from(path))
                                                    .w(px(144.0))
                                                    .h(px(81.0))
                                                    .rounded(px(10.0))
                                                    .flex_shrink_0(),
                                            )
                                        })
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .gap(px(6.0))
                                                .child(CardTitle::new(media.title.clone()).theme(theme))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_wrap()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .text_size(px(12.0))
                                                        .text_color(theme.text_muted)
                                                        .child(media.channel.clone())
                                                        .when(media.duration > 0, |d| {
                                                            d.child(format!(
                                                                "· {}",
                                                                format_duration(media.duration)
                                                            ))
                                                        })
                                                        .when_some(media.view_count, |d, views| {
                                                            d.child(format!(
                                                                "· {}",
                                                                format_views(views)
                                                            ))
                                                        })
                                                        .when(media.is_playlist, |d| {
                                                            d.child(
                                                                Badge::new(format!(
                                                                    "{} tracks",
                                                                    media.video_count
                                                                ))
                                                                .variant(BadgeVariant::Secondary)
                                                                .theme(theme),
                                                            )
                                                        }),
                                                ),
                                        ),
                                )
                                // Reusable rich format, quality, container & extras selector
                                .child(render_format_selector(view, &media, theme, cx))
                                // Save location bar
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.0))
                                        .pt(px(8.0))
                                        .border_t_1()
                                        .border_color(theme.border_subtle)
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .min_w_0()
                                                .flex_1()
                                                .child(app_icon(
                                                    AppIcon::Folder,
                                                    IconSize::Sm,
                                                    IconTone::Brand,
                                                    theme,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .text_color(theme.text_muted)
                                                        .child("Save to"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(theme.text_primary)
                                                        .truncate()
                                                        .child(save_folder),
                                                ),
                                        )
                                        .child(
                                            Button::new("open-save-home")
                                                .label("Open")
                                                .variant(ButtonVariant::Ghost)
                                                .size(ButtonSize::Xs)
                                                .theme(theme)
                                                .on_click(move |_, _, _| {
                                                    let _ = open::that(&folder_click);
                                                }),
                                        ),
                                )
                                // Download + Assign to playlist actions
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            div().flex_1().child(
                                                Button::new("start-dl-btn")
                                                    .label(dl_label)
                                                    .variant(ButtonVariant::Default)
                                                    .size(ButtonSize::Lg)
                                                    .icon_start(AppIcon::Download)
                                                    .expanded(true)
                                                    .theme(theme)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.start_current_download(cx);
                                                    })),
                                            ),
                                        )
                                        .child(
                                            Button::new("assign-new-pl")
                                                .label(if playlists.is_empty() {
                                                    "Save as playlist"
                                                } else {
                                                    "Add to playlist"
                                                })
                                                .variant(ButtonVariant::Secondary)
                                                .size(ButtonSize::Lg)
                                                .icon_start(AppIcon::Plus)
                                                .theme(theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.assign_inspected_to_playlist(cx);
                                                })),
                                        ),
                                ),
                        ),
                    ),
            )
        })
}
