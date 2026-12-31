//! The interface is in Russian or English. Both texts stand next to each other in the code.

use crate::store;
use gtk::glib;
use std::sync::LazyLock;

static RUSSIAN: LazyLock<bool> = LazyLock::new(|| match store::language().as_deref() {
    Some("ru") => true,
    Some("en") => false,
    _ => glib::language_names()
        .first()
        .is_some_and(|name| name.starts_with("ru")),
});

pub fn russian() -> bool {
    *RUSSIAN
}

pub fn tr<T>(english: T, russian: T) -> T {
    if self::russian() { russian } else { english }
}

/// `format!` with a template for each language.
macro_rules! trf {
    ($english:literal, $russian:literal $(, $argument:expr)* $(,)?) => {
        if $crate::lang::russian() {
            format!($russian $(, $argument)*)
        } else {
            format!($english $(, $argument)*)
        }
    };
}
pub(crate) use trf;
