// SPDX-License-Identifier: GPL-3.0-only
//! Application metadata constants and Dark/Light/Follow-System color palette.

use gpui::WindowAppearance;
use rv_core::ThemePreference;

/// Canonical project author displayed in the About dialog and package metadata.
pub const APP_AUTHOR: &str = "CodingRookie98";

/// Canonical GitHub repository URL displayed in the About dialog and external links.
pub const APP_REPO_URL: &str = "https://github.com/CodingRookie98/RookieView";

/// Effective concrete theme resolved from [`ThemePreference`] and OS appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Dark,
    Light,
}

/// Convert a `0xRRGGBB` hex color into normalized `[r, g, b, 1.0]` channels for `RenderScene`.
pub const fn rgb_u32_to_rgba_f32(rgb: u32) -> [f32; 4] {
    let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
    let b = (rgb & 0xff) as f32 / 255.0;
    [r, g, b, 1.0]
}

/// Convert a GPUI [`WindowAppearance`] into whether the OS prefers dark mode.
pub fn is_dark_appearance(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

/// Resolve a user [`ThemePreference`] against the current OS dark-mode state.
pub fn resolve_theme(pref: ThemePreference, os_is_dark: bool) -> ResolvedTheme {
    match pref {
        ThemePreference::System => {
            if os_is_dark {
                ResolvedTheme::Dark
            } else {
                ResolvedTheme::Light
            }
        }
        ThemePreference::Dark => ResolvedTheme::Dark,
        ThemePreference::Light => ResolvedTheme::Light,
    }
}

/// Concrete RGB / RGBA color tokens shared across all RookieView UI surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub resolved: ResolvedTheme,
    pub canvas_bg: u32,
    pub empty_text: u32,
    pub titlebar_bg: u32,
    pub titlebar_border: u32,
    pub titlebar_text: u32,
    pub win_btn_text: u32,
    pub win_btn_hover: u32,
    pub win_close_hover: u32,
    pub menubar_bg: u32,
    pub menubar_border: u32,
    pub surface_bg: u32,
    pub surface_elevated_bg: u32,
    pub surface_border: u32,
    pub surface_divider: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub btn_bg: u32,
    pub btn_hover: u32,
    pub btn_border: u32,
    pub btn_text: u32,
    pub btn_active_bg: u32,
    pub btn_active_hover: u32,
    pub btn_active_border: u32,
    pub btn_active_text: u32,
    pub overlay_rgba: u32,
    pub hover_bar_rgba: u32,
    pub anim_bar_rgba: u32,
    pub modal_backdrop_rgba: u32,
    pub row_bg: u32,
    pub row_alt_bg: u32,
    pub danger_btn_bg: u32,
    pub accent_text: u32,
    pub progress_track_bg: u32,
    pub progress_fill_bg: u32,
}

impl ThemePalette {
    /// Return the static color palette matching `resolved`.
    pub const fn for_theme(resolved: ResolvedTheme) -> Self {
        match resolved {
            ResolvedTheme::Dark => Self::dark(),
            ResolvedTheme::Light => Self::light(),
        }
    }

    /// Resolve a [`ThemePalette`] directly from [`ThemePreference`] and OS appearance.
    pub fn from_preference(pref: ThemePreference, os_is_dark: bool) -> Self {
        Self::for_theme(resolve_theme(pref, os_is_dark))
    }

    /// Classic dark palette aligned with BandiView (`#202020` canvas).
    pub const fn dark() -> Self {
        Self {
            resolved: ResolvedTheme::Dark,
            canvas_bg: 0x202020,
            empty_text: 0xffffff,
            titlebar_bg: 0x181818,
            titlebar_border: 0x2d2d2d,
            titlebar_text: 0xe5e7eb,
            win_btn_text: 0xf3f4f6,
            win_btn_hover: 0x363636,
            win_close_hover: 0xc42b1c,
            menubar_bg: 0x202020,
            menubar_border: 0x323232,
            surface_bg: 0x262626,
            surface_elevated_bg: 0x282828,
            surface_border: 0x3f3f46,
            surface_divider: 0x3a3a3a,
            text_primary: 0xffffff,
            text_secondary: 0xd4d4d8,
            text_muted: 0xa1a1aa,
            btn_bg: 0x3a3a3a,
            btn_hover: 0x4c4c4c,
            btn_border: 0x52525b,
            btn_text: 0xffffff,
            btn_active_bg: 0x2563eb,
            btn_active_hover: 0x1d4ed8,
            btn_active_border: 0x60a5fa,
            btn_active_text: 0xffffff,
            overlay_rgba: 0x18181bd9,
            hover_bar_rgba: 0x1e1e1ee6,
            anim_bar_rgba: 0x282828ee,
            modal_backdrop_rgba: 0x000000aa,
            row_bg: 0x2f2f2f,
            row_alt_bg: 0x363636,
            danger_btn_bg: 0x5a2e2e,
            accent_text: 0x93c5fd,
            progress_track_bg: 0x4a4a4a,
            progress_fill_bg: 0x3b82f6,
        }
    }

    /// High-contrast light palette (`#f3f4f6` canvas).
    pub const fn light() -> Self {
        Self {
            resolved: ResolvedTheme::Light,
            canvas_bg: 0xf3f4f6,
            empty_text: 0x111827,
            titlebar_bg: 0xe5e7eb,
            titlebar_border: 0xd1d5db,
            titlebar_text: 0x111827,
            win_btn_text: 0x111827,
            win_btn_hover: 0xd1d5db,
            win_close_hover: 0xfca5a5,
            menubar_bg: 0xf8fafc,
            menubar_border: 0xd1d5db,
            surface_bg: 0xffffff,
            surface_elevated_bg: 0xffffff,
            surface_border: 0xd1d5db,
            surface_divider: 0xe5e7eb,
            text_primary: 0x111827,
            text_secondary: 0x374151,
            text_muted: 0x6b7280,
            btn_bg: 0xe5e7eb,
            btn_hover: 0xd1d5db,
            btn_border: 0xcbd5e1,
            btn_text: 0x111827,
            btn_active_bg: 0x2563eb,
            btn_active_hover: 0x1d4ed8,
            btn_active_border: 0x1d4ed8,
            btn_active_text: 0xffffff,
            overlay_rgba: 0xf8fafbeb,
            hover_bar_rgba: 0xffffffeb,
            anim_bar_rgba: 0xffffffeb,
            modal_backdrop_rgba: 0x0f172a66,
            row_bg: 0xf3f4f6,
            row_alt_bg: 0xe5e7eb,
            danger_btn_bg: 0xdc2626,
            accent_text: 0x1d4ed8,
            progress_track_bg: 0xd1d5db,
            progress_fill_bg: 0x2563eb,
        }
    }
}
