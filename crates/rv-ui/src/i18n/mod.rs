// SPDX-License-Identifier: Apache-2.0
//! Mozilla Fluent internationalization engine for RookieView UI.

pub mod registry;
pub mod translator;

pub use registry::{LocaleSpec, SUPPORTED_LOCALES, resolve_effective_locale};
pub use translator::Translator;
