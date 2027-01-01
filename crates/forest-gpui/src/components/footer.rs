use gpui_kit::{
    FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};

use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub const AUTHOR_NAME: &str = "Bruno Rwanda";
pub const AUTHOR_GITHUB_URL: &str = "https://github.com/brunorwanda4";

/// Reusable subtle app footer with attribution and clickable GitHub link.
pub fn render_footer(theme: &SemanticTheme) -> impl IntoElement {
    let hover_color = theme.primary;
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(28.0))
        .py(px(10.0))
        .border_t_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_canvas)
        .font_family(FONT_FAMILY)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .text_size(px(11.5))
                .text_color(theme.text_muted)
                .child("This app is built by")
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(AUTHOR_NAME),
                ),
        )
        .child(
            div()
                .id("footer-github-link")
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .text_size(px(11.5))
                .text_color(theme.text_secondary)
                .hover(move |s| s.text_color(hover_color).bg(hover_color.opacity(0.08)))
                .on_click(|_, _, _| {
                    let _ = open::that(AUTHOR_GITHUB_URL);
                })
                .child(app_icon(
                    AppIcon::Github,
                    IconSize::Xs,
                    IconTone::Secondary,
                    theme,
                ))
                .child(AUTHOR_GITHUB_URL)
                .child(app_icon(
                    AppIcon::ExternalLink,
                    IconSize::Xs,
                    IconTone::Muted,
                    theme,
                )),
        )
}
