use forest_core::models::format_speed;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::ForestRootView;
use crate::common::{
    Alert, AlertDescription, AlertVariant, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant,
    Card, CardContent, CardDescription, CardHeader, CardTitle,
};
use crate::components::footer::{AUTHOR_GITHUB_URL, AUTHOR_NAME};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::theme::{FONT_FAMILY, SemanticTheme};

const YOUTUBE_LOGIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/";
const CONTACT_WHATSAPP_DISPLAY: &str = "+250781419525";
const CONTACT_WHATSAPP_URL: &str = "https://wa.me/250781419525";
const CONTACT_PHONE_DISPLAY: &str = "+250781419525";
const CONTACT_PHONE_URL: &str = "tel:+250781419525";
const CONTACT_INSTAGRAM_DISPLAY: &str = "@bruno_rwanda";
const CONTACT_INSTAGRAM_URL: &str = "https://instagram.com/bruno_rwanda";

pub fn render_settings(
    view: &ForestRootView,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let settings = view.model.core.settings();
    let folder = settings.download_folder.unwrap_or_default();
    let cookies = settings.cookies_file.unwrap_or_default();
    let has_cookies = !cookies.is_empty();
    let engines = &view.model.engine_stats;

    div()
        .w_full()
        .max_w(px(860.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .font_family(FONT_FAMILY)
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
                        .child("Settings"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child("Shared directly with Forest Download local tools, YouTube cookies, and smart engine rankings."),
                ),
        )
        .when_some(view.model.notice.clone(), |el, (ok, msg)| {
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
        // Save location card
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(CardHeader::new().child(CardTitle::new("Save location").theme(theme)))
                .child(
                    CardContent::new().child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(folder.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        Button::new("open-save-dir")
                                            .label("Open")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .icon_start(AppIcon::Folder)
                                            .theme(theme)
                                            .on_click(move |_, _, _| {
                                                let _ = open::that(&folder);
                                            }),
                                    )
                                    .child(
                                        Button::new("change-save-dir")
                                            .label("Change folder")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ButtonSize::Sm)
                                            .theme(theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pick_download_folder(cx);
                                            })),
                                    ),
                            ),
                    ),
                ),
        )
        // Smart Engine Auto-Select card
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(
                    CardHeader::new()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(CardTitle::new("Smart Download Engines (Auto)").theme(theme))
                                .child(
                                    Button::new("reset-engine-stats")
                                        .label("Reset ranking")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .icon_start(AppIcon::Refresh)
                                        .theme(theme)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.model.engine_stats =
                                                this.model.core.reset_engine_stats();
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            CardDescription::new(
                                "Automatically measures speed & reliability and runs your #1 fastest healthy engine first.",
                            )
                            .theme(theme),
                        ),
                )
                .child(
                    CardContent::new().child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(engines.iter().map(|eng| {
                                let spd = if eng.avg_speed_bps > 0.0 {
                                    format!(" · {}", format_speed(eng.avg_speed_bps))
                                } else {
                                    String::new()
                                };
                                let label = format!(
                                    "#{} {}{} ({} ok)",
                                    eng.rank, eng.name, spd, eng.successes
                                );
                                Badge::new(label)
                                    .variant(if eng.is_primary {
                                        BadgeVariant::Default
                                    } else {
                                        BadgeVariant::Secondary
                                    })
                                    .theme(theme)
                            })),
                    ),
                ),
        )
        // YouTube Account & Cookies card (Sign in + Sync from browser + Import file + Clear)
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(
                    CardHeader::new()
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(app_icon(
                                            AppIcon::Key,
                                            IconSize::Sm,
                                            IconTone::Brand,
                                            theme,
                                        ))
                                        .child(
                                            CardTitle::new("YouTube account & cookies")
                                                .theme(theme),
                                        )
                                        .when(has_cookies, |d| {
                                            d.child(
                                                Badge::new("Connected")
                                                    .variant(BadgeVariant::Secondary)
                                                    .theme(theme),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            Button::new("yt-signin-btn")
                                                .label(if has_cookies {
                                                    "Re-authenticate"
                                                } else {
                                                    "Sign in to YouTube"
                                                })
                                                .variant(ButtonVariant::Default)
                                                .size(ButtonSize::Sm)
                                                .icon_start(AppIcon::Login)
                                                .theme(theme)
                                                .on_click(|_, _, _| {
                                                    let _ = open::that(YOUTUBE_LOGIN_URL);
                                                }),
                                        )
                                        .child(
                                            Button::new("yt-pick-cookies")
                                                .label(if has_cookies {
                                                    "Change file"
                                                } else {
                                                    "Import cookies.txt"
                                                })
                                                .variant(ButtonVariant::Secondary)
                                                .size(ButtonSize::Sm)
                                                .icon_start(AppIcon::Folder)
                                                .theme(theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.pick_cookies_file(cx);
                                                })),
                                        )
                                        .when(has_cookies, |d| {
                                            d.child(
                                                Button::new("yt-clear-cookies")
                                                    .label("Clear")
                                                    .variant(ButtonVariant::Ghost)
                                                    .size(ButtonSize::Sm)
                                                    .icon_start(AppIcon::Trash)
                                                    .theme(theme)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.clear_cookies_file(cx);
                                                    })),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            CardDescription::new(
                                "Sign in to YouTube in your browser, then click Sync below (or import an exported cookies.txt) to bypass bot verification across all 4 engines.",
                            )
                            .theme(theme),
                        ),
                )
                .child(
                    CardContent::new().child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            // Active cookies file status pill
                            .child(
                                div()
                                    .rounded(px(8.0))
                                    .bg(theme.bg_canvas.opacity(0.65))
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .text_size(px(12.0))
                                    .text_color(if has_cookies {
                                        theme.income_color
                                    } else {
                                        theme.text_muted
                                    })
                                    .truncate()
                                    .child(if has_cookies {
                                        format!("Active cookies: {cookies}")
                                    } else {
                                        "Not signed in yet — click Sign in to YouTube or Sync from a browser below.".to_string()
                                    }),
                            )
                            // One-click browser sync row
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_muted)
                                            .child("One-click sync from browser:"),
                                    )
                                    .children(
                                        [
                                            ("edge", "Edge"),
                                            ("chrome", "Chrome"),
                                            ("firefox", "Firefox"),
                                            ("brave", "Brave"),
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, (id, label))| {
                                            Button::new(("sync-br", i))
                                                .label(format!("Sync {label}"))
                                                .variant(ButtonVariant::Outline)
                                                .size(ButtonSize::Xs)
                                                .theme(theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.sync_cookies_from_browser(id, cx);
                                                }))
                                        }),
                                    ),
                            ),
                    ),
                ),
        )
        // Developer & Contact card
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(
                    CardHeader::new()
                        .child(CardTitle::new(format!("Developer & Contact · {AUTHOR_NAME}")).theme(theme))
                        .child(
                            CardDescription::new(
                                "Built by Bruno Rwanda. Reach out for feedback, bug reports, or collaboration.",
                            )
                            .theme(theme),
                        ),
                )
                .child(
                    CardContent::new().child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .children(
                                [
                                    (
                                        "contact-whatsapp",
                                        AppIcon::Whatsapp,
                                        IconTone::Success,
                                        "WhatsApp",
                                        CONTACT_WHATSAPP_DISPLAY,
                                        "Chat",
                                        CONTACT_WHATSAPP_URL,
                                    ),
                                    (
                                        "contact-phone",
                                        AppIcon::Phone,
                                        IconTone::Brand,
                                        "Phone",
                                        CONTACT_PHONE_DISPLAY,
                                        "Call",
                                        CONTACT_PHONE_URL,
                                    ),
                                    (
                                        "contact-instagram",
                                        AppIcon::Instagram,
                                        IconTone::Warning,
                                        "Instagram",
                                        CONTACT_INSTAGRAM_DISPLAY,
                                        "Open",
                                        CONTACT_INSTAGRAM_URL,
                                    ),
                                    (
                                        "contact-github",
                                        AppIcon::Github,
                                        IconTone::Primary,
                                        "GitHub",
                                        AUTHOR_GITHUB_URL,
                                        "Open",
                                        AUTHOR_GITHUB_URL,
                                    ),
                                ]
                                .into_iter()
                                .map(|(id, icon, tone, label, value, action_label, url)| {
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.0))
                                        .rounded(px(8.0))
                                        .bg(theme.bg_canvas.opacity(0.65))
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(10.0))
                                                .min_w_0()
                                                .child(app_icon(icon, IconSize::Sm, tone, theme))
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(theme.text_muted)
                                                        .child(label),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(theme.text_primary)
                                                        .truncate()
                                                        .child(value),
                                                ),
                                        )
                                        .child(
                                            Button::new(id)
                                                .label(action_label)
                                                .variant(ButtonVariant::Outline)
                                                .size(ButtonSize::Xs)
                                                .icon_end(AppIcon::ExternalLink)
                                                .theme(theme)
                                                .on_click(move |_, _, _| {
                                                    let _ = open::that(url);
                                                }),
                                        )
                                }),
                            ),
                    ),
                ),
        )
}
