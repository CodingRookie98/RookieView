// SPDX-License-Identifier: GPL-3.0-only
//! Fluent-backed translator with `en` fallback and BiDi isolation disabled for GPUI.

use std::fmt;

use fluent_bundle::{FluentArgs, FluentBundle, FluentError, FluentResource, FluentValue};
use rv_core::LanguagePreference;
use unic_langid::LanguageIdentifier;

use super::registry::{SUPPORTED_LOCALES, find_locale_spec, resolve_effective_locale};

/// Runtime localization translator holding the `en` fallback bundle and active locale bundle.
pub struct Translator {
    locale_code: &'static str,
    fallback_en: FluentBundle<FluentResource>,
    active: FluentBundle<FluentResource>,
}

impl fmt::Debug for Translator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Translator")
            .field("locale_code", &self.locale_code)
            .finish()
    }
}

impl Default for Translator {
    fn default() -> Self {
        Self::new("en")
    }
}

fn build_bundle(locale_code: &str, ftl_source: &str) -> FluentBundle<FluentResource> {
    let langid = match locale_code.parse::<LanguageIdentifier>() {
        Ok(id) => id,
        Err(err) => {
            log::warn!("invalid BCP-47 locale `{locale_code}` ({err}); using default langid");
            LanguageIdentifier::default()
        }
    };

    let mut bundle = FluentBundle::new(vec![langid]);
    // Disable FSI/PDI BiDi isolate characters so GPUI does not render `\u{2068}`/`\u{2069}`.
    bundle.set_use_isolating(false);

    let resource = match FluentResource::try_new(ftl_source.to_owned()) {
        Ok(res) => res,
        Err((res, errors)) => {
            log::error!("FTL parse errors in locale `{locale_code}`: {errors:?}");
            res
        }
    };
    if let Err(errors) = bundle.add_resource(resource) {
        log::warn!("FTL bundle resource errors in locale `{locale_code}`: {errors:?}");
    }
    bundle
}

fn format_from_bundle(
    bundle: &FluentBundle<FluentResource>,
    key: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    let msg = bundle.get_message(key)?;
    let pattern = msg.value()?;
    let mut errors: Vec<FluentError> = Vec::new();
    let rendered = bundle.format_pattern(pattern, args, &mut errors);
    if !errors.is_empty() {
        log::warn!("i18n formatting errors for key `{key}`: {errors:?}");
    }
    Some(rendered.into_owned())
}

impl Translator {
    /// Construct a translator for `locale_code`, falling back to `"en"` if unregistered.
    pub fn new(locale_code: &str) -> Self {
        let en_spec = &SUPPORTED_LOCALES[0];
        let active_spec = find_locale_spec(locale_code).unwrap_or(en_spec);
        Self {
            locale_code: active_spec.code,
            fallback_en: build_bundle(en_spec.code, en_spec.ftl_source),
            active: build_bundle(active_spec.code, active_spec.ftl_source),
        }
    }

    /// Construct a translator using [`LanguagePreference`] and `sys_locale::get_locale()`.
    pub fn from_preference(pref: &LanguagePreference) -> Self {
        let os_locale = sys_locale::get_locale();
        let effective = resolve_effective_locale(pref, os_locale.as_deref());
        Self::new(effective)
    }

    /// Construct a translator with a custom active FTL source and the embedded `en` fallback.
    pub fn with_active_ftl(locale_code: &str, active_ftl: &str) -> Self {
        let en_spec = &SUPPORTED_LOCALES[0];
        let canonical = find_locale_spec(locale_code).map_or(en_spec.code, |spec| spec.code);
        Self {
            locale_code: canonical,
            fallback_en: build_bundle(en_spec.code, en_spec.ftl_source),
            active: build_bundle(canonical, active_ftl),
        }
    }

    /// Return the canonical locale code active in this translator.
    pub fn locale(&self) -> &'static str {
        self.locale_code
    }

    /// Translate a parameterless message key, falling back to `"en"` then `key`.
    pub fn t(&self, key: &str) -> String {
        format_from_bundle(&self.active, key, None)
            .or_else(|| format_from_bundle(&self.fallback_en, key, None))
            .unwrap_or_else(|| key.to_owned())
    }

    /// Translate a parameterized message key, falling back to `"en"` then `key`.
    pub fn t_args(&self, key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        let fluent_args = if args.is_empty() {
            None
        } else {
            let mut map = FluentArgs::with_capacity(args.len());
            for (name, value) in args {
                map.set((*name).to_owned(), value.clone());
            }
            Some(map)
        };
        format_from_bundle(&self.active, key, fluent_args.as_ref())
            .or_else(|| format_from_bundle(&self.fallback_en, key, fluent_args.as_ref()))
            .unwrap_or_else(|| key.to_owned())
    }
}
