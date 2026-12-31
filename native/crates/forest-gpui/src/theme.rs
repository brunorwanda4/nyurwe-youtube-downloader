#![allow(dead_code)]

use gpui_kit::{Hsla, Pixels, Rgba, hsla, px, rgb};
use serde::{Deserialize, Serialize};

pub const FONT_FAMILY: &str = "Segoe UI";

pub const RADIUS_SM: f32 = 6.0;
pub const RADIUS_MD: f32 = 8.0;
pub const RADIUS_LG: f32 = 12.0;
pub const RADIUS_XL: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn is_dark(&self) -> bool {
        matches!(self, ThemeMode::Dark)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub primary: String,
    pub primary_hover: String,
    pub primary_pressed: String,
    pub primary_deep: String,
    pub dark_canvas: String,
    pub dark_surface: String,
    pub dark_elevated: String,
    pub text_muted: String,
    pub light_border: String,
    pub light_canvas: String,
    pub light_surface: String,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        // Forest Download signature palette: deep emerald canvas + warm gold accent.
        Self {
            primary: "#DBC275".to_string(),
            primary_hover: "#E6CF86".to_string(),
            primary_pressed: "#C5AA5B".to_string(),
            primary_deep: "#243528".to_string(),
            dark_canvas: "#071610".to_string(),
            dark_surface: "#0D241A".to_string(),
            dark_elevated: "#133224".to_string(),
            text_muted: "#9DB2A5".to_string(),
            light_border: "#D4DFD8".to_string(),
            light_canvas: "#F4F8F5".to_string(),
            light_surface: "#FFFFFF".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SemanticTheme {
    pub mode: ThemeMode,
    pub font_family: &'static str,
    pub radius_base: f32,
    pub bg_canvas: Hsla,
    pub bg_surface: Hsla,
    pub bg_elevated: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub border_subtle: Hsla,
    pub ring: Hsla,
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_pressed: Hsla,
    pub primary_deep: Hsla,
    pub income_color: Hsla,
    pub expense_color: Hsla,
    pub warning_color: Hsla,
}

impl SemanticTheme {
    pub fn forest_dark() -> Self {
        Self::from_config_with_radius(&ThemeConfig::default(), ThemeMode::Dark, RADIUS_LG)
    }

    pub fn from_config(config: &ThemeConfig, mode: ThemeMode) -> Self {
        Self::from_config_with_radius(config, mode, RADIUS_LG)
    }

    pub fn from_config_with_radius(config: &ThemeConfig, mode: ThemeMode, radius_base: f32) -> Self {
        let radius_base = radius_base.max(0.0);
        let primary = hex_to_hsla(&config.primary);
        let primary_hover = hex_to_hsla(&config.primary_hover);
        let primary_pressed = hex_to_hsla(&config.primary_pressed);
        let primary_deep = hex_to_hsla(&config.primary_deep);

        match mode {
            ThemeMode::Dark => Self {
                mode,
                font_family: FONT_FAMILY,
                radius_base,
                bg_canvas: hex_to_hsla(&config.dark_canvas),
                bg_surface: hex_to_hsla(&config.dark_surface),
                bg_elevated: hex_to_hsla(&config.dark_elevated),
                text_primary: hex_to_hsla("#F1F6F2"),
                text_secondary: hex_to_hsla("#D4E2D9"),
                text_muted: hex_to_hsla(&config.text_muted),
                border_subtle: hsla(0.41, 0.20, 0.85, 0.12),
                ring: primary,
                primary,
                primary_hover,
                primary_pressed,
                primary_deep,
                income_color: hex_to_hsla("#4ADE80"),
                expense_color: hex_to_hsla("#F87171"),
                warning_color: hex_to_hsla("#FBBF24"),
            },
            ThemeMode::Light => Self {
                mode,
                font_family: FONT_FAMILY,
                radius_base,
                bg_canvas: hex_to_hsla(&config.light_canvas),
                bg_surface: hex_to_hsla(&config.light_surface),
                bg_elevated: hex_to_hsla("#E9F0EC"),
                text_primary: hex_to_hsla("#0E1D14"),
                text_secondary: hex_to_hsla("#1E3327"),
                text_muted: hex_to_hsla("#4E6458"),
                border_subtle: hex_to_hsla(&config.light_border),
                ring: primary,
                primary,
                primary_hover,
                primary_pressed,
                primary_deep,
                income_color: hex_to_hsla("#15803D"),
                expense_color: hex_to_hsla("#DC2626"),
                warning_color: hex_to_hsla("#D97706"),
            },
        }
    }

    pub fn radius_sm(&self) -> Pixels {
        px((self.radius_base - 4.0).max(2.0))
    }
    pub fn radius_md(&self) -> Pixels {
        px((self.radius_base - 2.0).max(4.0))
    }
    pub fn radius_lg(&self) -> Pixels {
        px(self.radius_base)
    }
    pub fn radius_xl(&self) -> Pixels {
        px(self.radius_base + 4.0)
    }
    pub fn radius_2xl(&self) -> Pixels {
        px(self.radius_base + 8.0)
    }
}

pub fn hex_to_hsla(hex: &str) -> Hsla {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let Ok(val) = u32::from_str_radix(clean, 16) {
            return Rgba::from(rgb(val)).into();
        }
    }
    hsla(0.0, 0.0, 0.5, 1.0)
}
