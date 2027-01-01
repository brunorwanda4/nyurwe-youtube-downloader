#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod common;
mod components;
mod hooks;
mod screens;
mod state;
mod theme;
mod window_state;

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use gpui_kit::{AppContext, TitlebarOptions, WindowOptions, px, size};

use crate::app::ForestRootView;
use crate::assets::AppAssets;
use crate::window_state::{
    MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, resolve_startup_window, save_window_state,
};

fn main() {
    let application = gpui_kit::application().with_assets(AppAssets);
    application.run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);

        // Register embedded Bootstrap Icons fonts from `iconflow` into GPUI's text system.
        let icon_fonts: Vec<Cow<'static, [u8]>> = iconflow::fonts()
            .iter()
            .map(|font| Cow::Borrowed(font.bytes))
            .collect();
        if let Err(err) = cx.text_system().add_fonts(icon_fonts) {
            eprintln!("Warning: failed to load iconflow Bootstrap fonts: {err:?}");
        }

        let (initial_window_state, window_bounds) = resolve_startup_window(cx);
        let shared_window_state = Arc::new(Mutex::new(initial_window_state));

        let quit_window_state = Arc::clone(&shared_window_state);
        cx.on_app_quit(move |_| {
            if let Ok(locked) = quit_window_state.lock() {
                let _ = save_window_state(&locked);
            }
            async {}
        })
        .detach();

        let options = WindowOptions {
            window_bounds: Some(window_bounds),
            window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
            titlebar: Some(TitlebarOptions {
                title: Some("Forest Download".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            ..Default::default()
        };

        let window_state_for_view = Arc::clone(&shared_window_state);
        let _ = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| ForestRootView::new(Some(window_state_for_view), window, cx))
        });
    });
}
