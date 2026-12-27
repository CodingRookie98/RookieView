// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.2 maintenance-fix contracts: BL-075 OSD auto-dismiss coordination for the delete and
//! companion-skip paths, and BL-077 viewport-constrained What's New notes scrolling.
//!
//! GPUI windows cannot open in this headless suite, so the wiring assertions pin the exact
//! coordinated calls next to the pure timer and viewport math that drives them.

use rv_ui::dialogs::{
    WHATS_NEW_BODY_MAX_HEIGHT, WHATS_NEW_CHROME_RESERVED, WHATS_NEW_VIEWPORT_MARGIN,
    whats_new_modal_metrics,
};

const SHELL_DELETE: &str = include_str!("../src/shell_delete.rs");
const SHELL_FILE_OPS: &str = include_str!("../src/shell_file_ops.rs");
const SHELL_ACTIONS: &str = include_str!("../src/shell_actions.rs");
const UPDATE_DIALOG: &str = include_str!("../src/dialogs/update.rs");
const DIALOGS_MOD: &str = include_str!("../src/dialogs/mod.rs");
const UI_ACTIONS: &str = include_str!("../src/ui_actions.rs");

/// Slice the brace-balanced code block that starts at `marker`.
fn code_block<'a>(source: &'a str, marker: &str) -> &'a str {
    let start = source
        .find(marker)
        .unwrap_or_else(|| panic!("missing source marker: {marker}"));
    let rest = &source[start..];
    let bytes = rest.as_bytes();
    let mut idx = 0_usize;
    let mut depth = 0_i32;
    let mut started = false;
    while idx < bytes.len() {
        match bytes[idx] {
            b'/' if idx + 1 < bytes.len() && bytes[idx + 1] == b'/' => {
                while idx < bytes.len() && bytes[idx] != b'\n' {
                    idx += 1;
                }
            }
            b'/' if idx + 1 < bytes.len() && bytes[idx + 1] == b'*' => {
                idx += 2;
                while idx + 1 < bytes.len() && !(bytes[idx] == b'*' && bytes[idx + 1] == b'/') {
                    idx += 1;
                }
                idx += 2;
            }
            b'"' => {
                idx += 1;
                while idx < bytes.len() {
                    if bytes[idx] == b'\\' {
                        idx += 2;
                        continue;
                    }
                    if bytes[idx] == b'"' {
                        idx += 1;
                        break;
                    }
                    idx += 1;
                }
            }
            b'\'' => {
                let escaped_char =
                    bytes.get(idx + 1) == Some(&b'\\') && bytes.get(idx + 3) == Some(&b'\'');
                if escaped_char {
                    idx += 4;
                } else if bytes.get(idx + 2) == Some(&b'\'') {
                    idx += 3;
                } else {
                    idx += 1;
                }
            }
            b'{' => {
                depth += 1;
                started = true;
                idx += 1;
            }
            b'}' => {
                depth -= 1;
                idx += 1;
                if started && depth == 0 {
                    return &rest[..idx];
                }
            }
            _ => idx += 1,
        }
    }
    panic!("unbalanced braces for marker: {marker}");
}

fn assert_contains_all(block: &str, name: &str, needles: &[&str]) {
    for needle in needles {
        assert!(
            block.contains(needle),
            "{name} must contain {needle:?}:\n{block}"
        );
    }
}

#[test]
fn bl075_delete_slideshow_stop_refreshes_the_shared_osd_deadline() {
    let follow_up = code_block(SHELL_DELETE, "struct DeleteFollowUp {");
    assert!(
        follow_up.contains("refresh_osd: bool,"),
        "delete outcomes must carry whether SlideshowStop wrote a fresh OSD hint:\n{follow_up}"
    );

    let stop = code_block(SHELL_DELETE, "fn stop_slideshow_for_delete(");
    assert!(
        stop.contains("-> bool"),
        "stop_slideshow_for_delete must report whether Command::SlideshowStop wrote a fresh hint:\n{stop}"
    );
    assert_contains_all(
        stop,
        "stop_slideshow_for_delete",
        &[
            "let was_active = self.session.snapshot().playback.slideshow.active;",
            "self.session.dispatch(Command::SlideshowStop)",
            "was_active",
        ],
    );

    let present = code_block(SHELL_DELETE, "fn present_delete_dialog(");
    assert_contains_all(
        present,
        "present_delete_dialog",
        &[
            "let refresh_osd = self.stop_slideshow_for_delete();",
            "notify: true,",
            "refresh_osd,",
        ],
    );
    let prepare = code_block(SHELL_DELETE, "fn prepare_for_delete(");
    assert_contains_all(
        prepare,
        "prepare_for_delete",
        &[
            "let refresh_osd = self.stop_slideshow_for_delete();",
            "refresh_osd",
        ],
    );
    let execute = code_block(SHELL_DELETE, "fn execute_delete(");
    assert_contains_all(
        execute,
        "execute_delete",
        &[
            "let refresh_osd = self.prepare_for_delete(&path);",
            "notify: true,",
        ],
    );
    assert!(
        execute.matches("refresh_osd,").count() >= 4,
        "every execute_delete outcome must carry the OSD refresh flag:\n{execute}"
    );

    let finish = code_block(SHELL_DELETE, "fn finish_delete_follow_up(");
    assert_contains_all(
        finish,
        "finish_delete_follow_up",
        &[
            "if follow_up.refresh_osd {",
            "self.refresh_osd_dismiss(cx);",
        ],
    );
    assert!(
        finish
            .find("if follow_up.refresh_osd {")
            .expect("refresh guard")
            < finish.find("match follow_up.post").expect("follow-up post"),
        "the refreshed OSD deadline must be armed before post-delete navigation runs:\n{finish}"
    );

    // refresh_osd_dismiss is the single authority that bumps the generation and reschedules.
    let refresh = code_block(SHELL_ACTIONS, "pub(super) fn refresh_osd_dismiss(");
    assert_contains_all(
        refresh,
        "refresh_osd_dismiss",
        &[
            "arm_osd_dismiss(&mut self.osd_generation, &mut self.osd_dismiss_armed)",
            "self.spawn_osd_dismiss_task(generation, cx);",
        ],
    );
}

#[test]
fn bl075_companion_skip_hint_clears_cancel_the_old_osd_timer() {
    let mut clears = 0_usize;
    for (index, _) in SHELL_FILE_OPS.match_indices("clear_osd_hint()") {
        clears += 1;
        let tail = &SHELL_FILE_OPS[index..SHELL_FILE_OPS.len().min(index + 160)];
        assert!(
            tail.contains("sync_osd_dismiss(cx)"),
            "every direct clear_osd_hint() in shell_file_ops must immediately reconcile the OSD timer:\n{tail}"
        );
    }
    assert_eq!(
        clears, 2,
        "BL-075 covers both companion-skip hint clears: async copy completion and move completion"
    );
    assert!(
        SHELL_FILE_OPS.contains("view.session.clear_osd_hint();")
            && SHELL_FILE_OPS.contains("view.sync_osd_dismiss(cx);"),
        "the async copy companion-skip branch must clear and reconcile through the copied view"
    );
    assert!(
        SHELL_FILE_OPS.contains("self.session.clear_osd_hint();")
            && SHELL_FILE_OPS.contains("self.sync_osd_dismiss(cx);"),
        "the move companion-skip branch must clear and reconcile through the shell"
    );
    let copy = code_block(SHELL_FILE_OPS, "pub(super) fn copy_file_to_dest_dir(");
    assert!(
        copy.contains("if !companions.is_empty() {"),
        "only copy results with skipped companions clear the OSD hint:\n{copy}"
    );
    let finish_move = code_block(SHELL_FILE_OPS, "fn finish_move_to_dest_dir(");
    let move_clear_at = finish_move
        .find("self.session.clear_osd_hint();")
        .expect("move companion-skip hint clear");
    let after_move_clear = &finish_move[move_clear_at..];
    assert!(
        after_move_clear[..after_move_clear.len().min(160)].contains("self.sync_osd_dismiss(cx);"),
        "the move companion-skip clear must be followed by its timer reconciliation:\n{finish_move}"
    );

    // sync_osd_dismiss cancels the pending task and invalidates its generation when the hint is gone.
    let sync = code_block(SHELL_ACTIONS, "pub(super) fn sync_osd_dismiss(");
    assert_contains_all(
        sync,
        "sync_osd_dismiss",
        &[
            "observe_osd_hint(",
            "OsdDismissTransition::Cancel => {",
            "self.osd_dismiss_task = None;",
        ],
    );
    assert!(
        UI_ACTIONS.contains("(false, true) => {") && UI_ACTIONS.contains("*armed = false;"),
        "the pure OSD transition must disarm and bump the generation when the hint is cleared"
    );
}

#[test]
fn bl077_whats_new_metrics_keep_the_card_and_notes_body_inside_the_viewport() {
    for (view_w, view_h) in [
        (1920.0_f32, 1080.0_f32),
        (1804.0, 1202.0),
        (1203.0, 801.0),
        (1024.0, 600.0),
        (800.0, 480.0),
        (640.0, 360.0),
        (480.0, 320.0),
        (480.0, 240.0),
    ] {
        let metrics = whats_new_modal_metrics(view_w, view_h);
        assert!(
            metrics.width >= 360.0 && metrics.width <= 520.0,
            "card width stays in the existing clamp range: {metrics:?}"
        );
        assert!(metrics.width <= view_w - 32.0);
        assert!(
            metrics.max_card_height <= view_h - WHATS_NEW_VIEWPORT_MARGIN + 0.01,
            "card at {view_w}x{view_h} must fit inside the viewport margin: {metrics:?}"
        );
        assert!(metrics.max_body_height >= 0.0);
        assert!(
            metrics.max_body_height <= WHATS_NEW_BODY_MAX_HEIGHT,
            "notes body must stay within its preferred ceiling: {metrics:?}"
        );
        assert!(
            metrics.max_body_height + WHATS_NEW_CHROME_RESERVED <= metrics.max_card_height + 0.01,
            "pinned chrome plus the scrolling notes body must fit in the card: {metrics:?}"
        );
    }

    // 1804x1202 physical at 150% DPI is about 1203x801 logical pixels: the v0.3.1 CUA repro.
    let at_150_percent = whats_new_modal_metrics(1203.0, 801.0);
    assert_eq!(at_150_percent.max_body_height, WHATS_NEW_BODY_MAX_HEIGHT);
    assert_eq!(
        at_150_percent.max_card_height,
        801.0 - WHATS_NEW_VIEWPORT_MARGIN
    );
    assert!(
        at_150_percent.max_body_height + WHATS_NEW_CHROME_RESERVED < 801.0,
        "nine-plus wrapped notes scroll inside the card instead of pushing chrome off screen"
    );

    let short = whats_new_modal_metrics(800.0, 480.0);
    assert_eq!(
        short.max_body_height,
        480.0 - WHATS_NEW_VIEWPORT_MARGIN - WHATS_NEW_CHROME_RESERVED
    );
    assert!(short.max_body_height > 0.0);
    assert!(short.max_body_height < WHATS_NEW_BODY_MAX_HEIGHT);

    let tall = whats_new_modal_metrics(1920.0, 1080.0);
    assert_eq!(tall.width, 520.0);
    assert_eq!(tall.max_body_height, WHATS_NEW_BODY_MAX_HEIGHT);
    assert!(tall.max_card_height > WHATS_NEW_CHROME_RESERVED + WHATS_NEW_BODY_MAX_HEIGHT);

    let fallback = whats_new_modal_metrics(f32::NAN, f32::INFINITY);
    assert_eq!(fallback.width, 520.0);
    assert_eq!(fallback.max_body_height, WHATS_NEW_BODY_MAX_HEIGHT);
    assert_eq!(
        fallback.max_card_height,
        WHATS_NEW_CHROME_RESERVED + WHATS_NEW_BODY_MAX_HEIGHT
    );

    let tiny = whats_new_modal_metrics(480.0, 180.0);
    assert_eq!(tiny.max_card_height, 180.0 - WHATS_NEW_VIEWPORT_MARGIN);
    assert_eq!(tiny.max_body_height, 0.0);
    assert!(tiny.max_body_height <= tiny.max_card_height);

    let mut previous_body = 0.0_f32;
    for height in [180.0_f32, 240.0, 320.0, 360.0, 480.0, 600.0, 800.0, 1200.0] {
        let body = whats_new_modal_metrics(1000.0, height).max_body_height;
        assert!(
            body >= previous_body,
            "the notes-body cap must not shrink as the viewport grows"
        );
        previous_body = body;
    }
}

#[test]
fn bl077_whats_new_scrolls_only_the_notes_region_between_pinned_chrome() {
    let notes_body = code_block(UPDATE_DIALOG, "fn render_whats_new_notes_body(");
    assert_contains_all(
        notes_body,
        "render_whats_new_notes_body",
        &[
            ".id(\"rv-whats-new-notes\")",
            ".min_h_0()",
            ".max_h(px(max_body_height))",
            ".overflow_y_scroll()",
            ".child(render_notes_block(notes, tr, palette))",
        ],
    );
    for chrome in [
        "rv-whats-new-ack",
        "rv-whats-new-changelog",
        "rv-whats-new-close-x",
        "modal_frame::title_bar",
        "whats-new-subtitle",
    ] {
        assert!(
            !notes_body.contains(chrome),
            "the scrolling notes region must not own pinned chrome {chrome}"
        );
    }

    let view = code_block(
        UPDATE_DIALOG,
        "fn render_whats_new_view<C: DialogActionHost>(",
    );
    assert_contains_all(
        view,
        "render_whats_new_view",
        &[
            "view_h: f32",
            "let metrics = whats_new_modal_metrics(view_w, view_h);",
            "render_whats_new_notes_body(notes, metrics.max_body_height, tr, palette)",
            ".max_h(px(metrics.max_card_height))",
            ".overflow_hidden()",
            "modal_frame::title_bar(",
            "rv-whats-new-ack",
            "rv-whats-new-changelog",
            "backdrop(\"rv-whats-new-backdrop\", palette, actions, card)",
        ],
    );
    assert!(
        view.matches(".flex_shrink_0()").count() >= 2,
        "subtitle and footer must not shrink when the notes body reaches its cap:\n{view}"
    );
    let card = &view[view
        .find("let card = card(\"rv-whats-new-modal\", metrics.width, palette)")
        .expect("What's New card builder")..];
    let title_at = card
        .find("modal_frame::title_bar(")
        .expect("pinned title bar");
    let body_at = card.find(".child(body)").expect("scrolling notes body");
    let footer_at = card.find(".child(footer)").expect("pinned footer");
    assert!(
        title_at < body_at && body_at < footer_at,
        "title bar and footer buttons stay outside the scrolling notes body:\n{card}"
    );

    let modal = code_block(
        UPDATE_DIALOG,
        "pub fn render_whats_new_modal<C: DialogActionHost>(",
    );
    assert_contains_all(
        modal,
        "render_whats_new_modal",
        &[
            "view_h: f32",
            "render_whats_new_view(ui, view_w, view_h, tr, palette, &actions)",
        ],
    );
    let dispatch_at = DIALOGS_MOD
        .find("UiModalKind::WhatsNew =>")
        .expect("What's New modal dispatch arm");
    let dispatch = &DIALOGS_MOD[dispatch_at..DIALOGS_MOD.len().min(dispatch_at + 220)];
    assert!(
        dispatch.contains("render_whats_new_modal(")
            && dispatch.contains("view_w")
            && dispatch.contains("view_h"),
        "the shell modal dispatcher must forward the viewport height into What's New:\n{dispatch}"
    );
}
