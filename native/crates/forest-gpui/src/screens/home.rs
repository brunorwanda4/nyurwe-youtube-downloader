use forest_core::models::format_duration;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::app::ForestRootView;
use crate::common::{
    Alert, AlertDescription, AlertVariant, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant,
    Card, CardContent, CardHeader, CardTitle, Input, InputState,
};
use crate::components::icon::AppIcon;
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn render_home(
    view: &ForestRootView,
    url_input: &Entity<InputState>,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let model = &view.model;
    let is_audio = model.mode == "audio";

    div()
        .w_full()
        .max_w(px(760.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .font_family(FONT_FAMILY)
        // Hero title
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(px(24.0))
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
        // Inspected media preview + format controls + download CTA
        .when_some(model.media.clone(), |el, media| {
            let playlists = model.playlists.clone();
            el.child(
                Card::new()
                    .sm()
                    .theme(theme)
                    .child(
                        CardHeader::new()
                            .child(CardTitle::new(media.title.clone()).theme(theme)),
                    )
                    .child(
                        CardContent::new().child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                // Channel & metadata row
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .text_size(px(12.0))
                                        .text_color(theme.text_muted)
                                        .child(media.channel.clone())
                                        .when(media.duration > 0, |d| {
                                            d.child(format!("· {}", format_duration(media.duration)))
                                        })
                                        .when(media.is_playlist, |d| {
                                            d.child(
                                                Badge::new(format!("{} tracks", media.video_count))
                                                    .variant(BadgeVariant::Secondary)
                                                    .theme(theme),
                                            )
                                        }),
                                )
                                // Mode selector (Video / Audio)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            Button::new("mode-video")
                                                .label("Video · MP4")
                                                .variant(if !is_audio {
                                                    ButtonVariant::Default
                                                } else {
                                                    ButtonVariant::Secondary
                                                })
                                                .size(ButtonSize::Sm)
                                                .theme(theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.model.mode = "video".into();
                                                    this.model.quality = "best".into();
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("mode-audio")
                                                .label("Audio · MP3")
                                                .variant(if is_audio {
                                                    ButtonVariant::Default
                                                } else {
                                                    ButtonVariant::Secondary
                                                })
                                                .size(ButtonSize::Sm)
                                                .theme(theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.model.mode = "audio".into();
                                                    this.model.quality = "best".into();
                                                    cx.notify();
                                                })),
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
                                            Button::new("start-dl-btn")
                                                .label(if media.is_playlist {
                                                    format!("Download {} tracks", media.video_count)
                                                } else {
                                                    "Download now".to_string()
                                                })
                                                .variant(ButtonVariant::Default)
                                                .size(ButtonSize::Default)
                                                .icon_start(AppIcon::Download)
                                                .theme(theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.start_current_download(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("assign-new-pl")
                                                .label(if playlists.is_empty() {
                                                    "Save as new playlist"
                                                } else {
                                                    "Add to latest playlist"
                                                })
                                                .variant(ButtonVariant::Secondary)
                                                .size(ButtonSize::Default)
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
