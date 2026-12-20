//! Interface translations through craft-i18n.
//!
//! English source text is the lookup key. A catalog row translates it; a missing row falls back to
//! English, so the interface never fails on a missing translation.

use std::cell::Cell;
use std::sync::LazyLock;

use pho_i18n::{I18n, Lang};

include!(concat!(env!("OUT_DIR"), "/pho_i18n.rs"));

static I18N: LazyLock<I18n> = LazyLock::new(|| {
    let (i18n, problems) = I18n::new(CRAFT_I18N, CRAFT_I18N_OFFERED);
    for problem in problems {
        eprintln!("translation catalog: {problem}");
    }
    i18n
});

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::EN) };
}

/// `source` in the current language.
pub(crate) fn t(source: &'static str) -> &'static str {
    I18N.t(CURRENT.get(), source)
}

/// `source` in the current language, with its `{name}` placeholders filled from `args`.
pub(crate) fn tf(source: &'static str, args: &[(&str, &str)]) -> String {
    pho_i18n::fmt(t(source), args)
}

/// Uses the first system locale tag (`LC_ALL`, `LC_MESSAGES`, `LANG`) the catalogs offer; English
/// otherwise. Call once at startup, before the first frame.
pub(crate) fn use_system_language() {
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(name) else { continue };
        if let Some(lang) = I18N.match_tag(&value) {
            CURRENT.set(lang);
            return;
        }
    }
}

/// Switches the current language by code (`en`, `vi`). Returns false for an unknown code.
pub(crate) fn set_language(code: &str) -> bool {
    let Some(lang) = I18N.from_code(code) else { return false };
    CURRENT.set(lang);
    true
}

/// The current language code.
pub(crate) fn language() -> &'static str {
    I18N.code(CURRENT.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_parse_and_translate() {
        assert!(I18N.check_all().is_empty());
        assert!(set_language("vi"));
        assert_eq!(t("File"), "Tệp");
        assert_eq!(tf("Page {page} of {count}", &[("page", "2"), ("count", "9")]), "Trang 2/9");
        assert!(set_language("en"));
        assert_eq!(t("File"), "File");
    }
}
