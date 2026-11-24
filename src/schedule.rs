//! Wanneer een wekker afgaat.
//!
//! Een wekker heeft een eerste dag, een aantal dagen na elkaar (de periode) en een uur.
//! Met een herhaling begint de periode telkens opnieuw: "4 dagen, elke 2 weken" gaat af
//! op dag 0 tot 3, 14 tot 17, 28 tot 31, enzovoort, geteld vanaf de eerste dag.
//! Losse dagen kunnen uitgezet worden; die blijven in de periode maar de wekker zwijgt.

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike};
use serde::{Deserialize, Serialize};

/// Hoe ver `next_ring` vooruit zoekt.
const SEARCH_DAYS: usize = 800;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Days,
    Weeks,
}

/// "Elke 3 dagen", "elke 2 weken": om de hoeveel dagen de periode opnieuw begint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repeat {
    pub every: u32,
    pub unit: Unit,
}

impl Repeat {
    pub fn cycle_days(self) -> i64 {
        let n = i64::from(self.every.max(1));
        match self.unit {
            Unit::Days => n,
            Unit::Weeks => 7 * n,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: u64,
    pub name: String,
    pub color: [u8; 3],
    pub hour: u8,
    pub minute: u8,
    /// De eerste dag van de eerste periode.
    pub start: NaiveDate,
    /// Hoeveel dagen na elkaar de wekker afgaat; minstens 1.
    pub days: u32,
    pub repeat: Option<Repeat>,
    /// Dagen die uitgezet zijn.
    #[serde(default)]
    pub off: BTreeSet<NaiveDate>,
    /// De hele wekker aan of uit.
    #[serde(default = "yes")]
    pub on: bool,
    /// Hoelang hij belt als niemand op Stop of Sluimer tikt, in seconden.
    #[serde(default = "default_ring_seconds")]
    pub ring_seconds: u32,
    /// Een eigen geluid; zonder: het wekkergeluid van het toestel.
    #[serde(default)]
    pub sound: Option<Sound>,
}

/// Een geluidsbestand dat op de gsm gekozen werd.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sound {
    /// Waar Android het bestand terugvindt (een content://-adres).
    pub uri: String,
    /// De bestandsnaam, om te tonen.
    pub name: String,
}

pub const RING_SECONDS_MIN: u32 = 5;
pub const RING_SECONDS_MAX: u32 = 60;

fn yes() -> bool {
    true
}

fn default_ring_seconds() -> u32 {
    RING_SECONDS_MAX
}

impl Alarm {
    pub fn new(name: &str, color: [u8; 3], start: NaiveDate) -> Self {
        Alarm {
            id: 0,
            name: name.to_string(),
            color,
            hour: 6,
            minute: 0,
            start,
            days: 1,
            repeat: None,
            off: BTreeSet::new(),
            on: true,
            ring_seconds: default_ring_seconds(),
            sound: None,
        }
    }

    pub fn time(&self) -> NaiveTime {
        NaiveTime::from_hms_opt(u32::from(self.hour.min(23)), u32::from(self.minute.min(59)), 0).unwrap_or(NaiveTime::MIN)
    }

    pub fn hhmm(&self) -> String {
        hhmm(self.time())
    }

    /// Valt deze dag in een periode? Los van of de dag uitgezet is.
    pub fn in_period(&self, date: NaiveDate) -> bool {
        let offset = (date - self.start).num_days();
        if offset < 0 {
            return false;
        }
        let length = i64::from(self.days.max(1));
        match self.repeat {
            None => offset < length,
            Some(repeat) => offset.rem_euclid(repeat.cycle_days()) < length,
        }
    }

    /// Gaat de wekker op deze dag af?
    pub fn rings_on(&self, date: NaiveDate) -> bool {
        self.on && self.in_period(date) && !self.off.contains(&date)
    }

    /// Zet één dag uit, of weer aan.
    pub fn toggle_day(&mut self, date: NaiveDate) {
        if !self.off.remove(&date) {
            self.off.insert(date);
        }
    }

    /// Het eerste moment na `after` waarop deze wekker afgaat.
    pub fn next_ring(&self, after: NaiveDateTime) -> Option<NaiveDateTime> {
        if !self.on {
            return None;
        }
        let last = match self.repeat {
            None => Some(self.start + TimeDelta::days(i64::from(self.days.max(1)) - 1)),
            Some(_) => None,
        };
        let mut date = after.date().max(self.start);
        for _ in 0..SEARCH_DAYS {
            if last.is_some_and(|last| date > last) {
                return None;
            }
            if self.rings_on(date) {
                let at = date.and_time(self.time());
                if at > after {
                    return Some(at);
                }
            }
            date = date.succ_opt()?;
        }
        None
    }

    /// Eén of twee letters voor in een bolletje: "Vroege" wordt "VR", "Late dienst" "LD".
    pub fn initials(&self) -> String {
        let words: Vec<&str> = self.name.split_whitespace().collect();
        let letters: String = match words.as_slice() {
            [] => String::new(),
            [one] => one.chars().take(2).collect(),
            [first, second, ..] => first.chars().take(1).chain(second.chars().take(1)).collect(),
        };
        letters.to_uppercase()
    }
}

/// De wekker die het eerst afgaat na `after`.
pub fn next_ring(alarms: &[Alarm], after: NaiveDateTime) -> Option<(NaiveDateTime, &Alarm)> {
    alarms.iter().filter_map(|alarm| alarm.next_ring(after).map(|at| (at, alarm))).min_by_key(|(at, _)| *at)
}

/// De wekker die afgaat tussen `from` (niet meegerekend) en `to`. Zijn het er meer, dan
/// de vroegste.
pub fn due(alarms: &[Alarm], from: NaiveDateTime, to: NaiveDateTime) -> Option<u64> {
    if to <= from {
        return None;
    }
    let mut best: Option<(NaiveDateTime, u64)> = None;
    let mut date = from.date();
    while date <= to.date() {
        for alarm in alarms.iter().filter(|alarm| alarm.rings_on(date)) {
            let at = date.and_time(alarm.time());
            if at > from && at <= to && best.is_none_or(|(earliest, _)| at < earliest) {
                best = Some((at, alarm.id));
            }
        }
        date = date.succ_opt()?;
    }
    best.map(|(_, id)| id)
}

// ---- Datums en tijden in woorden, in de taal van `crate::lang` ----

const WEEKDAYS_SHORT_NL: [&str; 7] = ["ma", "di", "wo", "do", "vr", "za", "zo"];
const WEEKDAYS_SHORT_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const WEEKDAYS_NL: [&str; 7] = ["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"];
const WEEKDAYS_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS_NL: [&str; 12] = [
    "januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november",
    "december",
];
const MONTHS_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
    "December",
];
const MONTHS_SHORT_NL: [&str; 12] = ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"];
const MONTHS_SHORT_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn english() -> bool {
    crate::lang::get() == crate::lang::Lang::En
}

/// Ma tot zo, voor boven de kalender.
pub fn weekdays_short() -> [&'static str; 7] {
    if english() {
        WEEKDAYS_SHORT_EN
    } else {
        WEEKDAYS_SHORT_NL
    }
}

fn weekday(date: NaiveDate, long: bool) -> &'static str {
    let i = date.weekday().num_days_from_monday() as usize;
    match (english(), long) {
        (false, false) => WEEKDAYS_SHORT_NL[i],
        (true, false) => WEEKDAYS_SHORT_EN[i],
        (false, true) => WEEKDAYS_NL[i],
        (true, true) => WEEKDAYS_EN[i],
    }
}

fn month(date: NaiveDate, long: bool) -> &'static str {
    let i = date.month0() as usize;
    match (english(), long) {
        (false, false) => MONTHS_SHORT_NL[i],
        (true, false) => MONTHS_SHORT_EN[i],
        (false, true) => MONTHS_NL[i],
        (true, true) => MONTHS_EN[i],
    }
}

pub fn hhmm(time: NaiveTime) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

/// "di 24 nov" / "Tue 24 Nov"
pub fn short_date(date: NaiveDate) -> String {
    format!("{} {} {}", weekday(date, false), date.day(), month(date, false))
}

/// "di 24 nov 2026" / "Tue 24 Nov 2026"
pub fn short_date_year(date: NaiveDate) -> String {
    format!("{} {}", short_date(date), date.year())
}

/// "dinsdag 24 november" / "Tuesday 24 November"
pub fn long_date(date: NaiveDate) -> String {
    format!("{} {} {}", weekday(date, true), date.day(), month(date, true))
}

/// "november 2026" / "November 2026"
pub fn month_title(date: NaiveDate) -> String {
    format!("{} {}", month(date, true), date.year())
}

pub fn first_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// De eerste dag van de maand, `n` maanden verder (of terug als `n` negatief is).
pub fn add_months(date: NaiveDate, n: i32) -> NaiveDate {
    let total = date.year() * 12 + date.month0() as i32 + n;
    NaiveDate::from_ymd_opt(total.div_euclid(12), total.rem_euclid(12) as u32 + 1, 1).unwrap_or(date)
}

/// "4 dagen" / "4 days"
pub fn days_word(n: i64) -> String {
    match (english(), n == 1) {
        (false, true) => "1 dag".to_string(),
        (false, false) => format!("{n} dagen"),
        (true, true) => "1 day".to_string(),
        (true, false) => format!("{n} days"),
    }
}

/// "elke 2 weken" / "every 2 weeks"
pub fn every_word(repeat: Repeat) -> String {
    let n = repeat.every.max(1);
    match (english(), repeat.unit, n) {
        (false, Unit::Days, 1) => "elke dag".to_string(),
        (false, Unit::Days, n) => format!("elke {n} dagen"),
        (false, Unit::Weeks, 1) => "elke week".to_string(),
        (false, Unit::Weeks, n) => format!("elke {n} weken"),
        (true, Unit::Days, 1) => "every day".to_string(),
        (true, Unit::Days, n) => format!("every {n} days"),
        (true, Unit::Weeks, 1) => "every week".to_string(),
        (true, Unit::Weeks, n) => format!("every {n} weeks"),
    }
}

/// Hoe lang nog: "over 12 min", "over 7 u 5 min", "over 3 dagen" / "in 7 h 5 min".
pub fn until(delta: TimeDelta) -> String {
    let minutes = (delta.num_seconds() + 59) / 60;
    let (prefix, hours) = if english() { ("in", "h") } else { ("over", "u") };
    if minutes <= 0 {
        String::new()
    } else if minutes < 60 {
        format!("{prefix} {minutes} min")
    } else if minutes < 24 * 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        if m == 0 {
            format!("{prefix} {h} {hours}")
        } else {
            format!("{prefix} {h} {hours} {m} min")
        }
    } else {
        format!("{prefix} {}", days_word(minutes / (24 * 60)))
    }
}

/// Kort, voor in de lijst: "4 dagen, elke 2 weken".
pub fn summary(alarm: &Alarm) -> String {
    let n = i64::from(alarm.days.max(1));
    let date = short_date(alarm.start);
    match (english(), alarm.repeat) {
        (false, None) if n == 1 => format!("eenmalig, {date}"),
        (true, None) if n == 1 => format!("once, {date}"),
        (false, None) => format!("{} vanaf {date}", days_word(n)),
        (true, None) => format!("{} from {date}", days_word(n)),
        (false, Some(repeat)) if repeat.cycle_days() <= n => "elke dag".to_string(),
        (true, Some(repeat)) if repeat.cycle_days() <= n => "every day".to_string(),
        (_, Some(repeat)) => format!("{}, {}", days_word(n), every_word(repeat)),
    }
}

/// Volledig, in het bewerkscherm.
pub fn describe(alarm: &Alarm) -> String {
    let n = i64::from(alarm.days.max(1));
    let time = alarm.hhmm();
    let from = short_date_year(alarm.start);
    let english = english();
    match alarm.repeat {
        None if n == 1 && english => format!("Rings once, at {time} on {from}."),
        None if n == 1 => format!("Gaat één keer af, om {time} op {from}."),
        None if english => format!("Rings at {time}, {n} days in a row from {from}. Then no more."),
        None => format!("Gaat om {time} af, {n} dagen na elkaar vanaf {from}. Daarna niet meer."),
        Some(repeat) if repeat.cycle_days() <= n && english => format!("Rings every day at {time}, from {from}."),
        Some(repeat) if repeat.cycle_days() <= n => format!("Gaat elke dag om {time} af, vanaf {from}."),
        Some(repeat) if n == 1 && english => format!("Rings at {time}, {}, from {from}.", every_word(repeat)),
        Some(repeat) if n == 1 => format!("Gaat om {time} af, {}, vanaf {from}.", every_word(repeat)),
        Some(repeat) if english => format!(
            "Rings at {time}, {n} days in a row, then {} off: starting again {}, from {from}.",
            days_word(repeat.cycle_days() - n),
            every_word(repeat)
        ),
        Some(repeat) => format!(
            "Gaat om {time} af, {n} dagen na elkaar, dan {} niet: {} opnieuw, vanaf {from}.",
            days_word(repeat.cycle_days() - n),
            every_word(repeat)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn at(y: i32, m: u32, day: u32, h: u32, min: u32) -> NaiveDateTime {
        d(y, m, day).and_hms_opt(h, min, 0).unwrap()
    }

    /// De dagen (geteld vanaf de eerste dag) waarop de wekker in een periode valt.
    fn days_in_period(alarm: &Alarm, range: std::ops::Range<i64>) -> Vec<i64> {
        range.filter(|&i| alarm.in_period(alarm.start + TimeDelta::days(i))).collect()
    }

    fn alarm(days: u32, repeat: Option<Repeat>) -> Alarm {
        let mut alarm = Alarm::new("Vroege", [200, 0, 0], d(2026, 11, 23));
        alarm.id = 1;
        alarm.days = days;
        alarm.repeat = repeat;
        alarm
    }

    #[test]
    fn a_single_day_without_repeat_rings_only_that_day() {
        assert_eq!(days_in_period(&alarm(1, None), -5..30), vec![0]);
    }

    #[test]
    fn four_days_every_two_weeks() {
        let alarm = alarm(4, Some(Repeat { every: 2, unit: Unit::Weeks }));
        assert_eq!(days_in_period(&alarm, -10..40), vec![0, 1, 2, 3, 14, 15, 16, 17, 28, 29, 30, 31]);
    }

    #[test]
    fn one_day_every_three_days() {
        let alarm = alarm(1, Some(Repeat { every: 3, unit: Unit::Days }));
        assert_eq!(days_in_period(&alarm, -3..13), vec![0, 3, 6, 9, 12]);
    }

    #[test]
    fn a_week_every_five_weeks() {
        let alarm = alarm(7, Some(Repeat { every: 5, unit: Unit::Weeks }));
        let expected: Vec<i64> = (0..7).chain(35..42).chain(70..77).collect();
        assert_eq!(days_in_period(&alarm, -7..80), expected);
    }

    #[test]
    fn a_repeat_shorter_than_the_period_means_every_day() {
        let alarm = alarm(5, Some(Repeat { every: 3, unit: Unit::Days }));
        assert_eq!(days_in_period(&alarm, 0..20), (0..20).collect::<Vec<_>>());
        assert_eq!(summary(&alarm), "elke dag");
    }

    #[test]
    fn a_day_switched_off_stays_in_the_period_but_does_not_ring() {
        let mut alarm = alarm(4, Some(Repeat { every: 2, unit: Unit::Weeks }));
        let day = d(2026, 11, 24);
        alarm.toggle_day(day);
        assert!(alarm.in_period(day));
        assert!(!alarm.rings_on(day));
        assert!(alarm.rings_on(d(2026, 11, 25)));
        alarm.toggle_day(day);
        assert!(alarm.rings_on(day));
        assert!(alarm.off.is_empty());
    }

    #[test]
    fn a_wekker_switched_off_entirely_never_rings() {
        let mut alarm = alarm(4, None);
        alarm.on = false;
        assert!(!alarm.rings_on(d(2026, 11, 23)));
        assert_eq!(alarm.next_ring(at(2026, 11, 1, 0, 0)), None);
    }

    #[test]
    fn next_ring_skips_a_passed_time_and_days_off() {
        let mut alarm = alarm(3, Some(Repeat { every: 1, unit: Unit::Weeks }));
        // Vóór de eerste dag: gewoon de eerste dag.
        assert_eq!(alarm.next_ring(at(2026, 11, 1, 12, 0)), Some(at(2026, 11, 23, 6, 0)));
        // Om 07:00 op maandag is maandag voorbij.
        assert_eq!(alarm.next_ring(at(2026, 11, 23, 7, 0)), Some(at(2026, 11, 24, 6, 0)));
        // Dinsdag uitgezet, dan woensdag.
        alarm.toggle_day(d(2026, 11, 24));
        assert_eq!(alarm.next_ring(at(2026, 11, 23, 7, 0)), Some(at(2026, 11, 25, 6, 0)));
        // Na woensdag pas de volgende maandag.
        assert_eq!(alarm.next_ring(at(2026, 11, 25, 6, 0)), Some(at(2026, 11, 30, 6, 0)));
    }

    #[test]
    fn next_ring_stops_after_a_period_without_repeat() {
        let alarm = alarm(2, None);
        assert_eq!(alarm.next_ring(at(2026, 11, 24, 5, 0)), Some(at(2026, 11, 24, 6, 0)));
        assert_eq!(alarm.next_ring(at(2026, 11, 24, 6, 0)), None);
    }

    #[test]
    fn the_earliest_of_several_wekkers_comes_first() {
        let early = alarm(1, Some(Repeat { every: 1, unit: Unit::Days }));
        let mut later = early.clone();
        later.id = 2;
        later.hour = 5;
        later.minute = 30;
        let alarms = [early, later];
        let (when, which) = next_ring(&alarms, at(2026, 11, 24, 0, 0)).unwrap();
        assert_eq!((when, which.id), (at(2026, 11, 24, 5, 30), 2));
    }

    #[test]
    fn due_only_counts_the_window_and_not_its_start() {
        let alarms = [alarm(1, Some(Repeat { every: 1, unit: Unit::Days }))];
        assert_eq!(due(&alarms, at(2026, 11, 24, 5, 59), at(2026, 11, 24, 6, 0)), Some(1));
        assert_eq!(due(&alarms, at(2026, 11, 24, 6, 0), at(2026, 11, 24, 6, 1)), None);
        assert_eq!(due(&alarms, at(2026, 11, 24, 5, 0), at(2026, 11, 24, 5, 59)), None);
        // Over middernacht heen.
        assert_eq!(due(&alarms, at(2026, 11, 24, 23, 50), at(2026, 11, 25, 6, 10)), Some(1));
    }

    #[test]
    fn months_count_across_years() {
        assert_eq!(add_months(d(2026, 11, 24), 2), d(2027, 1, 1));
        assert_eq!(add_months(d(2026, 1, 31), -1), d(2025, 12, 1));
        assert_eq!(add_months(d(2026, 11, 1), -12), d(2025, 11, 1));
    }

    #[test]
    fn texts_read_well() {
        assert_eq!(short_date_year(d(2026, 11, 24)), "di 24 nov 2026");
        assert_eq!(long_date(d(2026, 11, 24)), "dinsdag 24 november");
        assert_eq!(month_title(d(2026, 11, 24)), "november 2026");
        assert_eq!(
            describe(&alarm(4, Some(Repeat { every: 2, unit: Unit::Weeks }))),
            "Gaat om 06:00 af, 4 dagen na elkaar, dan 10 dagen niet: elke 2 weken opnieuw, vanaf ma 23 nov 2026."
        );
        assert_eq!(describe(&alarm(1, None)), "Gaat één keer af, om 06:00 op ma 23 nov 2026.");
        assert_eq!(summary(&alarm(4, Some(Repeat { every: 2, unit: Unit::Weeks }))), "4 dagen, elke 2 weken");
        assert_eq!(until(TimeDelta::minutes(7 * 60 + 12)), "over 7 u 12 min");
        assert_eq!(until(TimeDelta::seconds(30)), "over 1 min");
        assert_eq!(until(TimeDelta::days(3)), "over 3 dagen");
    }

    #[test]
    fn texts_in_english_for_the_play_store() {
        crate::lang::set(crate::lang::Lang::En);
        assert_eq!(short_date_year(d(2026, 11, 24)), "Tue 24 Nov 2026");
        assert_eq!(long_date(d(2026, 11, 24)), "Tuesday 24 November");
        assert_eq!(month_title(d(2026, 11, 24)), "November 2026");
        assert_eq!(weekdays_short()[6], "Sun");
        assert_eq!(
            describe(&alarm(4, Some(Repeat { every: 2, unit: Unit::Weeks }))),
            "Rings at 06:00, 4 days in a row, then 10 days off: starting again every 2 weeks, from Mon 23 Nov 2026."
        );
        assert_eq!(describe(&alarm(1, None)), "Rings once, at 06:00 on Mon 23 Nov 2026.");
        assert_eq!(summary(&alarm(4, Some(Repeat { every: 1, unit: Unit::Weeks }))), "4 days, every week");
        assert_eq!(summary(&alarm(1, None)), "once, Mon 23 Nov");
        assert_eq!(until(TimeDelta::minutes(7 * 60 + 12)), "in 7 h 12 min");
        assert_eq!(until(TimeDelta::days(1)), "in 1 day");
        crate::lang::set(crate::lang::Lang::Nl);
    }

    #[test]
    fn initials_from_one_or_more_words() {
        let mut alarm = alarm(1, None);
        assert_eq!(alarm.initials(), "VR");
        alarm.name = "late dienst".into();
        assert_eq!(alarm.initials(), "LD");
    }
}
