// SPDX-License-Identifier: GPL-3.0-only
//! Platform-specific path resolution and OS integration boundaries.

pub mod archive_platform;
pub mod clipboard;
pub mod console;
pub mod delete;
pub mod display_hdr;
pub mod display_icc;
pub mod hdr_presenter;
pub mod natural_sort;
pub mod paths;
pub mod raw_host;
pub mod shell_ops;
pub mod wic_heif;

pub use archive_platform::{ProcessJobGuard, discover_registry_archive_tools};
pub use clipboard::{
    ClipboardError, ClipboardTool, copy_image_to_clipboard, resolve_linux_clipboard_tool,
};
pub use natural_sort::PlatformNaturalComparator;
pub use paths::resolve_app_paths;
pub use shell_ops::{
    ExternalEditorError, MoveFileError, RenameFileError, copy_file_exclusive, copy_file_to_dir,
    find_sibling_image_folder, launch_external_editor, move_file_without_overwrite,
    open_directory_in_os, open_external_target, remove_readonly_tolerant, rename_file,
    reveal_in_file_manager,
};
