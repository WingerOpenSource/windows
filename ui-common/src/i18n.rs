//! Interface language: Russian or English.
//!
//! Both variants of a string live side by side in `tr!("русский", "English")`, or in
//! `trf!` when the text has format arguments, so the compiler checks both of them.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Russian,
    English,
}

impl Lang {
    /// Value stored in the launcher configuration.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Russian => "ru",
            Lang::English => "en",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "ru" => Some(Lang::Russian),
            "en" => Some(Lang::English),
            _ => None,
        }
    }

    /// Language of the operating system: Russian systems get Russian, all others English.
    pub fn system() -> Self {
        if system_is_russian() {
            Lang::Russian
        } else {
            Lang::English
        }
    }
}

pub fn set(lang: Lang) {
    ENGLISH.store(lang == Lang::English, Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn current() -> Lang {
    if is_english() {
        Lang::English
    } else {
        Lang::Russian
    }
}

#[cfg(windows)]
fn system_is_russian() -> bool {
    const LANG_RUSSIAN: u16 = 0x19;
    // The low 10 bits of a LANGID are the primary language.
    let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    langid & 0x3FF == LANG_RUSSIAN
}

#[cfg(not(windows))]
fn system_is_russian() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|value| value.starts_with("ru"))
}

/// Picks the Russian or the English string.
#[macro_export]
macro_rules! tr {
    ($ru:literal, $en:literal $(,)?) => {
        if $crate::i18n::is_english() {
            $en
        } else {
            $ru
        }
    };
}

/// `format!` with a Russian and an English template.
#[macro_export]
macro_rules! trf {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_english() {
            format!($en $(, $arg)*)
        } else {
            format!($ru $(, $arg)*)
        }
    };
}
