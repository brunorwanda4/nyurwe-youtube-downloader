use forest_core::models::format_duration;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::app::ForestRootView;
use crate::common::{
    Alert, AlertDescription, AlertVariant, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant,
    Card, CardContent, CardHeader, CardTitle, Checkbox, Empty, EmptyDescription, EmptyTitle,
    Input, InputState,
};
use crate::components::icon::AppIcon;
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn render_playlists(
    view: &ForestRootView,
    new_name_input: &Entity<InputState>,
    add_url_input: &Entity<InputState>,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let model = &view.model;
    let selected = model
        .selected_playlist_id
        .as_deref()
        .and_then(|id| model.playlists.iter().find(|p| p.id == id))
        .cloned();

    div()
        .w_full()
        .max_w(px(920.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .font_family(FONT_FAMILY)
        // Header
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
                        .child("Playlists"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child("Create custom playlists, add songs or YouTube playlists without duplicates, and combine lists."),
                ),
        )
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
        // Create + Combine bar
        .child(
            Card::new()
                .sm()
                .theme(theme)
                .child(
                    CardContent::new().child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .child(Input::new(new_name_input).theme(theme)),
                            )
                            .child(
                                Button::new("create-pl-btn")
                                    .label("Create playlist")
                                    .variant(ButtonVariant::Default)
                                    .size(ButtonSize::Sm)
                                    .icon_start(AppIcon::Plus)
                                    .theme(theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.create_playlist_from_input(window, cx);
                                    })),
                            )
                            .when(model.combine_selected.len() >= 2, |el| {
                                el.child(
                                    Button::new("combine-pl-btn")
                                        .label(format!("Combine ({})", model.combine_selected.len()))
                                        .variant(ButtonVariant::Secondary)
                                        .size(ButtonSize::Sm)
                                        .icon_start(AppIcon::Layers)
                                        .theme(theme)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.combine_selected_playlists(window, cx);
                                        })),
                                )
                            }),
                    ),
                ),
        )
        // Selected playlist detail (add song/playlist URL + download missing + tracklist)
        .when_some(selected, |el, pl| {
            let pl_id = pl.id.clone();
            let pl_id_dl = pl.id.clone();
            el.child(
                Card::new()
                    .sm()
                    .theme(theme)
                    .child(
                        CardHeader::new().child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .child(CardTitle::new(format!(
                                    "{} ({} songs)",
                                    pl.title,
                                    pl.tracks.len()
                                ))
                                .theme(theme))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            Button::new("dl-pl-btn")
                                                .label("Download missing")
                                                .variant(ButtonVariant::Default)
                                                .size(ButtonSize::Sm)
                                                .icon_start(AppIcon::Download)
                                                .theme(theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.download_playlist_missing(&pl_id_dl, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("close-pl-btn")
                                                .label("Close")
                                                .variant(ButtonVariant::Ghost)
                                                .size(ButtonSize::Sm)
                                                .theme(theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.model.selected_playlist_id = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                    )
                    .child(
                        CardContent::new().child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    Input::new(add_url_input).search().theme(theme),
                                                ),
                                        )
                                        .child(
                                            Button::new("add-url-pl-btn")
                                                .label("Add song / playlist")
                                                .variant(ButtonVariant::Secondary)
                                                .size(ButtonSize::Sm)
                                                .icon_start(AppIcon::Plus)
                                                .theme(theme)
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.add_url_to_selected_playlist(
                                                        &pl_id, window, cx,
                                                    );
                                                })),
                                        ),
                                )
                                .children(pl.tracks.iter().enumerate().map(|(i, track)| {
                                    let pid = pl.id.clone();
                                    let tid = track.id.clone();
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .py(px(6.0))
                                        .border_t_1()
                                        .border_color(theme.border_subtle)
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(12.5))
                                                .text_color(theme.text_primary)
                                                .truncate()
                                                .child(format!(
                                                    "{}. {} {}",
                                                    i + 1,
                                                    track.title,
                                                    if track.duration > 0 {
                                                        format!("({})", format_duration(track.duration))
                                                    } else {
                                                        String::new()
                                                    }
                                                )),
                                        )
                                        .child(
                                            Button::new(("rm-tr", i))
                                                .variant(ButtonVariant::Ghost)
                                                .size(ButtonSize::IconXs)
                                                .icon_start(AppIcon::Close)
                                                .theme(theme)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.model
                                                        .core
                                                        .remove_track_from_playlist(&pid, &tid);
                                                    this.model.playlists =
                                                        this.model.core.playlists();
                                                    cx.notify();
                                                })),
                                        )
                                })),
                        ),
                    ),
            )
        })
        // Playlist collection list
        .child(if model.playlists.is_empty() {
            Empty::new()
                .theme(theme)
                .child(EmptyTitle::new("No custom playlists yet").theme(theme))
                .child(
                    EmptyDescription::new(
                        "Enter a name above and click Create playlist to start organizing.",
                    )
                    .theme(theme),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(model.playlists.iter().enumerate().map(|(idx, pl)| {
                    let pid_open = pl.id.clone();
                    let pid_del = pl.id.clone();
                    let pid_chk = pl.id.clone();
                    let checked = model.combine_selected.contains(&pl.id);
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
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Checkbox::new(("chk-pl", idx))
                                        .checked(checked)
                                        .theme(theme)
                                        .on_change(cx.listener(move |this, _, _, cx| {
                                            if let Some(pos) = this
                                                .model
                                                .combine_selected
                                                .iter()
                                                .position(|x| x == &pid_chk)
                                            {
                                                this.model.combine_selected.remove(pos);
                                            } else {
                                                this.model
                                                    .combine_selected
                                                    .push(pid_chk.clone());
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .truncate()
                                                .child(pl.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .text_size(px(11.5))
                                                .text_color(theme.text_muted)
                                                .child(pl.detail_label())
                                                .child(
                                                    Badge::new(format!(
                                                        "{} songs",
                                                        pl.tracks.len()
                                                    ))
                                                    .variant(BadgeVariant::Secondary)
                                                    .theme(theme),
                                                ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Button::new(("open-pl", idx))
                                        .label("Open")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ButtonSize::Sm)
                                        .theme(theme)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.model.selected_playlist_id =
                                                Some(pid_open.clone());
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(("del-pl", idx))
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::IconSm)
                                        .icon_start(AppIcon::Trash)
                                        .theme(theme)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.model.core.delete_playlist(&pid_del);
                                            this.model.playlists = this.model.core.playlists();
                                            if this.model.selected_playlist_id.as_deref()
                                                == Some(pid_del.as_str())
                                            {
                                                this.model.selected_playlist_id = None;
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                }))
                .into_any_element()
        })
}
