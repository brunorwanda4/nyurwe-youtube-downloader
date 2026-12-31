#![allow(dead_code)]

use gpui_kit::{Hsla, IntoElement, ParentElement, Styled, div, px};

use crate::theme::SemanticTheme;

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
    Close,
    Zap,
    Layers,
    Refresh,
}

impl AppIcon {
    pub const fn asset_path(self) -> &'static str {
        ""
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            AppIcon::Check => "✓",
            AppIcon::Eye => "◉",
            AppIcon::EyeSlash => "◎",
            AppIcon::Minus => "−",
            AppIcon::SyncPending => "◌",
            AppIcon::Home => "⌂",
            AppIcon::Download => "↓",
            AppIcon::History => "↺",
            AppIcon::Playlist => "♫",
            AppIcon::Settings => "⚙",
            AppIcon::Search => "⌕",
            AppIcon::Folder => "▤",
            AppIcon::Plus => "+",
            AppIcon::Trash => "✕",
            AppIcon::Play => "▶",
            AppIcon::Pause => "❚❚",
            AppIcon::Close => "×",
            AppIcon::Zap => "⚡",
            AppIcon::Layers => "≡",
            AppIcon::Refresh => "↻",
        }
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

pub fn app_icon(
    icon: AppIcon,
    size: IconSize,
    tone: IconTone,
    theme: &SemanticTheme,
) -> impl IntoElement {
    let sz = size.px();
    div()
        .w(px(sz))
        .h(px(sz))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .text_size(px(sz))
        .line_height(px(sz))
        .text_color(tone.resolve(theme))
        .child(icon.glyph())
}
