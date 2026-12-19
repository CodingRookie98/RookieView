// SPDX-License-Identifier: GPL-3.0-only
//! L2 headless end-to-end integration suite: drives `ViewerSession` with `DefaultDecoder`
//! and real five-format / EXIF / corrupt fixtures across the full open -> decode -> transform ->
//! viewport -> navigation -> error-recovery lifecycle.

mod common;

use std::sync::Arc;

use common::fixture;
use rv_core::{
    Command, DocumentList, Effect, FormatKind, ImageDecoder, ImageError, ImageTransform, LoadState,
    ViewMode, ViewerSession,
};
use rv_image::{DefaultDecoder, transform_decoded};

fn drive_decode_effects(
    session: &mut ViewerSession,
    decoder: &dyn ImageDecoder,
    effects: Vec<Effect>,
) {
    for effect in effects {
        if let Effect::Decode { id, path } = effect {
            let result = decoder.decode_path(&path).map(Arc::new);
            assert!(
                session.on_decoded(id, result),
                "expected active LoadId {id:?} for {}",
                path.display()
            );
        }
    }
}

#[test]
fn headless_session_walks_five_formats_rotates_zooms_and_recovers_from_bad_file() {
    let decoder = DefaultDecoder;
    let paths = vec![
        fixture("good/png/rgb_3x2.png"),
        fixture("good/jpeg/rgb_blocks_32x24.jpg"),
        fixture("good/bmp/rgb_3x2.bmp"),
        fixture("good/webp/lossless_rgb_3x2.webp"),
        fixture("good/gif/palette_3x2.gif"),
        fixture("bad/empty.png"),
        fixture("orientation/jpeg/orient_6.jpg"),
    ];
    let expected = [
        (FormatKind::Png, (3, 2)),
        (FormatKind::Jpeg, (32, 24)),
        (FormatKind::Bmp, (3, 2)),
        (FormatKind::Webp, (3, 2)),
        (FormatKind::Gif, (3, 2)),
    ];

    let list = DocumentList::from_paths(paths, Some(0));
    let (mut session, initial_effects) = ViewerSession::from_document_list(list);
    session.dispatch(Command::ViewResize {
        width: 800.0,
        height: 600.0,
    });
    drive_decode_effects(&mut session, &decoder, initial_effects);

    // Walk all 5 good formats in sequence.
    for (index, (fmt, dims)) in expected.iter().enumerate() {
        let snap = session.snapshot();
        assert_eq!(snap.position, Some((index + 1, 7)));
        assert_eq!(snap.display_dimensions, Some(*dims));
        let LoadState::Ready { image, .. } = snap.state else {
            panic!("expected Ready state at index {index}");
        };
        assert_eq!(image.format, *fmt);
        if index + 1 < expected.len() {
            let effects = session.dispatch(Command::NavNext);
            drive_decode_effects(&mut session, &decoder, effects);
        }
    }

    // Rotate and zoom/pan on the 5th image (3x2 GIF -> 2x3 after 90 CW), then transform pixels.
    assert!(session.dispatch(Command::RotateCw).is_empty());
    assert!(session.dispatch(Command::ViewActualSize).is_empty());
    assert!(
        session
            .dispatch(Command::ViewZoomAt {
                notches: 2.0,
                cursor_x: 400.0,
                cursor_y: 300.0,
            })
            .is_empty()
    );
    let rotated_snap = session.snapshot();
    assert_eq!(rotated_snap.display_dimensions, Some((2, 3)));
    assert_eq!(rotated_snap.viewport.mode(), ViewMode::Free);
    if let LoadState::Ready { image, .. } = rotated_snap.state {
        let transformed =
            transform_decoded(image, rotated_snap.transform).expect("transform_decoded succeeds");
        assert_eq!((transformed.width, transformed.height), (2, 3));
    } else {
        panic!("expected Ready state before transform_decoded");
    }

    // Navigate to corrupt empty.png -> must reset transform & viewport and enter Failed.
    let bad_effects = session.dispatch(Command::NavNext);
    drive_decode_effects(&mut session, &decoder, bad_effects);
    let bad_snap = session.snapshot();
    assert_eq!(bad_snap.position, Some((6, 7)));
    assert_eq!(bad_snap.transform, ImageTransform::new());
    assert_eq!(bad_snap.viewport.mode(), ViewMode::Fit);
    assert_eq!(bad_snap.display_dimensions, None);
    assert!(matches!(
        bad_snap.state,
        LoadState::Failed { error, .. } if matches!(&**error, ImageError::Decode(_))
    ));

    // Recover onto EXIF orient_6.jpg -> upright 48x32 and clean Fit mode.
    let exif_effects = session.dispatch(Command::NavNext);
    drive_decode_effects(&mut session, &decoder, exif_effects);
    let exif_snap = session.snapshot();
    assert_eq!(exif_snap.position, Some((7, 7)));
    assert_eq!(exif_snap.display_dimensions, Some((48, 32)));
    assert!(matches!(exif_snap.state, LoadState::Ready { .. }));
}

#[test]
fn headless_session_fences_out_of_order_real_decodes() {
    let decoder = DefaultDecoder;
    let list = DocumentList::from_paths(
        vec![
            fixture("good/jpeg/rgb_blocks_32x24.jpg"),
            fixture("good/png/rgb_3x2.png"),
        ],
        Some(0),
    );
    let (mut session, effects1) = ViewerSession::from_document_list(list);
    let Effect::Decode {
        id: id1,
        path: path1,
    } = effects1[0].clone()
    else {
        panic!("expected decode effect 1");
    };

    let effects2 = session.dispatch(Command::NavNext);
    let Effect::Decode {
        id: id2,
        path: path2,
    } = effects2[0].clone()
    else {
        panic!("expected decode effect 2");
    };

    let decoded1 = Arc::new(decoder.decode_path(&path1).expect("decode 1"));
    let decoded2 = Arc::new(decoder.decode_path(&path2).expect("decode 2"));

    // Late arrival of image 1 is rejected; image 2 wins.
    assert!(!session.on_decoded(id1, Ok(decoded1)));
    assert!(session.on_decoded(id2, Ok(decoded2)));
    assert_eq!(session.snapshot().display_dimensions, Some((3, 2)));
}
