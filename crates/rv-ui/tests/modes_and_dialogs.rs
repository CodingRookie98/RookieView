// SPDX-License-Identifier: GPL-3.0-only
//! Unit/integration tests for `rv_ui::modes` and `rv_ui::dialogs` pure helpers.

use std::path::{Path, PathBuf};

use rv_core::{AnimationState, BookmarkEntry, ReadingMode, SlideshowState, SortOrder};
use rv_ui::dialogs::{
    FILE_NAV_WINDOW_LIST_SIZE, MAX_PHOTO_FOLDER_SLOTS, SortColumn, bookmark_display_name,
    compute_file_nav_window, format_file_nav_item_label, format_photo_folder_name,
    is_sort_column_active, next_sort_order_for_column, photo_folder_slot_number,
    valid_photo_folder_slots,
};
use rv_ui::modes::{
    animation_frame_label, animation_progress_ratio, cover_separate_enabled,
    dual_mode_preserving_cover, format_slideshow_badge_text, format_spread_indicator,
    is_dual_reading_mode, reading_mode_label, should_show_animation_bar,
};

#[test]
fn animation_bar_visibility_and_progress() {
    let static_img = AnimationState::default();
    assert!(!should_show_animation_bar(&static_img));
    assert_eq!(animation_progress_ratio(&static_img), 0.0);
    assert_eq!(animation_frame_label(&static_img), "0/0");

    let one_frame = AnimationState {
        is_animated: true,
        playing: false,
        current_frame: 0,
        frame_count: 1,
        delay_ms: 100,
        generation: 1,
    };
    assert!(!should_show_animation_bar(&one_frame));

    let six_frames_mid = AnimationState {
        is_animated: true,
        playing: true,
        current_frame: 2,
        frame_count: 6,
        delay_ms: 100,
        generation: 2,
    };
    assert!(should_show_animation_bar(&six_frames_mid));
    assert_eq!(animation_frame_label(&six_frames_mid), "3/6");
    assert!((animation_progress_ratio(&six_frames_mid) - 0.5).abs() < 1e-6);

    let clamped_last = AnimationState {
        is_animated: true,
        playing: false,
        current_frame: 99,
        frame_count: 6,
        delay_ms: 100,
        generation: 3,
    };
    assert_eq!(animation_frame_label(&clamped_last), "6/6");
    assert!((animation_progress_ratio(&clamped_last) - 1.0).abs() < 1e-6);
}

#[test]
fn slideshow_badge_text_formatting() {
    let inactive = SlideshowState {
        active: false,
        interval_secs: 3,
        generation: 0,
        ..SlideshowState::default()
    };
    assert_eq!(format_slideshow_badge_text(&inactive), None);

    let active = SlideshowState {
        active: true,
        interval_secs: 5,
        generation: 4,
        ..SlideshowState::default()
    };
    assert_eq!(
        format_slideshow_badge_text(&active),
        Some("Slideshow: 5s".to_owned())
    );

    let out_of_range = SlideshowState {
        active: true,
        interval_secs: 0,
        generation: 5,
        ..SlideshowState::default()
    };
    assert_eq!(
        format_slideshow_badge_text(&out_of_range),
        Some("Slideshow: 1s".to_owned())
    );
}

#[test]
fn reading_mode_labels_cover_preservation_and_spread_indicator() {
    assert_eq!(reading_mode_label(ReadingMode::Single), "Single");
    assert_eq!(
        reading_mode_label(ReadingMode::DualLtr {
            cover_separate: false
        }),
        "Dual L→R"
    );
    assert_eq!(
        reading_mode_label(ReadingMode::DualRtl {
            cover_separate: true
        }),
        "Dual R→L"
    );

    assert!(!is_dual_reading_mode(ReadingMode::Single));
    assert!(is_dual_reading_mode(ReadingMode::DualLtr {
        cover_separate: false
    }));
    assert!(is_dual_reading_mode(ReadingMode::DualRtl {
        cover_separate: true
    }));

    assert!(!cover_separate_enabled(ReadingMode::Single));
    assert!(cover_separate_enabled(ReadingMode::DualRtl {
        cover_separate: true
    }));

    let switched_to_rtl = dual_mode_preserving_cover(
        ReadingMode::DualLtr {
            cover_separate: true,
        },
        true,
    );
    assert_eq!(
        switched_to_rtl,
        ReadingMode::DualRtl {
            cover_separate: true
        }
    );

    let switched_from_single = dual_mode_preserving_cover(ReadingMode::Single, false);
    assert_eq!(
        switched_from_single,
        ReadingMode::DualLtr {
            cover_separate: false
        }
    );

    assert_eq!(
        format_spread_indicator(Some((2, 5))),
        "Spread [2/5]".to_owned()
    );
    assert_eq!(format_spread_indicator(None), "Spread [—]".to_owned());
}

#[test]
fn file_navigator_window_slicing_for_large_directories() {
    assert_eq!(compute_file_nav_window(0, 0, 40), 0..0);
    assert_eq!(compute_file_nav_window(12, 5, 40), 0..12);
    assert_eq!(compute_file_nav_window(500, 0, 40), 0..40);
    assert_eq!(compute_file_nav_window(500, 10, 40), 0..40);

    let mid = compute_file_nav_window(500, 250, FILE_NAV_WINDOW_LIST_SIZE);
    assert_eq!(mid.len(), FILE_NAV_WINDOW_LIST_SIZE);
    assert!(mid.contains(&250));
    assert_eq!(mid, 230..270);

    let end = compute_file_nav_window(500, 495, 40);
    assert_eq!(end, 460..500);
    assert!(end.contains(&495));

    let overflow_sel = compute_file_nav_window(500, 9999, 40);
    assert_eq!(overflow_sel, 460..500);
}

#[test]
fn file_navigator_sort_columns_and_item_labels() {
    assert_eq!(
        next_sort_order_for_column(SortOrder::NameAsc, SortColumn::Name),
        SortOrder::NameDesc
    );
    assert_eq!(
        next_sort_order_for_column(SortOrder::NameDesc, SortColumn::Name),
        SortOrder::NameAsc
    );
    assert_eq!(
        next_sort_order_for_column(SortOrder::NameAsc, SortColumn::Date),
        SortOrder::ModifiedDesc
    );
    assert_eq!(
        next_sort_order_for_column(SortOrder::ModifiedDesc, SortColumn::Date),
        SortOrder::ModifiedAsc
    );
    assert_eq!(
        next_sort_order_for_column(SortOrder::SizeAsc, SortColumn::Size),
        SortOrder::SizeDesc
    );
    assert_eq!(
        next_sort_order_for_column(SortOrder::TypeDesc, SortColumn::Type),
        SortOrder::TypeAsc
    );

    assert!(is_sort_column_active(SortOrder::NameAsc, SortColumn::Name));
    assert!(!is_sort_column_active(SortOrder::NameAsc, SortColumn::Size));
    assert!(is_sort_column_active(
        SortOrder::ModifiedDesc,
        SortColumn::Date
    ));

    assert_eq!(
        format_file_nav_item_label(Path::new("/photos/trip/IMG_0042.jpg")),
        "IMG_0042.jpg"
    );
}

#[test]
fn bookmark_display_and_photo_folder_slot_validation() {
    let custom = BookmarkEntry {
        path: PathBuf::from("C:/images/cover.png"),
        label: Some("Favorite Cover".to_owned()),
        added_unix_secs: 1_700_000_000,
    };
    assert_eq!(bookmark_display_name(&custom), "Favorite Cover");

    let fallback = BookmarkEntry {
        path: PathBuf::from("C:/images/page_01.webp"),
        label: Some("   ".to_owned()),
        added_unix_secs: 1_700_000_001,
    };
    assert_eq!(bookmark_display_name(&fallback), "page_01.webp");

    assert_eq!(photo_folder_slot_number(0), Some(1));
    assert_eq!(photo_folder_slot_number(19), Some(20));
    assert_eq!(photo_folder_slot_number(20), None);
    assert_eq!(MAX_PHOTO_FOLDER_SLOTS, 20);

    let folders: Vec<PathBuf> = (1..=25)
        .map(|i| PathBuf::from(format!("D:/Sorted/Folder_{i:02}")))
        .collect();
    let slots = valid_photo_folder_slots(&folders);
    assert_eq!(slots.len(), 20);
    assert_eq!(slots.first().map(|(s, _)| *s), Some(1));
    assert_eq!(slots.last().map(|(s, _)| *s), Some(20));
    assert_eq!(format_photo_folder_name(slots[0].1), "Folder_01");
}

#[test]
fn animation_progress_segments_and_about_version_match_contract() {
    use rv_ui::dialogs::format_about_version;
    use rv_ui::modes::{ANIM_PROGRESS_GAP_PX, ANIM_PROGRESS_SEGMENTS, animation_progress_segments};

    assert_eq!(ANIM_PROGRESS_SEGMENTS, 4);
    const {
        assert!(ANIM_PROGRESS_GAP_PX >= 2.0);
    }

    let frame1 = AnimationState {
        is_animated: true,
        playing: false,
        current_frame: 0,
        frame_count: 2,
        delay_ms: 100,
        generation: 1,
    };
    assert_eq!(
        animation_progress_segments(&frame1),
        [true, true, false, false]
    );

    let frame2 = AnimationState {
        current_frame: 1,
        ..frame1
    };
    assert_eq!(
        animation_progress_segments(&frame2),
        [true, true, true, true]
    );

    let pkg_ver = env!("CARGO_PKG_VERSION");
    assert_eq!(
        format_about_version(pkg_ver),
        format!("RookieView v{pkg_ver}")
    );
}

#[test]
fn localized_mode_and_dialog_formatters_switch_en_and_zh_without_bidi_isolates() {
    use rv_core::{ImageError, ViewerSession};
    use rv_ui::dialogs::format_about_version_localized;
    use rv_ui::format_window_title_localized;
    use rv_ui::i18n::Translator;
    use rv_ui::modes::{
        format_slideshow_badge_text_localized, format_spread_indicator_localized,
        reading_mode_label_localized,
    };

    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");

    assert_eq!(
        reading_mode_label_localized(ReadingMode::Single, &zh),
        "单页"
    );
    assert_eq!(
        reading_mode_label_localized(
            ReadingMode::DualLtr {
                cover_separate: false
            },
            &zh
        ),
        "双页 从左到右"
    );
    assert_eq!(
        reading_mode_label_localized(
            ReadingMode::DualRtl {
                cover_separate: true
            },
            &zh
        ),
        "双页 从右到左"
    );

    let spread_zh = format_spread_indicator_localized(Some((2, 5)), &zh);
    assert_eq!(spread_zh, "跨页 [2/5]");
    assert!(!spread_zh.contains('\u{2068}') && !spread_zh.contains('\u{2069}'));

    let ss = SlideshowState {
        active: true,
        interval_secs: 4,
        generation: 1,
        ..SlideshowState::default()
    };
    let badge_zh = format_slideshow_badge_text_localized(&ss, &zh).expect("active badge");
    assert_eq!(badge_zh, "幻灯片：4 秒");
    assert!(!badge_zh.contains('\u{2068}') && !badge_zh.contains('\u{2069}'));

    let about_zh = format_about_version_localized("0.1.0", &zh);
    assert_eq!(about_zh, "RookieView v0.1.0");

    let err_session = ViewerSession::from_startup_error(ImageError::Unsupported("bad".into()));
    let en_err_title = format_window_title_localized(&err_session.snapshot(), "0.1.0", &en);
    let zh_err_title = format_window_title_localized(&err_session.snapshot(), "0.1.0", &zh);
    assert!(en_err_title.starts_with("RookieView error: "));
    assert!(zh_err_title.starts_with("RookieView 错误："));
    assert!(!zh_err_title.contains('\u{2068}') && !zh_err_title.contains('\u{2069}'));
}
