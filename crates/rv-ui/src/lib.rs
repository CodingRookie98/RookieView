// SPDX-License-Identifier: GPL-3.0-only
//! rv-ui — GPUI adapter layer isolating GPUI 0.3.0 from core domain logic.

pub mod chrome;
pub mod dialogs;
pub mod i18n;
pub mod icons;
pub mod input;
pub mod modes;
pub mod presenter;
pub mod shell;
pub mod theme;
pub mod title;
pub mod ui_actions;
pub mod viewport_lite;

pub use input::{InputAction, InputRouter};
pub use presenter::{
    GpuiFramePresenter, SurfaceFrame, SurfaceRenderRequest, ViewportSurfaceProvider,
    bgra8_to_render_image, physical_viewport_size,
};
pub use rv_core::{ImageTransform, MAX_ZOOM, MIN_ZOOM, ViewMode, ViewportState, WHEEL_ZOOM_STEP};
pub use shell::{
    NoopTelemetry, OpenLogsDirFn, PersistBookmarksFn, PersistConfigFn, PixelTransformFn,
    PrefetchedDecode, SetAlwaysOnTopFn, ShellConfig, ShellTelemetry, ToggleMaximizeFn,
    UpdateCheckerFn, ViewerShell, open_directory_in_os,
};
pub use title::{format_window_title, format_window_title_localized};
pub use ui_actions::{FileNavViewMode, ShellUiState, TopPanelKind, UiAction, UiModalKind};
pub use viewport_lite::{RenderImageCache, build_render_image, rgba_to_bgra_in_place};
