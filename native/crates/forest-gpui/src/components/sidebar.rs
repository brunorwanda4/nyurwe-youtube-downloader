use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, ClickEvent, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::assets::AppAssets;
use crate::common::sidebar::{
    Sidebar, SidebarCollapsible, SidebarContent, SidebarContextState, SidebarFooter, SidebarGroup,
    SidebarGroupContent, SidebarGroupLabel, SidebarHeader, SidebarMenu, SidebarMenuBadge,
    SidebarMenuButton, SidebarMenuItem, SidebarSeparator, SidebarTrigger,
};
use crate::components::icon::{AppIcon, IconSize, IconTone, app_icon};
use crate::state::AppRoute;
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub struct SidebarProps {
    pub active: AppRoute,
    pub active_downloads: usize,
    pub playlist_count: usize,
    pub primary_engine: String,
    pub state: Entity<SidebarContextState>,
}

pub fn render_sidebar(
    props: SidebarProps,
    theme: &SemanticTheme,
    cx: &App,
    on_select: impl Fn(AppRoute, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let collapsed = !props.state.read(cx).open;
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

    Sidebar::new("forest-nav-sidebar")
        .state(&props.state)
        .collapsible(SidebarCollapsible::Icon)
        .theme(theme)
        .child(
            SidebarHeader::new().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .font_family(FONT_FAMILY)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .min_w_0()
                            .child(
                                gpui_kit::img(AppAssets::LOGO_PATH)
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .rounded(px(8.0))
                                    .flex_shrink_0(),
                            )
                            .when(!collapsed, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(14.5))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme.text_primary)
                                                .truncate()
                                                .child("Forest"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(theme.text_muted)
                                                .truncate()
                                                .child("Download · GPUI"),
                                        ),
                                )
                            }),
                    )
                    .when(!collapsed, |d| {
                        d.child(
                            SidebarTrigger::new("sidebar-collapse-btn")
                                .state(&props.state)
                                .theme(theme),
                        )
                    }),
            ),
        )
        .child(SidebarSeparator::new().theme(theme))
        .child(
            SidebarContent::new("sidebar-content").child(
                SidebarGroup::new()
                    .when(!collapsed, |g| {
                        g.child(SidebarGroupLabel::new("Navigation").theme(theme))
                    })
                    .child(
                        SidebarGroupContent::new().child(SidebarMenu::new().children(
                            nav_items.into_iter().map(|(route, label, icon, count)| {
                                let is_active = props.active == route;
                                let on_select = on_select.clone();
                                let mut btn = SidebarMenuButton::new(("nav-item", route as usize))
                                    .icon(icon)
                                    .label(label)
                                    .tooltip(label)
                                    .active(is_active)
                                    .icon_collapsed(collapsed)
                                    .has_action(count.is_some() && !collapsed)
                                    .theme(theme)
                                    .on_click(move |ev, win, cx| on_select(route, ev, win, cx));
                                if is_active {
                                    btn = btn.bg(theme.primary.opacity(0.16));
                                }
                                SidebarMenuItem::new()
                                    .child(btn)
                                    .when_some(count.filter(|_| !collapsed), |item, n| {
                                        item.child(
                                            SidebarMenuBadge::new(n.to_string()).theme(theme),
                                        )
                                    })
                            }),
                        )),
                    ),
            ),
        )
        .child(SidebarSeparator::new().theme(theme))
        .child(
            SidebarFooter::new().child(if collapsed {
                div()
                    .flex()
                    .justify_center()
                    .child(
                        SidebarTrigger::new("sidebar-expand-btn")
                            .state(&props.state)
                            .theme(theme),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .font_family(FONT_FAMILY)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(11.0))
                            .text_color(theme.income_color)
                            .child(app_icon(
                                AppIcon::Zap,
                                IconSize::Xs,
                                IconTone::Success,
                                theme,
                            ))
                            .child(format!("Auto: {}", props.primary_engine)),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(theme.text_muted)
                            .child("Private & local · Ctrl+B"),
                    )
                    .into_any_element()
            }),
        )
}
