//! Persistent window bounds memory and screen-aware sizing helpers.
//!
//! Adapted from `familion` GPUI `window_state.rs`.
//! Stores user window geometry (`width`, `height`, `x`, `y`, `is_maximized`) in
//! `%LOCALAPPDATA%\com.brunorwanda.ytgrab\window_state.json` using atomic
//! temp-file writes, and validates restored coordinates against currently
//! connected displays so windows never launch oversized or off-screen.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Bounds, Pixels, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

pub const MIN_WINDOW_WIDTH: f32 = 480.0;
pub const MIN_WINDOW_HEIGHT: f32 = 520.0;
pub const MAX_INITIAL_WIDTH: f32 = 1440.0;
pub const MAX_INITIAL_HEIGHT: f32 = 900.0;
pub const SIDEBAR_COLLAPSE_BREAKPOINT: f32 = 960.0;
pub const WINDOW_STATE_SAVE_DEBOUNCE_MS: u64 = 300;

const INITIAL_WIDTH_RATIO: f32 = 0.82;
const INITIAL_HEIGHT_RATIO: f32 = 0.82;
const COMPACT_MARGIN_X: f32 = 48.0;
const COMPACT_MARGIN_Y: f32 = 84.0;
const DEFAULT_FALLBACK_WIDTH: f32 = 1120.0;
const DEFAULT_FALLBACK_HEIGHT: f32 = 680.0;
const MIN_REACHABLE_OVERLAP_X: f32 = 120.0;
const MIN_REACHABLE_OVERLAP_Y: f32 = 40.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedWindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub is_maximized: bool,
}

impl Default for SavedWindowState {
    fn default() -> Self {
        compute_initial_state(DisplayRect::new(
            0.0,
            0.0,
            DEFAULT_FALLBACK_WIDTH,
            DEFAULT_FALLBACK_HEIGHT,
        ))
    }
}

impl SavedWindowState {
    /// Updates live window geometry from GPUI `Window::bounds()`.
    ///
    /// Always records `is_maximized`, while only updating `width`, `height`, `x`,
    /// and `y` when windowed (`!is_maximized && !is_fullscreen`) so maximizing
    /// never overwrites the user's custom windowed size.
    pub fn update_from_bounds(
        &mut self,
        bounds: Bounds<Pixels>,
        is_maximized: bool,
        is_fullscreen: bool,
    ) -> bool {
        let mut changed = self.is_maximized != is_maximized;
        self.is_maximized = is_maximized;

        if !is_maximized && !is_fullscreen {
            let next_w = f32::from(bounds.size.width).round();
            let next_h = f32::from(bounds.size.height).round();
            let next_x = f32::from(bounds.origin.x).round();
            let next_y = f32::from(bounds.origin.y).round();

            if next_w.is_finite()
                && next_h.is_finite()
                && next_x.is_finite()
                && next_y.is_finite()
                && next_w >= MIN_WINDOW_WIDTH
                && next_h >= MIN_WINDOW_HEIGHT
                && (self.width != next_w
                    || self.height != next_h
                    || self.x != Some(next_x)
                    || self.y != Some(next_y))
            {
                self.width = next_w;
                self.height = next_h;
                self.x = Some(next_x);
                self.y = Some(next_y);
                changed = true;
            }
        }

        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl DisplayRect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn from_gpui_bounds(bounds: Bounds<Pixels>) -> Self {
        Self {
            x: f32::from(bounds.origin.x),
            y: f32::from(bounds.origin.y),
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
        }
    }

    #[inline]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[inline]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn intersection_dims(self, x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
        let overlap_w = (self.right().min(x + width) - self.x.max(x)).max(0.0);
        let overlap_h = (self.bottom().min(y + height) - self.y.max(y)).max(0.0);
        (overlap_w, overlap_h)
    }
}

/// Computes first-launch window dimensions from the primary display's bounds:
/// 82% width x 82% height capped at `1440 x 900`, clamped within
/// `(display.width - 48.0) x (display.height - 84.0)` so titlebar and taskbar
/// stay cleanly visible even on compact 1366x768 or 1280x720 laptops.
pub fn compute_initial_state(primary: DisplayRect) -> SavedWindowState {
    let disp_w = if primary.width.is_finite() && primary.width > 0.0 {
        primary.width
    } else {
        DEFAULT_FALLBACK_WIDTH
    };
    let disp_h = if primary.height.is_finite() && primary.height > 0.0 {
        primary.height
    } else {
        DEFAULT_FALLBACK_HEIGHT
    };

    let max_usable_w = (disp_w - COMPACT_MARGIN_X).max(MIN_WINDOW_WIDTH.min(disp_w));
    let max_usable_h = (disp_h - COMPACT_MARGIN_Y).max(MIN_WINDOW_HEIGHT.min(disp_h));

    let raw_w = (disp_w * INITIAL_WIDTH_RATIO).min(MAX_INITIAL_WIDTH);
    let raw_h = (disp_h * INITIAL_HEIGHT_RATIO).min(MAX_INITIAL_HEIGHT);

    let min_w = MIN_WINDOW_WIDTH.min(max_usable_w);
    let min_h = MIN_WINDOW_HEIGHT.min(max_usable_h);

    let width = raw_w.clamp(min_w, max_usable_w).round();
    let height = raw_h.clamp(min_h, max_usable_h).round();

    SavedWindowState {
        width,
        height,
        x: None,
        y: None,
        is_maximized: false,
    }
}

/// Validates and clamps a persisted `SavedWindowState` against currently
/// connected displays, re-centering safely on `primary` if bounds are invalid
/// or a previously used monitor was disconnected.
pub fn resolve_saved_state(
    saved: Option<SavedWindowState>,
    primary: DisplayRect,
    displays: &[DisplayRect],
) -> SavedWindowState {
    let Some(s) = saved else {
        return compute_initial_state(primary);
    };

    if !s.width.is_finite() || !s.height.is_finite() || s.width <= 0.0 || s.height <= 0.0 {
        let mut fallback = compute_initial_state(primary);
        fallback.is_maximized = s.is_maximized;
        return fallback;
    }

    let candidates = if displays.is_empty() {
        std::slice::from_ref(&primary)
    } else {
        displays
    };

    if let (Some(x), Some(y)) = (s.x, s.y)
        && x.is_finite()
        && y.is_finite()
        && let Some(target) = find_reachable_display(x, y, s.width, s.height, candidates)
    {
        let (width, height) = clamp_dims_to_display(s.width, s.height, target);
        let max_x = (target.right() - width).max(target.x);
        let max_y = (target.bottom() - height).max(target.y);
        let clamped_x = x.clamp(target.x, max_x).round();
        let clamped_y = y.clamp(target.y, max_y).round();

        return SavedWindowState {
            width,
            height,
            x: Some(clamped_x),
            y: Some(clamped_y),
            is_maximized: s.is_maximized,
        };
    }

    let (width, height) = clamp_dims_to_display(s.width, s.height, primary);
    SavedWindowState {
        width,
        height,
        x: None,
        y: None,
        is_maximized: s.is_maximized,
    }
}

fn clamp_dims_to_display(width: f32, height: f32, display: DisplayRect) -> (f32, f32) {
    let disp_w = if display.width.is_finite() && display.width > 0.0 {
        display.width
    } else {
        DEFAULT_FALLBACK_WIDTH
    };
    let disp_h = if display.height.is_finite() && display.height > 0.0 {
        display.height
    } else {
        DEFAULT_FALLBACK_HEIGHT
    };

    let min_w = MIN_WINDOW_WIDTH.min(disp_w);
    let min_h = MIN_WINDOW_HEIGHT.min(disp_h);

    (
        width.clamp(min_w, disp_w).round(),
        height.clamp(min_h, disp_h).round(),
    )
}

fn find_reachable_display(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    displays: &[DisplayRect],
) -> Option<DisplayRect> {
    let min_overlap_x = MIN_REACHABLE_OVERLAP_X.min(width * 0.5);
    let mut best: Option<(f32, DisplayRect)> = None;

    for &display in displays {
        let (overlap_w, overlap_h) = display.intersection_dims(x, y, width, height);
        let titlebar_visible =
            y >= display.y - 16.0 && y <= display.bottom() - MIN_REACHABLE_OVERLAP_Y;
        if overlap_w >= min_overlap_x && overlap_h >= MIN_REACHABLE_OVERLAP_Y && titlebar_visible {
            let area = overlap_w * overlap_h;
            if best.is_none_or(|(best_area, _)| area > best_area) {
                best = Some((area, display));
            }
        }
    }

    best.map(|(_, d)| d)
}

/// Returns `true` when the desktop sidebar should auto-expand (`>= 960px`).
#[inline]
pub fn should_auto_expand_sidebar(viewport_width: f32) -> bool {
    viewport_width >= SIDEBAR_COLLAPSE_BREAKPOINT
}

/// Resolves the initial `SavedWindowState` and GPUI `WindowBounds` from connected displays.
pub fn resolve_startup_window(cx: &App) -> (SavedWindowState, WindowBounds) {
    let displays: Vec<DisplayRect> = cx
        .displays()
        .into_iter()
        .map(|d| DisplayRect::from_gpui_bounds(d.bounds()))
        .collect();
    let primary_display = cx.primary_display();
    let primary_id = primary_display.as_ref().map(|d| d.id());
    let primary_rect = primary_display
        .as_ref()
        .map(|d| DisplayRect::from_gpui_bounds(d.bounds()))
        .or_else(|| displays.first().copied())
        .unwrap_or_else(|| {
            DisplayRect::new(0.0, 0.0, DEFAULT_FALLBACK_WIDTH, DEFAULT_FALLBACK_HEIGHT)
        });

    let loaded = if cfg!(target_os = "android") {
        None
    } else {
        load_window_state()
    };

    let resolved = resolve_saved_state(loaded, primary_rect, &displays);
    let win_size = size(px(resolved.width), px(resolved.height));

    let restored_bounds = match (resolved.x, resolved.y) {
        (Some(x), Some(y)) => Bounds {
            origin: point(px(x), px(y)),
            size: win_size,
        },
        _ => Bounds::centered(primary_id, win_size, cx),
    };

    let window_bounds = if resolved.is_maximized {
        WindowBounds::Maximized(restored_bounds)
    } else {
        WindowBounds::Windowed(restored_bounds)
    };

    (resolved, window_bounds)
}

pub fn window_state_path() -> PathBuf {
    forest_core::default_data_dir().join("window_state.json")
}

pub fn load_window_state() -> Option<SavedWindowState> {
    load_from_path(&window_state_path())
}

pub fn load_from_path(path: &Path) -> Option<SavedWindowState> {
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<SavedWindowState>(&content).ok()
}

pub fn save_window_state(state: &SavedWindowState) -> std::io::Result<()> {
    if cfg!(target_os = "android") {
        return Ok(());
    }
    save_to_path(&window_state_path(), state)
}

pub fn save_to_path(path: &Path, state: &SavedWindowState) -> std::io::Result<()> {
    use std::io::Write;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("window_state.json")
    );
    let tmp_path = path.with_file_name(tmp_name);
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;

    {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }

    std::fs::rename(&tmp_path, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_launch_fits_compact_laptop_screens() {
        let laptop_768 = compute_initial_state(DisplayRect::new(0.0, 0.0, 1366.0, 768.0));
        assert!(laptop_768.width <= 1366.0 - COMPACT_MARGIN_X);
        assert!(laptop_768.height <= 768.0 - COMPACT_MARGIN_Y);
        assert!(laptop_768.width >= MIN_WINDOW_WIDTH);
        assert!(laptop_768.height >= MIN_WINDOW_HEIGHT);

        let laptop_720 = compute_initial_state(DisplayRect::new(0.0, 0.0, 1280.0, 720.0));
        assert!(laptop_720.width <= 1280.0 - COMPACT_MARGIN_X);
        assert!(laptop_720.height <= 720.0 - COMPACT_MARGIN_Y);
    }

    #[test]
    fn subsequent_launch_restores_saved_size_and_position() {
        let primary = DisplayRect::new(0.0, 0.0, 1366.0, 768.0);
        let saved = SavedWindowState {
            width: 960.0,
            height: 620.0,
            x: Some(120.0),
            y: Some(40.0),
            is_maximized: false,
        };
        let resolved = resolve_saved_state(Some(saved.clone()), primary, &[primary]);
        assert_eq!(resolved, saved);
    }

    #[test]
    fn maximizing_never_overwrites_windowed_bounds() {
        let mut state = SavedWindowState {
            width: 980.0,
            height: 640.0,
            x: Some(100.0),
            y: Some(50.0),
            is_maximized: false,
        };
        let max_bounds = Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(1920.0), px(1080.0)),
        };
        assert!(state.update_from_bounds(max_bounds, true, false));
        assert!(state.is_maximized);
        assert_eq!(state.width, 980.0);
        assert_eq!(state.height, 640.0);
    }
}
