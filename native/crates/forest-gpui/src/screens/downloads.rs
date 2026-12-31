use gpui_kit::{
    Context, Entity, FontWeight, IntoElement, ParentElement, Styled, Window, div, px,
};

use crate::app::ForestRootView;
use crate::common::{Badge, BadgeVariant, Empty, EmptyDescription, EmptyTitle, Input, InputState};
use crate::components::job_card::render_job_card;
use crate::theme::{FONT_FAMILY, SemanticTheme};

pub fn render_downloads(
    view: &ForestRootView,
    search_input: &Entity<InputState>,
    theme: &SemanticTheme,
    _window: &mut Window,
    cx: &mut Context<ForestRootView>,
) -> impl IntoElement {
    let query = search_input.read(cx).value().to_string();
    let active_count = view.model.active_download_count();
    let sorted = view.model.sorted_jobs(&query);

    let view_handle = cx.entity().clone();

    div()
        .w_full()
        .max_w(px(920.0))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .font_family(FONT_FAMILY)
        // Header row
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap(px(12.0))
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
                                .child("Downloads"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(12.5))
                                .text_color(theme.text_muted)
                                .child("Active downloads appear on top; completed items move below.")
                                .child(
                                    Badge::new(if active_count > 0 {
                                        format!("{active_count} active")
                                    } else {
                                        "Idle".to_string()
                                    })
                                    .variant(BadgeVariant::Secondary)
                                    .theme(theme),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(260.0))
                        .child(Input::new(search_input).search().theme(theme)),
                ),
        )
        // Job list or empty state
        .child(if sorted.is_empty() {
            div()
                .pt(px(24.0))
                .child(
                    Empty::new()
                        .theme(theme)
                        .child(EmptyTitle::new(if query.trim().is_empty() {
                            "Your queue is peaceful"
                        } else {
                            "No matching downloads"
                        })
                        .theme(theme))
                        .child(
                            EmptyDescription::new(if query.trim().is_empty() {
                                "Paste a YouTube link on Home to start downloading."
                            } else {
                                "Try a different search term."
                            })
                            .theme(theme),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .children(sorted.into_iter().map(|job| {
                    let handle = view_handle.clone();
                    render_job_card(job, theme, move |id, action, _, _, cx| {
                        handle.update(cx, |this, cx| {
                            this.handle_job_action(&id, action, cx);
                        });
                    })
                }))
                .into_any_element()
        })
}
