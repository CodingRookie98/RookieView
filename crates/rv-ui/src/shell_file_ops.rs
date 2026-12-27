// SPDX-License-Identifier: GPL-3.0-only
//! Sibling-folder, copy/move/finally-refresh, and scrubber drag orchestration for
//! [`ViewerShell`], extracted from `shell_actions.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fluent_bundle::FluentValue;
use gpui::{AsyncApp, Context, MouseDownEvent, MouseMoveEvent, WeakEntity, Window};
use rv_core::Command;

use super::{MoveFileFailure, ViewerShell};
use crate::chrome::{
    SCRUBBER_SIDE_MARGIN, scrubber_hit_test, scrubber_index_from_x, scrubber_jump_needed,
};
use crate::dialogs::group_labels::companions_with_fallback;

fn companion_file_names(companions: &[PathBuf]) -> String {
    companions
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Pick the post-move selection from the pre-move ordered list.
///
/// `files` and `current_index` come from the session snapshot before the move, so the order
/// already reflects the active sort order (for example `NameDesc` or `TakenDesc`). The moved
/// path is removed and the slot at `current_index` (clamped to the remaining length) selects
/// the adjacent image. Returns `None` when no image remains.
fn neighbor_after_move(files: &[PathBuf], current_index: usize, moved: &Path) -> Option<PathBuf> {
    let remaining: Vec<PathBuf> = files
        .iter()
        .filter(|path| path.as_path() != moved)
        .cloned()
        .collect();
    if remaining.is_empty() {
        return None;
    }
    let next_index = current_index.min(remaining.len() - 1);
    remaining.get(next_index).cloned()
}

/// Accept a background file-operation completion only while its generation is still current
/// and the user has not navigated away from the directory or image the request started on.
fn accept_file_op_completion(
    generation: u64,
    current_generation: u64,
    origin_dir: Option<&Path>,
    current_dir: Option<&Path>,
    origin_path: Option<&Path>,
    current_path: Option<&Path>,
) -> bool {
    generation == current_generation && origin_dir == current_dir && origin_path == current_path
}

fn current_directory(path: Option<&Path>) -> Option<&Path> {
    path.and_then(Path::parent)
}

struct MoveRequest {
    src: PathBuf,
    dest_dir: PathBuf,
    prev_index: usize,
    ordered_files: Vec<PathBuf>,
    companions: Vec<PathBuf>,
    generation: u64,
    origin_dir: Option<PathBuf>,
    origin_path: Option<PathBuf>,
}

impl ViewerShell {
    pub(super) fn open_sibling_folder_in_session(
        &mut self,
        next: bool,
        _window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf)
        else {
            return;
        };
        let missing_message = if next {
            self.translator.t("osd-no-next-folder")
        } else {
            self.translator.t("osd-no-prev-folder")
        };
        let host = Arc::clone(&self.host);
        self.file_op_generation = self.file_op_generation.wrapping_add(1);
        let generation = self.file_op_generation;
        let origin_dir = current_directory(Some(&current)).map(Path::to_path_buf);
        let origin_path = Some(current.clone());
        let scan_path = current;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let target_dir = cx
                .background_executor()
                .spawn(async move { host.find_sibling_folder(&scan_path, next) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.finish_sibling_folder_scan(
                    generation,
                    origin_dir,
                    origin_path,
                    target_dir,
                    missing_message,
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "sibling scan completion forwards generation, origin dir/path, result, toast, window and context"
    )]
    fn finish_sibling_folder_scan(
        &mut self,
        generation: u64,
        origin_dir: Option<PathBuf>,
        origin_path: Option<PathBuf>,
        target_dir: Option<PathBuf>,
        missing_message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_path = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf);
        let current_dir = current_directory(current_path.as_deref()).map(Path::to_path_buf);
        if !accept_file_op_completion(
            generation,
            self.file_op_generation,
            origin_dir.as_deref(),
            current_dir.as_deref(),
            origin_path.as_deref(),
            current_path.as_deref(),
        ) {
            return;
        }
        match target_dir {
            Some(target_dir) => self.open_selected_path(target_dir, Some(window), cx),
            None => self.show_ui_toast(missing_message, cx),
        }
    }

    pub(super) fn copy_file_to_dest_dir(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        cx: &mut Context<Self>,
    ) {
        if src.file_name().is_none() {
            return;
        }
        let companions = companions_with_fallback(
            &self.ui_state.paired_index,
            src,
            self.session.snapshot().config.group_paired_files,
        );
        let folder_name = dest_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| dest_dir.display().to_string());
        let names = companion_file_names(&companions);
        let host = Arc::clone(&self.host);
        let src = src.to_path_buf();
        let dest_dir = dest_dir.to_path_buf();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move { host.copy_file(&src, &dest_dir) })
                .await;
            let _ = this.update(cx, |view, cx| match result {
                Ok(_) => {
                    if !companions.is_empty() {
                        // A direct hint clear must also cancel the armed auto-dismiss deadline.
                        view.session.clear_osd_hint();
                        view.sync_osd_dismiss(cx);
                        let msg = view.translator.t_args(
                            "osd-copied-with-companions-skipped",
                            &[
                                ("name", FluentValue::from(folder_name)),
                                ("names", FluentValue::from(names)),
                            ],
                        );
                        view.show_ui_toast(msg, cx);
                    }
                }
                Err(err) => {
                    let msg = view.translator.t_args(
                        "error-copy-failed",
                        &[("error", FluentValue::from(err.to_string()))],
                    );
                    view.show_ui_toast(msg, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn move_file_to_dest_dir(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        _window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let (prev_index, ordered_files, grouped) = {
            let snap = self.session.snapshot();
            (
                snap.document.current_index.unwrap_or(0),
                snap.document.files.to_vec(),
                snap.config.group_paired_files,
            )
        };
        let companions = companions_with_fallback(&self.ui_state.paired_index, src, grouped);
        self.file_op_generation = self.file_op_generation.wrapping_add(1);
        let origin_path = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf);
        let origin_dir = current_directory(origin_path.as_deref()).map(Path::to_path_buf);
        let request = MoveRequest {
            src: src.to_path_buf(),
            dest_dir: dest_dir.to_path_buf(),
            prev_index,
            ordered_files,
            companions,
            generation: self.file_op_generation,
            origin_dir,
            origin_path,
        };
        let host = Arc::clone(&self.host);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let src_for_op = request.src.clone();
            let dest_for_op = request.dest_dir.clone();
            let result = cx
                .background_executor()
                .spawn(async move { host.move_file(&src_for_op, &dest_for_op) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.finish_move_to_dest_dir(request, result, window, cx);
            });
        })
        .detach();
    }

    fn finish_move_to_dest_dir(
        &mut self,
        request: MoveRequest,
        result: Result<PathBuf, MoveFileFailure>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_path = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf);
        let current_dir = current_directory(current_path.as_deref()).map(Path::to_path_buf);
        if !accept_file_op_completion(
            request.generation,
            self.file_op_generation,
            request.origin_dir.as_deref(),
            current_dir.as_deref(),
            request.origin_path.as_deref(),
            current_path.as_deref(),
        ) {
            return;
        }
        match result {
            Ok(_) => {
                let source_dir = request
                    .src
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
                self.refresh_after_move(
                    &source_dir,
                    &request.ordered_files,
                    request.prev_index,
                    &request.src,
                    Some(window),
                    cx,
                );
                self.invalidate_paired_index(cx);
                let folder_name = request
                    .dest_dir
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| request.dest_dir.display().to_string());
                let msg = if request.companions.is_empty() {
                    self.translator.t_args(
                        "osd-moved-to-folder",
                        &[("name", FluentValue::from(folder_name))],
                    )
                } else {
                    // A direct hint clear must also cancel the armed auto-dismiss deadline.
                    self.session.clear_osd_hint();
                    self.sync_osd_dismiss(cx);
                    let names = companion_file_names(&request.companions);
                    self.translator.t_args(
                        "osd-moved-with-companions-skipped",
                        &[
                            ("name", FluentValue::from(folder_name)),
                            ("names", FluentValue::from(names)),
                        ],
                    )
                };
                self.show_ui_toast(msg, cx);
            }
            Err(MoveFileFailure::TargetExists(_)) => {
                let msg = self.translator.t("error-move-exists");
                self.show_ui_toast(msg, cx);
            }
            Err(MoveFileFailure::Failed(err)) => {
                let msg = self
                    .translator
                    .t_args("error-move-failed", &[("error", FluentValue::from(err))]);
                self.show_ui_toast(msg, cx);
            }
        }
    }

    pub(super) fn refresh_after_move(
        &mut self,
        source_dir: &Path,
        ordered_files: &[PathBuf],
        prev_index: usize,
        moved_src: &Path,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        match neighbor_after_move(ordered_files, prev_index, moved_src) {
            Some(next_path) => self.open_selected_path(next_path, window, cx),
            None => self.open_selected_path(source_dir.to_path_buf(), window, cx),
        }
    }

    pub(super) fn try_begin_scrubber_drag(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (view_w, view_h) = window_view_dims(window);
        let (len, current_index, bar_visible) = {
            let snap = self.session.snapshot();
            (
                snap.document.files.len(),
                snap.document.current_index,
                self.ui_state
                    .is_bottom_bar_visible(&snap, window.is_fullscreen()),
            )
        };
        let x = event.position.x.as_f32();
        let y = event.position.y.as_f32();
        if len <= 1 || !bar_visible || !scrubber_hit_test(x, y, view_w, view_h) {
            return false;
        }
        let track_width = (view_w - 2.0 * SCRUBBER_SIDE_MARGIN).max(0.0);
        let Some(target) = scrubber_index_from_x(x, SCRUBBER_SIDE_MARGIN, track_width, len) else {
            return true;
        };
        self.reset_drag();
        self.ui_state.scrubber_dragging = true;
        self.ui_state.scrubber_last_index = current_index;
        self.drive_scrubber_to(target, window, cx);
        cx.notify();
        true
    }

    pub(super) fn update_scrubber_drag(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.ui_state.scrubber_dragging {
            return false;
        }
        let len = self.session.snapshot().document.files.len();
        if len <= 1 {
            return self.finish_scrubber_drag(cx);
        }
        let (view_w, _) = window_view_dims(window);
        let track_width = (view_w - 2.0 * SCRUBBER_SIDE_MARGIN).max(0.0);
        let x = event.position.x.as_f32();
        if let Some(target) = scrubber_index_from_x(x, SCRUBBER_SIDE_MARGIN, track_width, len) {
            self.drive_scrubber_to(target, window, cx);
        }
        true
    }

    pub(super) fn finish_scrubber_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.ui_state.scrubber_dragging {
            return false;
        }
        self.ui_state.scrubber_dragging = false;
        self.ui_state.scrubber_last_index = None;
        self.reset_drag();
        cx.notify();
        true
    }

    fn drive_scrubber_to(&mut self, target: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = scrubber_jump_needed(self.ui_state.scrubber_last_index, target) else {
            return;
        };
        let len = self.session.snapshot().document.files.len();
        if target >= len {
            return;
        }
        self.ui_state.scrubber_last_index = Some(target);
        self.dispatch_command(Command::NavJump(target), window, cx);
    }
}

fn window_view_dims(window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    let width = viewport.width.as_f32();
    let height = viewport.height.as_f32();
    (
        if width.is_finite() && width > 0.0 {
            width
        } else {
            1200.0
        },
        if height.is_finite() && height > 0.0 {
            height
        } else {
            800.0
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbor_after_move_uses_sorted_order_and_clamps_index() {
        let c = PathBuf::from("c.png");
        let b = PathBuf::from("b.png");
        let a = PathBuf::from("a.png");
        let name_desc = vec![c.clone(), b.clone(), a.clone()];
        assert_eq!(neighbor_after_move(&name_desc, 0, &c), Some(b.clone()));
        assert_eq!(neighbor_after_move(&name_desc, 2, &a), Some(b.clone()));
        assert_eq!(neighbor_after_move(&name_desc, 99, &b), Some(a));
        assert_eq!(neighbor_after_move(std::slice::from_ref(&c), 0, &c), None);
        assert_eq!(neighbor_after_move(&[], 0, &c), None);
    }

    #[test]
    fn neighbor_after_move_returns_successor_when_current_is_not_moved() {
        let files = vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
            PathBuf::from("c.png"),
        ];
        assert_eq!(
            neighbor_after_move(&files, 1, Path::new("other.png")),
            Some(PathBuf::from("b.png"))
        );
    }

    #[test]
    fn neighbor_after_move_handles_dual_primary_and_last_image_empty_fallback() {
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        let c = PathBuf::from("c.png");
        let d = PathBuf::from("d.png");
        // Dual spread [a, b]: deleting primary a refills from b, without skipping it.
        let files = vec![a.clone(), b.clone(), c, d];
        assert_eq!(neighbor_after_move(&files, 0, &a), Some(b.clone()));
        // After the final remaining image is deleted there is no neighbor; the shell rescans
        // the folder and lands on the empty screen instead.
        assert_eq!(neighbor_after_move(std::slice::from_ref(&a), 0, &a), None);
        assert_eq!(neighbor_after_move(std::slice::from_ref(&b), 99, &b), None);
    }

    #[test]
    fn neighbor_after_move_uses_request_time_index_not_a_later_slideshow_index() {
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        let c = PathBuf::from("c.png");
        let requested = vec![a.clone(), b.clone(), c.clone()];
        assert_eq!(neighbor_after_move(&requested, 0, &a), Some(b));
        // Re-reading the index after a slideshow advanced to b would skip b and select c.
        assert_eq!(neighbor_after_move(&requested, 1, &a), Some(c));
    }

    #[test]
    fn stale_file_op_generation_is_rejected() {
        let album = Path::new("/album");
        let image = Path::new("/album/a.png");
        assert!(!accept_file_op_completion(
            1,
            2,
            Some(album),
            Some(album),
            Some(image),
            Some(image)
        ));
        assert!(accept_file_op_completion(
            2,
            2,
            Some(album),
            Some(album),
            Some(image),
            Some(image)
        ));
    }

    #[test]
    fn file_op_completion_is_ignored_after_user_manually_switches_directory() {
        let origin = Path::new("/album");
        let other = Path::new("/album/b");
        let image = Path::new("/album/a.png");
        assert!(
            !accept_file_op_completion(3, 3, Some(origin), Some(other), Some(image), Some(image)),
            "a move/sibling result from the old directory must not yank the user back"
        );
        assert!(
            accept_file_op_completion(3, 3, Some(origin), Some(origin), Some(image), Some(image)),
            "the same directory and generation accepts the result"
        );
    }

    #[test]
    fn file_op_completion_is_ignored_after_same_directory_navigation() {
        let album = Path::new("/album");
        let origin = Path::new("/album/a.png");
        let current = Path::new("/album/c.png");
        assert!(
            !accept_file_op_completion(4, 4, Some(album), Some(album), Some(origin), Some(current)),
            "a same-directory navigation must not be overridden by a stale move completion"
        );
        assert!(
            accept_file_op_completion(4, 4, Some(album), Some(album), Some(origin), Some(origin)),
            "the still-current image accepts the completion"
        );
    }
}
