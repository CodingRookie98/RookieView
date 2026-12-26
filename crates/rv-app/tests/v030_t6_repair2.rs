// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 round-2 repair regression: 16-bit SDR PNG MetaInfo color summary.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{AppConfig, ColorPrimaries, DocumentList, Effect, TransferFunction, ViewerSession};
use rv_ui::dialogs::meta_info::{META_SECTION_IMAGE, build_meta_information};
use rv_ui::i18n::Translator;

fn row_value(sections: &[rv_ui::dialogs::meta_info::MetaSection], label: &str) -> Option<String> {
    sections
        .iter()
        .find(|section| section.key == META_SECTION_IMAGE)
        .and_then(|section| {
            section
                .rows
                .iter()
                .find(|row| row.label == label)
                .map(|row| row.value.clone())
        })
}

#[test]
fn sixteen_bit_sdr_png_reports_rgba16f_and_non_hdr_linear_rec709_in_metainfo() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../rv-image/tests/fixtures/good/png/rgb16_sdr_2x2.png");
    assert!(path.is_file(), "fixture missing: {}", path.display());
    let decoded = rv_image::decode_path(&path).expect("16-bit SDR PNG decodes");
    assert_eq!((decoded.width, decoded.height), (2, 2));
    assert_eq!(decoded.color.primaries, ColorPrimaries::Bt709);
    assert_eq!(decoded.color.transfer, TransferFunction::Linear);
    assert!(
        !decoded.color.is_hdr,
        "16-bit SDR PNG must not be flagged HDR"
    );
    assert!(
        decoded.as_rgba16f().is_some(),
        "16-bit SDR PNG is preserved through the linear Rgba16F pipeline"
    );

    let list = DocumentList::from_paths(vec![path], Some(0));
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let decode_id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Decode { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected Decode effect: {effects:?}"));
    assert!(session.on_decoded(decode_id, Ok(Arc::new(decoded))));

    let en = Translator::new("en");
    let sections = build_meta_information(&session.snapshot(), &en);
    assert_eq!(
        row_value(&sections, &en.t("meta-label-pixel-format")).as_deref(),
        Some("RGBA16F Linear")
    );
    assert_eq!(
        row_value(&sections, &en.t("meta-label-color-space")).as_deref(),
        Some("Linear Rec.709")
    );
    assert!(
        !row_value(&sections, &en.t("meta-label-color-space"))
            .unwrap_or_default()
            .contains("HDR"),
        "16-bit SDR PNG must not be labelled (HDR)"
    );
    assert_eq!(
        row_value(&sections, &en.t("meta-label-icc-mode")).as_deref(),
        Some("sRGB")
    );
    assert!(row_value(&sections, &en.t("meta-label-max-cll")).is_none());
    assert!(row_value(&sections, &en.t("meta-label-max-fall")).is_none());

    let zh = Translator::new("zh-CN");
    let zh_sections = build_meta_information(&session.snapshot(), &zh);
    assert_eq!(
        row_value(&zh_sections, &zh.t("meta-label-color-space")).as_deref(),
        Some("线性 Rec.709")
    );
    assert_eq!(
        row_value(&zh_sections, &zh.t("meta-label-pixel-format")).as_deref(),
        Some("RGBA16F 线性光")
    );
}
