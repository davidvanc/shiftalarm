//! De Belgische wettelijke feestdagen, uitgerekend zonder internet: de meeste liggen
//! vast, de rest hangt af van Pasen.

use chrono::{Datelike, NaiveDate, TimeDelta};

/// Paaszondag volgens de gregoriaanse kalender (de "anonieme" berekening van Meeus).
pub fn easter(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).expect("Pasen valt altijd in maart of april")
}

/// De naam van de feestdag op deze datum, of `None`. Pasen en Pinksteren vallen op een
/// zondag maar staan er ook bij.
pub fn belgian(date: NaiveDate) -> Option<&'static str> {
    let fixed = match (date.month(), date.day()) {
        (1, 1) => Some("Nieuwjaar"),
        (5, 1) => Some("Dag van de Arbeid"),
        (7, 21) => Some("Nationale feestdag"),
        (8, 15) => Some("O.L.V.-Hemelvaart"),
        (11, 1) => Some("Allerheiligen"),
        (11, 11) => Some("Wapenstilstand"),
        (12, 25) => Some("Kerstmis"),
        _ => None,
    };
    if fixed.is_some() {
        return fixed;
    }
    match (date - easter(date.year())).num_days() {
        0 => Some("Pasen"),
        1 => Some("Paasmaandag"),
        39 => Some("O.H.-Hemelvaart"),
        49 => Some("Pinksteren"),
        50 => Some("Pinkstermaandag"),
        _ => None,
    }
}

/// Alle feestdagen van een jaar, in volgorde.
pub fn belgian_year(year: i32) -> Vec<(NaiveDate, &'static str)> {
    let first = NaiveDate::from_ymd_opt(year, 1, 1).expect("1 januari bestaat");
    (0..366)
        .map(|n| first + TimeDelta::days(n))
        .take_while(|date| date.year() == year)
        .filter_map(|date| belgian(date).map(|name| (date, name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn easter_on_the_known_dates() {
        assert_eq!(easter(2025), d(2025, 4, 20));
        assert_eq!(easter(2026), d(2026, 4, 5));
        assert_eq!(easter(2027), d(2027, 3, 28));
        assert_eq!(easter(2038), d(2038, 4, 25));
    }

    #[test]
    fn the_twelve_days_of_2026() {
        let days: Vec<(NaiveDate, &str)> = belgian_year(2026);
        assert_eq!(
            days,
            vec![
                (d(2026, 1, 1), "Nieuwjaar"),
                (d(2026, 4, 5), "Pasen"),
                (d(2026, 4, 6), "Paasmaandag"),
                (d(2026, 5, 1), "Dag van de Arbeid"),
                (d(2026, 5, 14), "O.H.-Hemelvaart"),
                (d(2026, 5, 24), "Pinksteren"),
                (d(2026, 5, 25), "Pinkstermaandag"),
                (d(2026, 7, 21), "Nationale feestdag"),
                (d(2026, 8, 15), "O.L.V.-Hemelvaart"),
                (d(2026, 11, 1), "Allerheiligen"),
                (d(2026, 11, 11), "Wapenstilstand"),
                (d(2026, 12, 25), "Kerstmis"),
            ]
        );
        assert_eq!(belgian(d(2026, 11, 24)), None);
    }
}
