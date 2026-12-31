use forest_core::models::format_speed;
use gpui_kit::{Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::ForestRootView;
use crate::common::{
    Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Card, CardContent, CardDescription,
    CardHeader, CardTitle,
};
use crate::components::icon::AppIcon;
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn render_settings(
    view: &ForestRootView,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let settings = view.model.core.settings();
    let folder = settings.download_folder.unwrap_or_default();
    let cookies = settings.cookies_file.unwrap_or_default();
    let engines = &view.model.engine_stats;

    div()
        .w_full()
        .max_w(px(820.0))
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
                        .child("Shared directly with Forest Download local tools, cookies, and smart engine rankings."),
                ),
        )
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
                                Button::new("open-save-dir")
                                    .label("Open folder")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ButtonSize::Sm)
                                    .icon_start(AppIcon::Folder)
                                    .theme(theme)
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&folder);
                                    }),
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
        // YouTube cookies status card
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(CardHeader::new().child(CardTitle::new("YouTube cookies").theme(theme)))
                .child(
                    CardContent::new().child(
                        div()
                            .text_size(px(12.5))
                            .text_color(if cookies.is_empty() {
                                theme.text_muted
                            } else {
                                theme.income_color
                            })
                            .child(if cookies.is_empty() {
                                "No youtube-cookies.txt configured yet.".to_string()
                            } else {
                                format!("Connected: {cookies}")
                            }),
                    ),
                ),
        )
}
