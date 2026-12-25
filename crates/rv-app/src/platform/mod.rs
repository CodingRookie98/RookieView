// SPDX-License-Identifier: GPL-3.0-only
//! Platform-specific path resolution and OS integration boundaries.

pub mod console;
pub mod delete;
pub mod display_icc;
pub mod paths;
pub mod raw_host;
pub mod shell_ops;
pub mod wic_heif;

pub use paths::resolve_app_paths;
pub use shell_ops::{
    MoveFileError, copy_file_exclusive, copy_file_to_dir, find_sibling_image_folder,
    move_file_without_overwrite, open_directory_in_os, open_external_target,
    remove_readonly_tolerant, reveal_in_file_manager,
};
