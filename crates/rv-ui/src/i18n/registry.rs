// SPDX-License-Identifier: GPL-3.0-only
//! Locale registry and OS/preference resolution for RookieView i18n.

use rv_core::LanguagePreference;

/// Static metadata and embedded FTL resource for a supported UI locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocaleSpec {
    pub code: &'static str,
    pub native_name: &'static str,
    pub ftl_source: &'static str,
    pub is_core: bool,
}

/// All compiled-in UI locales (`"en"` is the Source of Truth fallback at index 0).
pub const SUPPORTED_LOCALES: &[LocaleSpec] = &[
    LocaleSpec {
        code: "en",
        native_name: "English",
        ftl_source: include_str!("../../../../locales/en/main.ftl"),
        is_core: true,
    },
    LocaleSpec {
        code: "zh-CN",
        native_name: "简体中文",
        ftl_source: include_str!("../../../../locales/zh-CN/main.ftl"),
        is_core: true,
    },
];

fn normalize_locale_tag(raw: &str) -> String {
    let base = raw.trim().split(['.', '@']).next().unwrap_or("");
    base.replace('_', "-").to_ascii_lowercase()
}

/// Look up a registered [`LocaleSpec`] by BCP-47 tag (case-insensitive, `_` or `-`).
pub fn find_locale_spec(tag: &str) -> Option<&'static LocaleSpec> {
    let normalized = normalize_locale_tag(tag);
    if normalized.is_empty() {
        return None;
    }
    SUPPORTED_LOCALES
        .iter()
        .find(|spec| spec.code.eq_ignore_ascii_case(&normalized))
}

/// Resolve the effective registered locale code from user preference and OS locale tag.
pub fn resolve_effective_locale(
    pref: &LanguagePreference,
    os_locale: Option<&str>,
) -> &'static str {
    match pref {
        LanguagePreference::Auto => {
            let Some(raw) = os_locale else {
                return "en";
            };
            let normalized = normalize_locale_tag(raw);
            if normalized == "zh"
                || normalized == "zh-cn"
                || normalized == "zh-sg"
                || normalized == "zh-hans"
                || normalized.starts_with("zh-hans-")
            {
                "zh-CN"
            } else {
                "en"
            }
        }
        LanguagePreference::Explicit(tag) => find_locale_spec(tag).map_or("en", |spec| spec.code),
    }
}
