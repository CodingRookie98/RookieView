// SPDX-License-Identifier: GPL-3.0-only
//! Monochrome UI icon set embedded from `assets/icons/ui/*.svg`.
//!
//! The SVG artwork comes from Lucide and is licensed under the ISC License
//! (see `assets/icons/ui/LICENSE-lucide.txt`); this module only exposes typed
//! helpers that tint each 24x24 outline icon through GPUI's alpha mask.

use gpui::{Styled, Svg, px, rgb, svg};

/// Semantic monochrome icon used across RookieView chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiIcon {
    X,
    Copy,
    List,
    Image,
    Folder,
    Pencil,
    Save,
    ExternalLink,
    Info,
    MapPin,
    Minus,
    Plus,
    RotateCw,
    ChevronLeft,
    ChevronRight,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    RotateCcw,
    Maximize,
    Minimize,
    Expand,
    Shrink,
    Lock,
    Unlock,
    Square,
}

/// Every available [`UiIcon`] in a stable order.
pub const ALL: &[UiIcon] = &[
    UiIcon::X,
    UiIcon::Copy,
    UiIcon::List,
    UiIcon::Image,
    UiIcon::Folder,
    UiIcon::Pencil,
    UiIcon::Save,
    UiIcon::ExternalLink,
    UiIcon::Info,
    UiIcon::MapPin,
    UiIcon::Minus,
    UiIcon::Plus,
    UiIcon::RotateCw,
    UiIcon::ChevronLeft,
    UiIcon::ChevronRight,
    UiIcon::Play,
    UiIcon::Pause,
    UiIcon::SkipBack,
    UiIcon::SkipForward,
    UiIcon::RotateCcw,
    UiIcon::Maximize,
    UiIcon::Minimize,
    UiIcon::Expand,
    UiIcon::Shrink,
    UiIcon::Lock,
    UiIcon::Unlock,
    UiIcon::Square,
];

/// Return the embedded SVG source for `icon`.
pub fn icon_svg_bytes(icon: UiIcon) -> &'static [u8] {
    match icon {
        UiIcon::X => include_bytes!("../../../assets/icons/ui/x.svg"),
        UiIcon::Copy => include_bytes!("../../../assets/icons/ui/copy.svg"),
        UiIcon::List => include_bytes!("../../../assets/icons/ui/list.svg"),
        UiIcon::Image => include_bytes!("../../../assets/icons/ui/image.svg"),
        UiIcon::Folder => include_bytes!("../../../assets/icons/ui/folder.svg"),
        UiIcon::Pencil => include_bytes!("../../../assets/icons/ui/pencil.svg"),
        UiIcon::Save => include_bytes!("../../../assets/icons/ui/save.svg"),
        UiIcon::ExternalLink => include_bytes!("../../../assets/icons/ui/external-link.svg"),
        UiIcon::Info => include_bytes!("../../../assets/icons/ui/info.svg"),
        UiIcon::MapPin => include_bytes!("../../../assets/icons/ui/map-pin.svg"),
        UiIcon::Minus => include_bytes!("../../../assets/icons/ui/minus.svg"),
        UiIcon::Plus => include_bytes!("../../../assets/icons/ui/plus.svg"),
        UiIcon::RotateCw => include_bytes!("../../../assets/icons/ui/rotate-cw.svg"),
        UiIcon::ChevronLeft => include_bytes!("../../../assets/icons/ui/chevron-left.svg"),
        UiIcon::ChevronRight => include_bytes!("../../../assets/icons/ui/chevron-right.svg"),
        UiIcon::Play => include_bytes!("../../../assets/icons/ui/play.svg"),
        UiIcon::Pause => include_bytes!("../../../assets/icons/ui/pause.svg"),
        UiIcon::SkipBack => include_bytes!("../../../assets/icons/ui/skip-back.svg"),
        UiIcon::SkipForward => include_bytes!("../../../assets/icons/ui/skip-forward.svg"),
        UiIcon::RotateCcw => include_bytes!("../../../assets/icons/ui/rotate-ccw.svg"),
        UiIcon::Maximize => include_bytes!("../../../assets/icons/ui/maximize.svg"),
        UiIcon::Minimize => include_bytes!("../../../assets/icons/ui/minimize.svg"),
        UiIcon::Expand => include_bytes!("../../../assets/icons/ui/expand.svg"),
        UiIcon::Shrink => include_bytes!("../../../assets/icons/ui/shrink.svg"),
        UiIcon::Lock => include_bytes!("../../../assets/icons/ui/lock.svg"),
        UiIcon::Unlock => include_bytes!("../../../assets/icons/ui/unlock.svg"),
        UiIcon::Square => include_bytes!("../../../assets/icons/ui/square.svg"),
    }
}

/// Build a monochrome SVG element tinted with `color` (`0xRRGGBB`) at `size_px`.
pub fn icon(icon: UiIcon, size_px: f32, color: u32) -> Svg {
    svg()
        .data(icon_svg_bytes(icon))
        .flex_none()
        .w(px(size_px))
        .h(px(size_px))
        .text_color(rgb(color))
}
