#![allow(dead_code)]

use gpui_kit::{Hsla, IntoElement, ParentElement, Styled, div, px};
use iconflow::{IconRef, Pack, Size, Style, try_icon};

use crate::theme::SemanticTheme;

/// Type-safe catalog of Bootstrap Icons backed by `iconflow` (`pack-bootstrap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppIcon {
    // Required by copied familion common/ components
    Check,
    Eye,
    EyeSlash,
    Minus,
    SyncPending,
    // Forest Download navigation & actions
    Home,
    Download,
    History,
    Playlist,
    Settings,
    Search,
    Folder,
    Plus,
    Trash,
    Play,
    Pause,
    SkipForward,
    Close,
    Zap,
    Layers,
    Refresh,
    ChevronDown,
    ChevronUp,
    PanelLeft,
    Key,
    Login,
    Github,
    Whatsapp,
    Phone,
    Instagram,
    ExternalLink,
}

impl AppIcon {
    pub const fn asset_path(self) -> &'static str {
        ""
    }

    /// Maps each app icon to its official Bootstrap Icons name in `iconflow`.
    pub const fn bootstrap_name(self) -> &'static str {
        match self {
            AppIcon::Check => "check-lg",
            AppIcon::Eye => "eye",
            AppIcon::EyeSlash => "eye-slash",
            AppIcon::Minus => "dash",
            AppIcon::SyncPending => "arrow-repeat",
            AppIcon::Home => "house",
            AppIcon::Download => "download",
            AppIcon::History => "clock-history",
            AppIcon::Playlist => "music-note-list",
            AppIcon::Settings => "gear",
            AppIcon::Search => "search",
            AppIcon::Folder => "folder2-open",
            AppIcon::Plus => "plus-lg",
            AppIcon::Trash => "trash",
            AppIcon::Play => "play",
            AppIcon::Pause => "pause",
            AppIcon::SkipForward => "skip-forward",
            AppIcon::Close => "x-lg",
            AppIcon::Zap => "lightning-charge",
            AppIcon::Layers => "layers",
            AppIcon::Refresh => "arrow-clockwise",
            AppIcon::ChevronDown => "chevron-down",
            AppIcon::ChevronUp => "chevron-up",
            AppIcon::PanelLeft => "layout-sidebar",
            AppIcon::Key => "key",
            AppIcon::Login => "box-arrow-in-right",
            AppIcon::Github => "github",
            AppIcon::Whatsapp => "whatsapp",
            AppIcon::Phone => "telephone",
            AppIcon::Instagram => "instagram",
            AppIcon::ExternalLink => "box-arrow-up-right",
        }
    }

    pub const fn bootstrap_style(self) -> Style {
        match self {
            AppIcon::Play | AppIcon::Pause | AppIcon::SkipForward | AppIcon::Zap => Style::Filled,
            _ => Style::Regular,
        }
    }

    /// Resolves the `iconflow` font family + Unicode codepoint for this Bootstrap icon.
    #[inline]
    pub fn resolve(self) -> Option<IconRef> {
        try_icon(
            Pack::Bootstrap,
            self.bootstrap_name(),
            self.bootstrap_style(),
            Size::Regular,
        )
        .or_else(|_| try_icon(Pack::Bootstrap, self.bootstrap_name(), Style::Regular, Size::Regular))
        .ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconSize {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

impl IconSize {
    pub const fn px(self) -> f32 {
        match self {
            IconSize::Xs => 12.0,
            IconSize::Sm => 14.0,
            IconSize::Md => 16.0,
            IconSize::Lg => 20.0,
            IconSize::Xl => 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconTone {
    Default,
    Primary,
    Secondary,
    Muted,
    Brand,
    AccentPrimary,
    OnPrimaryButton,
    Success,
    Warning,
    Expense,
    Destructive,
    Custom(Hsla),
}

impl IconTone {
    pub fn color(self, theme: &SemanticTheme) -> Hsla {
        self.resolve(theme)
    }

    pub fn resolve(self, theme: &SemanticTheme) -> Hsla {
        match self {
            IconTone::Default | IconTone::Primary => theme.text_primary,
            IconTone::Secondary => theme.text_secondary,
            IconTone::Muted => theme.text_muted,
            IconTone::Brand | IconTone::AccentPrimary => theme.primary,
            IconTone::OnPrimaryButton => theme.bg_canvas,
            IconTone::Success => theme.income_color,
            IconTone::Warning => theme.warning_color,
            IconTone::Expense | IconTone::Destructive => theme.expense_color,
            IconTone::Custom(c) => c,
        }
    }
}

/// Renders a crisp GPU-accelerated Bootstrap icon from `iconflow`.
pub fn app_icon(
    icon: AppIcon,
    size: IconSize,
    tone: IconTone,
    theme: &SemanticTheme,
) -> impl IntoElement {
    let sz = size.px();
    let (family, glyph) = match icon.resolve() {
        Some(icon_ref) => (
            icon_ref.family,
            char::from_u32(icon_ref.codepoint)
                .map(|c| c.to_string())
                .unwrap_or_default(),
        ),
        None => ("Bootstrap Regular", String::new()),
    };

    div()
        .w(px(sz))
        .h(px(sz))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .font_family(family)
        .text_size(px(sz))
        .line_height(px(sz))
        .text_color(tone.resolve(theme))
        .child(glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_bootstrap_icons_resolve_in_iconflow() {
        let all = [
            AppIcon::Check,
            AppIcon::Eye,
            AppIcon::EyeSlash,
            AppIcon::Minus,
            AppIcon::SyncPending,
            AppIcon::Home,
            AppIcon::Download,
            AppIcon::History,
            AppIcon::Playlist,
            AppIcon::Settings,
            AppIcon::Search,
            AppIcon::Folder,
            AppIcon::Plus,
            AppIcon::Trash,
            AppIcon::Play,
            AppIcon::Pause,
            AppIcon::Close,
            AppIcon::Zap,
            AppIcon::Layers,
            AppIcon::Refresh,
            AppIcon::ChevronDown,
            AppIcon::ChevronUp,
            AppIcon::PanelLeft,
            AppIcon::Key,
            AppIcon::Login,
            AppIcon::Github,
            AppIcon::Whatsapp,
            AppIcon::Phone,
            AppIcon::Instagram,
            AppIcon::ExternalLink,
        ];
        for icon in all {
            assert!(
                icon.resolve().is_some(),
                "Bootstrap icon {:?} ({}) failed to resolve in iconflow",
                icon,
                icon.bootstrap_name()
            );
        }
    }
}
