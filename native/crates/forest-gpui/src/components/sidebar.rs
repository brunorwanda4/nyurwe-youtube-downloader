use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, ClickEvent, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::common::{Badge, BadgeVariant};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::state::AppRoute;
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub struct SidebarProps {
    pub active: AppRoute,
    pub active_downloads: usize,
    pub playlist_count: usize,
    pub primary_engine: String,
}

pub fn render_sidebar(
    props: SidebarProps,
    theme: &SemanticTheme,
    on_select: impl Fn(AppRoute, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let nav_items: [(AppRoute, &str, AppIcon, Option<usize>); 5] = [
        (AppRoute::Home, "Home", AppIcon::Home, None),
        (
            AppRoute::Downloads,
            "Downloads",
            AppIcon::Download,
            (props.active_downloads > 0).then_some(props.active_downloads),
        ),
        (AppRoute::History, "History", AppIcon::History, None),
        (
            AppRoute::Playlists,
            "Playlists",
            AppIcon::Playlist,
            (props.playlist_count > 0).then_some(props.playlist_count),
        ),
        (AppRoute::Settings, "Settings", AppIcon::Settings, None),
    ];

    div()
        .w(px(228.0))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.bg_surface)
        .border_r_1()
        .border_color(theme.border_subtle)
        .font_family(FONT_FAMILY)
        .p(px(16.0))
        .gap(px(16.0))
        // Brand header
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .pb(px(8.0))
                .child(
                    div()
                        .w(px(34.0))
                        .h(px(34.0))
                        .rounded(px(10.0))
                        .bg(theme.income_color.opacity(0.20))
                        .border_1()
                        .border_color(theme.income_color.opacity(0.45))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(app_icon(
                            AppIcon::Download,
                            IconSize::Md,
                            IconTone::Success,
                            theme,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child("Forest"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child("Download · GPUI"),
                        ),
                ),
        )
        // Navigation label
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted.opacity(0.75))
                .px(px(8.0))
                .child("NAVIGATION"),
        )
        // Navigation links
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .flex_1()
                .children(nav_items.into_iter().map(|(route, label, icon, count)| {
                    let is_active = props.active == route;
                    let on_select = on_select.clone();
                    let row_bg = if is_active {
                        theme.primary.opacity(0.16)
                    } else {
                        theme.bg_surface
                    };
                    let text_col = if is_active {
                        theme.primary
                    } else {
                        theme.text_secondary
                    };
                    div()
                        .id(("nav-item", route as usize))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(10.0))
                        .bg(row_bg)
                        .border_1()
                        .border_color(if is_active {
                            theme.primary.opacity(0.35)
                        } else {
                            theme.bg_surface
                        })
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.bg_elevated))
                        .on_click(move |ev, win, cx| on_select(route, ev, win, cx))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(app_icon(
                                    icon,
                                    IconSize::Sm,
                                    if is_active {
                                        IconTone::Brand
                                    } else {
                                        IconTone::Muted
                                    },
                                    theme,
                                ))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(if is_active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(text_col)
                                        .child(label),
                                ),
                        )
                        .when_some(count, |el, n| {
                            el.child(
                                Badge::new(n.to_string())
                                    .variant(BadgeVariant::Secondary)
                                    .theme(theme),
                            )
                        })
                })),
        )
        // Footer badge showing active smart engine
        .child(
            div()
                .pt(px(10.0))
                .border_t_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(11.0))
                        .text_color(theme.income_color)
                        .child(app_icon(AppIcon::Zap, IconSize::Xs, IconTone::Success, theme))
                        .child(format!("Auto: {}", props.primary_engine)),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.text_muted)
                        .child("Private & local · 120fps GPUI"),
                ),
        )
}
