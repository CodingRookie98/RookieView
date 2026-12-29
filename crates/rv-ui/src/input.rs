// SPDX-License-Identifier: GPL-3.0-only
//! Pure table-driven keyboard and wheel input router configured by [`InputProfile`] and
//! [`EscAction`].

use rv_core::{AppConfig, Command, EscAction, FitPolicy, InputProfile, ReadingMode, SortOrder};

use crate::ui_actions::{TopPanelKind, UiAction, UiModalKind};

/// Semantic action produced by [`InputRouter::map_key`].
#[derive(Debug, Clone, PartialEq)]
pub enum InputAction {
    /// A single core command to dispatch into `ViewerSession`.
    Single(Command),
    /// A 180-degree rotation (two consecutive 90-degree clockwise steps).
    Rotate180,
    /// Switch to dual-page reading mode (`rtl = true` for R→L, `false` for L→R) while
    /// preserving the current `cover_separate` flag.
    SetDualReadingMode { rtl: bool },
}

impl InputAction {
    /// Expand this action into an ordered sequence of [`Command`] values.
    pub fn into_commands(self) -> Vec<Command> {
        match self {
            Self::Single(cmd) => vec![cmd],
            Self::Rotate180 => vec![Command::RotateCw, Command::RotateCw],
            Self::SetDualReadingMode { rtl } => vec![Command::SetReadingMode(
                crate::modes::dual_mode_preserving_cover(ReadingMode::Single, rtl),
            )],
        }
    }

    /// Resolve mode-dependent actions against the session's active [`ReadingMode`].
    pub fn resolve_for_mode(self, current_mode: ReadingMode) -> Self {
        match self {
            Self::SetDualReadingMode { rtl } => Self::Single(Command::SetReadingMode(
                crate::modes::dual_mode_preserving_cover(current_mode, rtl),
            )),
            other => other,
        }
    }
}

#[derive(Clone, Copy)]
enum ShiftRule {
    Exact(bool),
    Any,
}

struct KeyBinding {
    key: &'static str,
    control: bool,
    alt: bool,
    shift: ShiftRule,
    build: fn() -> InputAction,
}

const SHARED_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        key: "delete",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || {
            InputAction::Single(Command::DeleteCurrent {
                permanent_override: false,
            })
        },
    },
    KeyBinding {
        key: "delete",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(true),
        build: || {
            InputAction::Single(Command::DeleteCurrent {
                permanent_override: true,
            })
        },
    },
    KeyBinding {
        key: "right",
        control: false,
        alt: true,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::RotateCw),
    },
    KeyBinding {
        key: "left",
        control: false,
        alt: true,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::RotateCcw),
    },
    KeyBinding {
        key: "down",
        control: false,
        alt: true,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Rotate180,
    },
    KeyBinding {
        key: "up",
        control: false,
        alt: true,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ResetTransform),
    },
    KeyBinding {
        key: "r",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::RotateCw),
    },
    KeyBinding {
        key: "f",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::FlipVertical),
    },
    KeyBinding {
        key: "m",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::FlipHorizontal),
    },
    KeyBinding {
        key: "k",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ToggleFixZoomLevel),
    },
    KeyBinding {
        key: "i",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(true),
        build: || InputAction::Single(Command::CycleColorManagementMode),
    },
    KeyBinding {
        key: "o",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::RequestOpenFileDialog),
    },
    KeyBinding {
        key: "left",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavPrev),
    },
    KeyBinding {
        key: "right",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavNext),
    },
    KeyBinding {
        key: "home",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavFirst),
    },
    KeyBinding {
        key: "end",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavLast),
    },
    KeyBinding {
        key: "f11",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ToggleFullscreen),
    },
    KeyBinding {
        key: "1",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 1 }),
    },
    KeyBinding {
        key: "2",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 2 }),
    },
    KeyBinding {
        key: "3",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 3 }),
    },
    KeyBinding {
        key: "4",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 4 }),
    },
    KeyBinding {
        key: "5",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 5 }),
    },
    KeyBinding {
        key: "6",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 6 }),
    },
    KeyBinding {
        key: "7",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 7 }),
    },
    KeyBinding {
        key: "8",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 8 }),
    },
    KeyBinding {
        key: "9",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStart { interval_secs: 9 }),
    },
    KeyBinding {
        key: "0",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SlideshowStop),
    },
];

const BANDIVIEW_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        key: "pageup",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavStep(-1)),
    },
    KeyBinding {
        key: "pagedown",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavStep(1)),
    },
    KeyBinding {
        key: "space",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavNext),
    },
    KeyBinding {
        key: "9",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SetFitPolicy(FitPolicy::FitWindow)),
    },
    KeyBinding {
        key: "0",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SetFitPolicy(FitPolicy::ActualSize)),
    },
    KeyBinding {
        key: "tab",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ToggleExifOverlay),
    },
    KeyBinding {
        key: "6",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::SetDualReadingMode { rtl: true },
    },
    KeyBinding {
        key: "7",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::SetDualReadingMode { rtl: false },
    },
    KeyBinding {
        key: "s",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(true),
        build: || InputAction::Single(Command::ToggleCoverSeparate),
    },
    KeyBinding {
        key: "a",
        control: true,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ToggleAlwaysOnTop),
    },
    KeyBinding {
        key: "~",
        control: false,
        alt: false,
        shift: ShiftRule::Any,
        build: || InputAction::Single(Command::ToggleLockHoverBar),
    },
    KeyBinding {
        key: "grave",
        control: false,
        alt: false,
        shift: ShiftRule::Any,
        build: || InputAction::Single(Command::ToggleLockHoverBar),
    },
    KeyBinding {
        key: "8",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SetFitPolicy(FitPolicy::FitWidth)),
    },
    KeyBinding {
        key: "z",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ToggleStretchSmall),
    },
    KeyBinding {
        key: "a",
        control: false,
        alt: true,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::AnimTogglePlay),
    },
    KeyBinding {
        key: "s",
        control: false,
        alt: true,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::SetSortOrder(SortOrder::NameAsc)),
    },
    KeyBinding {
        key: "up",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavPrevFolder),
    },
    KeyBinding {
        key: "down",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavNextFolder),
    },
    KeyBinding {
        key: "x",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::CloseApp),
    },
];

const CLASSIC_ZOOM_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        key: "pageup",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavStep(-10)),
    },
    KeyBinding {
        key: "pagedown",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::NavStep(10)),
    },
    KeyBinding {
        key: "0",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ViewFit),
    },
    KeyBinding {
        key: "1",
        control: false,
        alt: false,
        shift: ShiftRule::Exact(false),
        build: || InputAction::Single(Command::ViewActualSize),
    },
];

fn lookup_binding(
    table: &[KeyBinding],
    key: &str,
    control: bool,
    alt: bool,
    shift: bool,
) -> Option<InputAction> {
    table.iter().find_map(|binding| {
        let shift_matches = match binding.shift {
            ShiftRule::Exact(expected) => shift == expected,
            ShiftRule::Any => true,
        };
        if binding.control == control
            && binding.alt == alt
            && shift_matches
            && key.eq_ignore_ascii_case(binding.key)
        {
            Some((binding.build)())
        } else {
            None
        }
    })
}

/// Configurable keyboard and wheel router mapping raw input events to [`Command`]s.
///
/// Defaults to [`InputProfile::BandiViewDefault`] and [`EscAction::ExitApp`] (ADR-0005 D-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputRouter {
    profile: InputProfile,
    esc_action: EscAction,
}

impl InputRouter {
    /// Create a router with explicit [`InputProfile`] and [`EscAction`].
    pub fn new(profile: InputProfile, esc_action: EscAction) -> Self {
        Self {
            profile,
            esc_action,
        }
    }

    /// Create a router from persistent [`AppConfig`].
    pub fn from_config(config: &AppConfig) -> Self {
        Self::new(config.input_profile, config.esc_action)
    }

    /// Active [`InputProfile`].
    pub fn profile(&self) -> InputProfile {
        self.profile
    }

    /// Active [`EscAction`].
    pub fn esc_action(&self) -> EscAction {
        self.esc_action
    }

    /// Map a normalized key name and modifier state into an [`InputAction`].
    pub fn map_key(
        &self,
        key: &str,
        control: bool,
        alt: bool,
        shift: bool,
        is_fullscreen: bool,
    ) -> Option<InputAction> {
        if !control && !alt && !shift && key.eq_ignore_ascii_case("escape") {
            return match self.esc_action {
                EscAction::ExitApp => Some(InputAction::Single(Command::CloseApp)),
                EscAction::ExitFullscreenOnly => {
                    is_fullscreen.then_some(InputAction::Single(Command::ExitFullscreen))
                }
                EscAction::ExitFullscreenThenApp => Some(InputAction::Single(if is_fullscreen {
                    Command::ExitFullscreen
                } else {
                    Command::CloseApp
                })),
            };
        }

        if let Some(action) = lookup_binding(SHARED_BINDINGS, key, control, alt, shift) {
            return Some(action);
        }

        let profile_table = match self.profile {
            InputProfile::BandiViewDefault => BANDIVIEW_BINDINGS,
            InputProfile::ClassicZoom => CLASSIC_ZOOM_BINDINGS,
        };
        lookup_binding(profile_table, key, control, alt, shift)
    }

    /// Map UI-level shortcuts (modals, OS shell helpers, and `Alt+0`) into a [`UiAction`].
    pub fn map_ui_action(
        &self,
        key: &str,
        control: bool,
        alt: bool,
        shift: bool,
    ) -> Option<UiAction> {
        if !control && !alt && !shift {
            if key.eq_ignore_ascii_case("enter") {
                return Some(UiAction::OpenModal(UiModalKind::FileNavigator));
            }
            if key.eq_ignore_ascii_case("f1") {
                return Some(UiAction::OpenModal(UiModalKind::About));
            }
            if key.eq_ignore_ascii_case("f2") {
                return Some(UiAction::OpenModal(UiModalKind::Rename));
            }
        }
        if control && !alt && !shift {
            if key.eq_ignore_ascii_case("c") {
                return Some(UiAction::CopyImageToClipboard);
            }
            if key.eq_ignore_ascii_case("v") {
                return Some(UiAction::PasteFromClipboard);
            }
            if key == "," || key.eq_ignore_ascii_case("comma") {
                return Some(UiAction::OpenModal(UiModalKind::Settings));
            }
            if key.eq_ignore_ascii_case("enter") {
                return Some(UiAction::RevealInExplorer);
            }
            if key.eq_ignore_ascii_case("e") {
                return Some(UiAction::OpenExternalEditor);
            }
        }
        if control && alt && !shift && key.eq_ignore_ascii_case("s") {
            return Some(UiAction::SaveVisibleImage);
        }
        if control && !alt && shift && key.eq_ignore_ascii_case("c") {
            return Some(UiAction::CopyImagePathToClipboard);
        }
        if !control && alt && !shift && key.eq_ignore_ascii_case("h") {
            return Some(UiAction::ToggleTopPanel(TopPanelKind::Hdr));
        }
        if !control && alt && !shift && self.profile == InputProfile::BandiViewDefault && key == "0"
        {
            return Some(UiAction::Dispatch(Command::ViewActualSize));
        }
        None
    }

    /// Map a vertical mouse wheel delta and modifier state into a [`Command`].
    pub fn map_wheel(
        &self,
        delta_y: f32,
        control: bool,
        shift: bool,
        cursor_x: f32,
        cursor_y: f32,
    ) -> Option<Command> {
        if !delta_y.is_finite() || delta_y == 0.0 {
            return None;
        }

        match (self.profile, control, shift) {
            (InputProfile::BandiViewDefault, false, false) => Some(if delta_y < 0.0 {
                Command::NavNext
            } else {
                Command::NavPrev
            }),
            (InputProfile::BandiViewDefault, true, false)
            | (InputProfile::ClassicZoom, false | true, false) => Some(Command::ViewZoomAt {
                notches: delta_y,
                cursor_x,
                cursor_y,
            }),
            (InputProfile::BandiViewDefault, false, true) => Some(Command::ViewZoomFine {
                delta_pct: if delta_y > 0.0 { 1 } else { -1 },
                cursor_x,
                cursor_y,
            }),
            _ => None,
        }
    }
}
