use forest_core::models::{MediaInfo, format_bytes};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::app::ForestRootView;
use crate::common::{Button, ButtonSize, ButtonVariant, Checkbox};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn estimated_selected_bytes(view: &ForestRootView, media: &MediaInfo) -> Option<u64> {
    if view.model.mode == "audio" {
        if let Some(&b) = media.format_sizes.get("audio") {
            let mult = match view.model.audio_format.as_str() {
                "wav" => 6.0,
                "flac" => 3.5,
                _ => 1.0,
            };
            return Some((b as f64 * mult).round() as u64);
        }
        if media.duration > 0 {
            let kbps = match view.model.quality.as_str() {
                "320" => 320.0,
                "256" => 256.0,
                "192" => 192.0,
                "128" => 128.0,
                _ => 256.0,
            };
            let mult = match view.model.audio_format.as_str() {
                "wav" => 5.5,
                "flac" => 3.2,
                _ => 1.0,
            };
            return Some((kbps * 125.0 * media.duration as f64 * mult).round() as u64);
        }
        return None;
    }

    media
        .format_sizes
        .get(&view.model.quality)
        .or_else(|| media.format_sizes.get("best"))
        .copied()
}

pub fn render_format_selector(
    view: &ForestRootView,
    media: &MediaInfo,
    theme: &SemanticTheme,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let model = &view.model;
    let is_audio = model.mode == "audio";

    let mut video_qualities: Vec<(&'static str, &'static str)> = vec![("best", "Best (Auto)")];
    for &(key, label, h) in &[
        ("2160", "4K UHD (2160p)", 2160_u32),
        ("1440", "2K QHD (1440p)", 1440),
        ("1080", "1080p Full HD", 1080),
        ("720", "720p HD", 720),
        ("480", "480p", 480),
        ("360", "360p", 360),
        ("240", "240p", 240),
    ] {
        if media.available_heights.contains(&h) || h <= 1080 {
            video_qualities.push((key, label));
        }
    }

    let audio_formats: [(&str, &str); 5] = [
        ("mp3", "MP3"),
        ("m4a", "M4A"),
        ("opus", "Opus"),
        ("flac", "FLAC Lossless"),
        ("wav", "WAV"),
    ];

    let audio_qualities: [(&str, &str); 5] = [
        ("best", "Best Quality"),
        ("320", "320 kbps"),
        ("256", "256 kbps"),
        ("192", "192 kbps"),
        ("128", "128 kbps"),
    ];

    let video_containers: [(&str, &str); 3] = [("mp4", "MP4"), ("mkv", "MKV"), ("webm", "WebM")];

    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .font_family(FONT_FAMILY)
        // Mode switcher (Video / Audio)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .p(px(4.0))
                .rounded(px(10.0))
                .bg(theme.bg_canvas.opacity(0.65))
                .border_1()
                .border_color(theme.border_subtle)
                .child(
                    Button::new("tab-video")
                        .label("Video")
                        .variant(if !is_audio {
                            ButtonVariant::Default
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ButtonSize::Sm)
                        .expanded(true)
                        .theme(theme)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.mode = "video".into();
                            if !matches!(
                                this.model.quality.as_str(),
                                "best" | "2160" | "1440" | "1080" | "720" | "480" | "360" | "240"
                            ) {
                                this.model.quality = "best".into();
                            }
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("tab-audio")
                        .label("Audio")
                        .variant(if is_audio {
                            ButtonVariant::Default
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ButtonSize::Sm)
                        .expanded(true)
                        .theme(theme)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.model.mode = "audio".into();
                            if !matches!(
                                this.model.quality.as_str(),
                                "best" | "320" | "256" | "192" | "128"
                            ) {
                                this.model.quality = "best".into();
                            }
                            cx.notify();
                        })),
                ),
        )
        // Quality grid & container/codec chips
        .child(if !is_audio {
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                // Video quality cards
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(video_qualities.into_iter().enumerate().map(|(idx, (key, label))| {
                            let active = model.quality == key;
                            let size_label = media
                                .format_sizes
                                .get(key)
                                .copied()
                                .map(format_bytes)
                                .unwrap_or_default();
                            div()
                                .id(("vq-opt", idx))
                                .w(px(214.0))
                                .px(px(12.0))
                                .py(px(10.0))
                                .rounded(px(10.0))
                                .cursor_pointer()
                                .bg(if active {
                                    theme.primary.opacity(0.16)
                                } else {
                                    theme.bg_canvas.opacity(0.45)
                                })
                                .border_1()
                                .border_color(if active {
                                    theme.primary
                                } else {
                                    theme.border_subtle
                                })
                                .hover(|s| s.border_color(theme.primary.opacity(0.7)))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.model.quality = key.to_string();
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_size(px(12.5))
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if active {
                                            theme.primary
                                        } else {
                                            theme.text_primary
                                        })
                                        .when(key == "best", |d| {
                                            d.child(app_icon(
                                                AppIcon::Zap,
                                                IconSize::Xs,
                                                IconTone::Brand,
                                                theme,
                                            ))
                                        })
                                        .child(label),
                                )
                                .when(!size_label.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(theme.text_muted)
                                            .child(size_label),
                                    )
                                })
                        })),
                )
                // Video container row (MP4 / MKV / WebM)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.text_muted)
                                .child("Format:"),
                        )
                        .children(video_containers.into_iter().enumerate().map(|(i, (key, label))| {
                            let active = model.video_format == key;
                            Button::new(("vfmt", i))
                                .label(label)
                                .variant(if active {
                                    ButtonVariant::Default
                                } else {
                                    ButtonVariant::Secondary
                                })
                                .size(ButtonSize::Xs)
                                .theme(theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.model.video_format = key.to_string();
                                    cx.notify();
                                }))
                        })),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                // Audio format chips (MP3 / M4A / Opus / FLAC / WAV)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .children(audio_formats.into_iter().enumerate().map(|(i, (key, label))| {
                            let active = model.audio_format == key;
                            Button::new(("afmt", i))
                                .label(label)
                                .variant(if active {
                                    ButtonVariant::Default
                                } else {
                                    ButtonVariant::Secondary
                                })
                                .size(ButtonSize::Sm)
                                .theme(theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.model.audio_format = key.to_string();
                                    cx.notify();
                                }))
                        })),
                )
                // Audio bitrate cards
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(audio_qualities.into_iter().enumerate().map(|(i, (key, label))| {
                            let active = model.quality == key;
                            Button::new(("aq", i))
                                .label(label)
                                .variant(if active {
                                    ButtonVariant::Default
                                } else {
                                    ButtonVariant::Outline
                                })
                                .size(ButtonSize::Sm)
                                .theme(theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.model.quality = key.to_string();
                                    cx.notify();
                                }))
                        })),
                )
                .into_any_element()
        })
        // Extra power options (Subtitles, Thumbnail, Metadata, SponsorBlock)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(14.0))
                .pt(px(8.0))
                .border_t_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(12.0))
                        .text_color(theme.text_secondary)
                        .child(
                            Checkbox::new("opt-subs")
                                .checked(model.embed_subtitles)
                                .theme(theme)
                                .on_change(cx.listener(|this, _, _, cx| {
                                    this.model.embed_subtitles = !this.model.embed_subtitles;
                                    cx.notify();
                                })),
                        )
                        .child("Subtitles (EN)"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(12.0))
                        .text_color(theme.text_secondary)
                        .child(
                            Checkbox::new("opt-thumb")
                                .checked(model.embed_thumbnail)
                                .theme(theme)
                                .on_change(cx.listener(|this, _, _, cx| {
                                    this.model.embed_thumbnail = !this.model.embed_thumbnail;
                                    cx.notify();
                                })),
                        )
                        .child("Thumbnail"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(12.0))
                        .text_color(theme.text_secondary)
                        .child(
                            Checkbox::new("opt-meta")
                                .checked(model.embed_metadata)
                                .theme(theme)
                                .on_change(cx.listener(|this, _, _, cx| {
                                    this.model.embed_metadata = !this.model.embed_metadata;
                                    cx.notify();
                                })),
                        )
                        .child("Metadata & Chapters"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(12.0))
                        .text_color(theme.text_secondary)
                        .child(
                            Checkbox::new("opt-sb")
                                .checked(model.sponsorblock)
                                .theme(theme)
                                .on_change(cx.listener(|this, _, _, cx| {
                                    this.model.sponsorblock = !this.model.sponsorblock;
                                    cx.notify();
                                })),
                        )
                        .child("SponsorBlock (Skip Ads)"),
                ),
        )
}
