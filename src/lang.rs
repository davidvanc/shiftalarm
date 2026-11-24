//! De taal van het scherm: Nederlands (de eigen versie en de computer) of Engels (de
//! Play Store-versie). Het Android-deel zegt welke bij het starten.
//!
//! De taal hoort bij de draad die tekent; zo kunnen tests in beide talen naast elkaar
//! lopen zonder elkaar in de weg te zitten.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Nl,
    En,
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Nl) };
}

pub fn set(lang: Lang) {
    LANG.with(|cell| cell.set(lang));
}

pub fn get() -> Lang {
    LANG.with(Cell::get)
}

/// Dezelfde tekst in de huidige taal.
pub fn t(nl: &'static str, en: &'static str) -> &'static str {
    match get() {
        Lang::Nl => nl,
        Lang::En => en,
    }
}

/// Engels als de code met "en" begint, anders Nederlands.
pub fn from_code(code: &str) -> Lang {
    if code.trim().to_ascii_lowercase().starts_with("en") {
        Lang::En
    } else {
        Lang::Nl
    }
}
