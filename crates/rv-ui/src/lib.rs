// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]
//! rv-ui — GPUI adapter layer isolating GPUI 0.3.0 from core domain logic.

pub mod archive_flow;
pub mod capture;
mod capture_primary;
pub mod chrome;
pub mod clipboard_flow;
pub mod delete_flow;
pub mod dialogs;
pub mod error_format;
pub mod i18n;
pub mod icons;
pub mod input;
pub mod modes;
pub mod presenter;
pub mod rename_flow;
pub mod shell;
pub mod theme;
pub mod title;
pub mod ui_actions;
pub mod viewport_lite;
pub(crate) mod widgets;

pub use chrome::{
    scrubber_fill_fraction, scrubber_hit_test, scrubber_index_from_x, scrubber_jump_needed,
    top_banner_exif_clearance, update_notice_exif_clearance, update_notice_reserved_height,
    update_notice_visible, whats_new_banner_visible,
};
pub use delete_flow::{
    DeleteDialog, DeleteOutcome, DeletePlan, DeleteTarget, classify_delete_result,
    plan_delete_command, plan_delete_target,
};
pub use input::{InputAction, InputRouter};
pub use presenter::{
    GpuiFramePresenter, SurfaceFrame, SurfaceRenderRequest, ViewportSurfaceProvider,
    bgra8_to_render_image, physical_viewport_size,
};
pub use rv_core::{ImageTransform, MAX_ZOOM, MIN_ZOOM, ViewMode, ViewportState, WHEEL_ZOOM_STEP};
pub use shell::{
    ArchiveServicePort, ExternalToolStatus, HostPlatform, MediaPipelinePorts, MoveFileFailure,
    NoopHostPlatform, NoopTelemetry, PixelTransformFn, PrefetchedDecode, ShellConfig,
    ShellTelemetry, UpdateService, ViewerShell, WhatsNewConfig, open_map_url,
};
pub use title::{format_window_title, format_window_title_localized};
pub use ui_actions::{FileNavViewMode, ShellUiState, TopPanelKind, UiAction, UiModalKind};
pub use viewport_lite::{RenderImageCache, build_render_image, rgba_to_bgra_in_place};
