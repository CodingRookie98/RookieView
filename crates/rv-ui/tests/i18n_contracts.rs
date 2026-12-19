// SPDX-License-Identifier: GPL-3.0-only
//! CI-grade FTL AST and i18n runtime contract tests.

use std::collections::{BTreeMap, BTreeSet};

use fluent_bundle::{FluentArgs, FluentBundle, FluentError, FluentResource, FluentValue};
use rv_core::LanguagePreference;
use rv_ui::i18n::{SUPPORTED_LOCALES, Translator, resolve_effective_locale};
use unic_langid::LanguageIdentifier;

const MESSAGE_PREFIX: &str = "Message(Message { id: Identifier { name: \"";
const VAR_PREFIX: &str = "VariableReference { id: Identifier { name: \"";

fn extract_quoted_name(haystack: &str, prefix: &str) -> Option<(String, usize)> {
    let start = haystack.find(prefix)? + prefix.len();
    let rest = &haystack[start..];
    let end = rest.find('"')?;
    Some((rest[..end].to_owned(), start + end + 1))
}

fn parse_resource_and_bundle(
    code: &str,
    ftl_source: &str,
) -> (FluentResource, FluentBundle<FluentResource>) {
    let resource = match FluentResource::try_new(ftl_source.to_owned()) {
        Ok(res) => res,
        Err((_partial, errors)) => {
            panic!("FTL syntax errors in locale `{code}`: {errors:#?}");
        }
    };

    let langid: LanguageIdentifier = code
        .parse()
        .unwrap_or_else(|err| panic!("invalid BCP-47 locale `{code}`: {err}"));
    let mut bundle = FluentBundle::new(vec![langid]);
    bundle.set_use_isolating(false);

    // Clone via parsing again so we keep `resource` for AST inspection while checking bundle add.
    let bundle_res = match FluentResource::try_new(ftl_source.to_owned()) {
        Ok(res) => res,
        Err((_partial, errors)) => {
            panic!("FTL re-parse failed in locale `{code}`: {errors:#?}");
        }
    };
    if let Err(errors) = bundle.add_resource(bundle_res) {
        panic!("FTL bundle duplicate/override errors in locale `{code}`: {errors:#?}");
    }

    (resource, bundle)
}

fn extract_messages_and_vars(
    code: &str,
    resource: &FluentResource,
    bundle: &FluentBundle<FluentResource>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut map = BTreeMap::new();
    for entry in resource.entries() {
        let dbg = format!("{entry:?}");
        assert!(
            !dbg.starts_with("Junk"),
            "unexpected Junk entry in locale `{code}`: {dbg}"
        );
        if !dbg.starts_with("Message(") {
            continue;
        }
        let Some((id, mut cursor)) = extract_quoted_name(&dbg, MESSAGE_PREFIX) else {
            panic!("failed to extract message ID from AST debug in `{code}`: {dbg}");
        };
        assert!(
            bundle.has_message(&id),
            "bundle `{code}` missing parsed message `{id}`"
        );

        let mut vars = BTreeSet::new();
        while let Some((var_name, next_offset)) = extract_quoted_name(&dbg[cursor..], VAR_PREFIX) {
            vars.insert(var_name);
            cursor += next_offset;
        }
        let prev = map.insert(id.clone(), vars);
        assert!(
            prev.is_none(),
            "duplicate message ID `{id}` in locale `{code}`"
        );
    }
    map
}

#[test]
fn all_supported_locales_parse_with_zero_syntax_errors_and_core_parity() {
    assert!(
        SUPPORTED_LOCALES
            .iter()
            .any(|l| l.code == "en" && l.is_core),
        "English source-of-truth locale must be registered as core"
    );
    assert!(
        SUPPORTED_LOCALES
            .iter()
            .any(|l| l.code == "zh-CN" && l.is_core),
        "Simplified Chinese locale must be registered as core"
    );

    let mut parsed: BTreeMap<&'static str, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
    for spec in SUPPORTED_LOCALES {
        let (resource, bundle) = parse_resource_and_bundle(spec.code, spec.ftl_source);
        let msg_map = extract_messages_and_vars(spec.code, &resource, &bundle);
        assert!(
            !msg_map.is_empty(),
            "locale `{}` has zero messages",
            spec.code
        );
        parsed.insert(spec.code, msg_map);
    }

    let en_map = parsed
        .get("en")
        .unwrap_or_else(|| panic!("missing `en` parsed messages"));
    let en_keys: BTreeSet<&String> = en_map.keys().collect();

    for spec in SUPPORTED_LOCALES
        .iter()
        .filter(|l| l.is_core && l.code != "en")
    {
        let locale_map = parsed
            .get(spec.code)
            .unwrap_or_else(|| panic!("missing `{}` parsed messages", spec.code));
        let locale_keys: BTreeSet<&String> = locale_map.keys().collect();

        let missing: Vec<&&String> = en_keys.difference(&locale_keys).collect();
        let extra: Vec<&&String> = locale_keys.difference(&en_keys).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "locale `{}` key parity mismatch with `en`: missing={missing:?}, extra={extra:?}",
            spec.code
        );

        for (key, en_vars) in en_map {
            let locale_vars = locale_map
                .get(key)
                .unwrap_or_else(|| panic!("key `{key}` missing in `{}`", spec.code));
            assert_eq!(
                locale_vars, en_vars,
                "variable placeholder mismatch for key `{key}` in locale `{}`",
                spec.code
            );
        }
    }
}

#[test]
fn formatted_messages_have_no_bidi_isolation_marks_and_no_resolver_errors() {
    for spec in SUPPORTED_LOCALES {
        let (resource, bundle) = parse_resource_and_bundle(spec.code, spec.ftl_source);
        let msg_map = extract_messages_and_vars(spec.code, &resource, &bundle);

        for (key, vars) in &msg_map {
            let msg = bundle
                .get_message(key)
                .unwrap_or_else(|| panic!("missing message `{key}` in `{}`", spec.code));
            let pattern = msg
                .value()
                .unwrap_or_else(|| panic!("message `{key}` in `{}` has no value", spec.code));

            let mut args = FluentArgs::new();
            for var in vars {
                args.set(var.as_str(), "TEST_VAL");
            }
            let mut errors: Vec<FluentError> = Vec::new();
            let rendered = bundle.format_pattern(pattern, Some(&args), &mut errors);
            assert!(
                errors.is_empty(),
                "formatting `{key}` in `{}` produced errors: {errors:?}",
                spec.code
            );
            assert!(
                !rendered.is_empty(),
                "formatting `{key}` in `{}` produced empty output",
                spec.code
            );
            assert!(
                !rendered.contains('\u{2068}') && !rendered.contains('\u{2069}'),
                "formatting `{key}` in `{}` leaked BiDi isolate characters: {rendered:?}",
                spec.code
            );
        }
    }
}

#[test]
fn translator_disables_isolating_and_falls_back_to_en_on_missing_keys() {
    let tr_zh = Translator::new("zh-CN");
    assert_eq!(tr_zh.locale(), "zh-CN");
    assert_eq!(tr_zh.t("menu-file"), "文件");
    let rendered_zh = tr_zh.t_args(
        "update-available",
        &[("version", FluentValue::from("0.1.0"))],
    );
    assert!(!rendered_zh.contains('\u{2068}') && !rendered_zh.contains('\u{2069}'));
    assert!(rendered_zh.contains("0.1.0"));
    assert_ne!(rendered_zh, "update-available");

    let tr_en = Translator::new("en");
    assert_eq!(tr_en.locale(), "en");
    assert_eq!(tr_en.t("menu-file"), "File");
    assert_eq!(
        tr_en.t_args("panel-zoom-current", &[("pct", FluentValue::from(150))]),
        "Current zoom: 150%"
    );

    let tr_unknown = Translator::new("xx-UNKNOWN");
    assert_eq!(tr_unknown.locale(), "en");

    let tr_pref_zh = Translator::from_preference(&LanguagePreference::Explicit("zh-CN".to_owned()));
    assert_eq!(tr_pref_zh.locale(), "zh-CN");
    let tr_pref_auto = Translator::from_preference(&LanguagePreference::Auto);
    assert!(matches!(tr_pref_auto.locale(), "en" | "zh-CN"));

    // Active partial FTL missing `menu-open` must transparently fall back to `en` (never empty).
    let partial = Translator::with_active_ftl("zh-CN", "menu-file = 文件\n");
    assert_eq!(partial.t("menu-file"), "文件");
    assert_eq!(partial.t("menu-open"), "Open…");
    assert!(!partial.t("menu-open").is_empty());

    // Completely unknown key falls back to the key string itself without panicking.
    assert_eq!(partial.t("nonexistent-key-404"), "nonexistent-key-404");
}

#[test]
fn resolve_effective_locale_maps_os_tags_and_explicit_preferences() {
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("zh-CN")),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("zh_CN")),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("zh-Hans-CN")),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("zh-SG")),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("zh")),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("en-US")),
        "en"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("fr-FR")),
        "en"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, Some("zh-TW")),
        "en"
    );
    assert_eq!(
        resolve_effective_locale(&LanguagePreference::Auto, None),
        "en"
    );

    assert_eq!(
        resolve_effective_locale(
            &LanguagePreference::Explicit("zh-CN".to_owned()),
            Some("en-US")
        ),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(
            &LanguagePreference::Explicit("zh_cn".to_owned()),
            Some("en-US")
        ),
        "zh-CN"
    );
    assert_eq!(
        resolve_effective_locale(
            &LanguagePreference::Explicit("fr-FR".to_owned()),
            Some("zh-CN")
        ),
        "en"
    );
}

#[test]
fn wave5d_author_repo_and_theme_keys_resolve_cleanly_in_en_and_zh() {
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        let author = tr.t_args(
            "dialog-about-author",
            &[("author", FluentValue::from("CodingRookie98"))],
        );
        assert!(
            author.contains("CodingRookie98"),
            "missing author in {code}: {author}"
        );
        assert!(!author.contains('\u{2068}') && !author.contains('\u{2069}'));

        for key in [
            "dialog-about-repo",
            "settings-theme-label",
            "settings-theme-system",
            "settings-theme-dark",
            "settings-theme-light",
        ] {
            let val = tr.t(key);
            assert_ne!(val, key, "unresolved key {key} in {code}");
            assert!(!val.trim().is_empty(), "empty key {key} in {code}");
        }
    }
}
