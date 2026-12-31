#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod common;
mod components;
mod hooks;
mod screens;
mod state;
mod theme;

use std::borrow::Cow;

use gpui_kit::{AppContext, TitlebarOptions, WindowOptions, px, size};

use crate::app::ForestRootView;
use crate::assets::AppAssets;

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

        let options = WindowOptions {
            window_min_size: Some(size(px(900.0), px(620.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("Forest Download".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            ..Default::default()
        };

        let _ = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| ForestRootView::new(window, cx))
        });
    });
}
