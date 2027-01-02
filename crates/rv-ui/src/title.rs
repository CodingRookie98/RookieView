// SPDX-License-Identifier: GPL-3.0-only
//! Pure window-title formatter for RookieView.

use fluent_bundle::FluentValue;
use rv_core::{ReadingMode, ViewSnapshot};

use crate::i18n::Translator;

/// Format the window title from a [`ViewSnapshot`] and application version string (English).
pub fn format_window_title(snapshot: &ViewSnapshot<'_>, version: &str) -> String {
    format_window_title_localized(snapshot, version, &Translator::default())
}

/// Format the window title from a [`ViewSnapshot`], application version string, and active [`Translator`].
pub fn format_window_title_localized(
    snapshot: &ViewSnapshot<'_>,
    version: &str,
    tr: &Translator,
) -> String {
    if let Some(error) = snapshot.startup_error {
        return tr.t_args("error-window-title", &[("error", FluentValue::from(error))]);
    }

    if snapshot.document.current_path.is_none() {
        if snapshot.document.is_archive_session {
            let path = snapshot
                .document
                .title_path
                .as_deref()
                .or(snapshot.document.file_name.as_deref())
                .unwrap_or_default();
            if let Some((index, total)) = snapshot.position {
                if !path.is_empty() {
                    return format!("{path} [{index}/{total}] — RookieView {version}");
                }
            } else if !path.is_empty() {
                return format!("{path} — RookieView {version}");
            }
        }
        if let Some(name) = snapshot.document.file_name.as_deref() {
            return format!("{name} — RookieView {version}");
        }
    }

    let pos = match snapshot.document.reading_mode {
        ReadingMode::Single => snapshot.position,
        ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. } => snapshot
            .document
            .spread_group_index
            .map(|idx| (idx + 1, snapshot.document.spread_group_count))
            .or(snapshot.document.spread_position)
            .or(snapshot.position),
    };

    if let (Some(name), Some((index, total))) = (snapshot.document.file_name.as_deref(), pos) {
        return match snapshot.document.folder_name.as_deref() {
            Some(folder) if !folder.is_empty() => {
                format!("{folder} › {name} [{index}/{total}] — RookieView {version}")
            }
            _ => format!("{name} [{index}/{total}] — RookieView {version}"),
        };
    }

    format!("RookieView {version}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::{
        Command, DecodedImage, DocumentList, Effect, FormatKind, ImageError, ReadingMode,
        ViewerSession,
    };
    use std::path::PathBuf;
    use std::sync::Arc;

    #[test]
    fn format_window_title_includes_folder_index_and_version_without_dimensions_or_zoom() {
        let list = DocumentList::from_paths(
            vec![PathBuf::from("album/a.png"), PathBuf::from("album/b.png")],
            Some(1),
        );
        let (mut session, effects) = ViewerSession::from_document_list(list);
        let Effect::Decode { id, .. } = effects[0] else {
            panic!("expected decode effect");
        };
        let image = Arc::new(DecodedImage::from_rgba8(
            640,
            480,
            vec![0; 640 * 480 * 4],
            FormatKind::Png,
        ));
        assert!(session.on_decoded(id, Ok(image)));
        session.dispatch(Command::ViewZoomTo(2.0));

        let title = format_window_title(&session.snapshot(), "0.1.0");
        assert_eq!(title, "album › b.png [2/2] — RookieView 0.1.0");

        session.dispatch(Command::RotateCw);
        let rotated_title = format_window_title(&session.snapshot(), "0.1.0");
        assert_eq!(rotated_title, "album › b.png [2/2] — RookieView 0.1.0");
    }

    #[test]
    fn format_window_title_formats_startup_error_and_empty_state() {
        let empty = ViewerSession::empty();
        assert_eq!(
            format_window_title(&empty.snapshot(), "0.1.0"),
            "RookieView 0.1.0"
        );

        let err_session =
            ViewerSession::from_startup_error(ImageError::Unsupported("bad ext".into()));
        let err_title = format_window_title(&err_session.snapshot(), "0.1.0");
        assert!(err_title.starts_with("RookieView error: "));
    }

    #[test]
    fn format_window_title_uses_spread_position_and_omits_missing_folder() {
        let list = DocumentList::from_paths(
            vec![
                PathBuf::from("p1.jpg"),
                PathBuf::from("p2.jpg"),
                PathBuf::from("p3.jpg"),
            ],
            Some(0),
        );
        let (mut session, _) = ViewerSession::from_document_list(list);
        assert_eq!(
            format_window_title(&session.snapshot(), "0.1.0"),
            "p1.jpg [1/3] — RookieView 0.1.0"
        );

        let effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualRtl {
            cover_separate: true,
        }));
        assert_eq!(
            format_window_title(&session.snapshot(), "0.1.0"),
            "p1.jpg [1/2] — RookieView 0.1.0"
        );

        let id = effects
            .iter()
            .find_map(|e| match e {
                Effect::Decode { id, .. } => Some(*id),
                _ => None,
            })
            .expect("expected decode effect after mode switch");
        assert!(session.on_decoded(id, Err(ImageError::Decode("corrupt".into()))));
        assert_eq!(
            format_window_title(&session.snapshot(), "0.1.0"),
            "p1.jpg [1/2] — RookieView 0.1.0"
        );
    }
}
