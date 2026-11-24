//! Alles wat je ziet: de kalender, de lijst met wekkers, het bewerkscherm en het scherm
//! als een wekker afgaat.
//!
//! Dit bestand weet niets van vensters. Elke keer dat er getekend wordt, onthoudt het
//! waar de knoppen staan; een tik zoekt daarin. De tests tikken zo op het scherm zonder
//! venster en zonder lettertype.

#![allow(clippy::too_many_arguments)]

use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta, Timelike};
use tiny_skia::Pixmap;

use crate::holidays;
use crate::lang::{self, t, Lang};
use crate::paint::{self, ink_on, mix, Rgb};
use crate::schedule::{self, Alarm, Repeat, Sound, Unit};
use crate::store::Data;
use crate::text::{Align, Text};

const BG: Rgb = [17, 19, 23];
const PANEL: Rgb = [29, 33, 39];
const RAISED: Rgb = [44, 49, 58];
const INK: Rgb = [236, 238, 241];
const MUTED: Rgb = [150, 157, 167];
const FAINT: Rgb = [84, 90, 100];
const ACCENT: Rgb = [255, 179, 71];
const RED: Rgb = [239, 83, 80];
/// Het dagnummer van een feestdag.
const HOLIDAY: Rgb = [242, 119, 119];
const BLACK: Rgb = [0, 0, 0];

/// De kleuren die een wekker kan krijgen.
pub const PALETTE: [Rgb; 8] = [
    [229, 57, 53],
    [251, 140, 0],
    [253, 216, 53],
    [67, 160, 71],
    [0, 172, 193],
    [30, 136, 229],
    [142, 36, 170],
    [216, 27, 96],
];

const SNOOZE_MINUTES: i64 = 5;
/// Stond de computer uit of sliep hij, dan gaat een wekker die langer dan dit geleden
/// had moeten afgaan niet meer af.
const MISSED_MINUTES: i64 = 30;
/// Hoeveel maanden de kalender terug en vooruit gaat.
const MONTHS_AROUND: i32 = 12;
const NAME_MAX: usize = 16;
const MAX_DAYS: i32 = 365;

// Vaste hoogtes, vermenigvuldigd met de schaal van het scherm.
const HEADER: f32 = 46.0;
const TABS: f32 = 60.0;
const DAY_MIN: f32 = 196.0;

/// 1 voor een venster van 480 × 860, groter op een scherp telefoonscherm.
fn scale(w: f32, h: f32) -> f32 {
    (w / 480.0).min(h / 860.0).max(0.4)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Calendar,
    Alarms,
}

/// Wat er getypt werd op een echt toetsenbord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Char(char),
    Backspace,
    Enter,
    Escape,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Tab(Tab),
    Month(i32),
    Today,
    Select(NaiveDate),
    /// Eén dag van één wekker uit- of weer aanzetten.
    ToggleDay(u64, NaiveDate),
    New,
    Edit(u64),
    /// Een hele wekker uit- of aanzetten.
    Switch(u64),
    Color(usize),
    Hour(i32),
    Minute(i32),
    Start(i64),
    Days(i32),
    RepeatUnit(Option<Unit>),
    Every(i32),
    Save,
    Cancel,
    Delete,
    Stop,
    Snooze,
    /// Tik op het naamvak: op een gsm opent dat het toetsenbord van het toestel.
    AskName,
    Share,
    /// Een nieuw geluidsbestand opladen.
    PickSound,
    /// Een geluid uit de lijst (`None`: het wekkergeluid van het toestel).
    ChooseSound(Option<usize>),
    RingSeconds(i32),
}

/// Iets wat alleen het platform kan (Android): het scherm vraagt, `lib.rs` voert uit.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    AskName(String),
    Share,
    PickSound,
    /// Een geluid even laten horen; leeg is het wekkergeluid van het toestel.
    Preview(String),
}

/// Een wekker die bewerkt wordt. Pas bij "Bewaren" komt hij in de lijst.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub alarm: Alarm,
    pub new: bool,
    /// Eén keer op "Verwijderen" getikt; nog eens tikken verwijdert echt.
    pub confirm_delete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ringing {
    pub id: u64,
    pub since: NaiveDateTime,
}

#[derive(Clone, Debug)]
struct Hit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    action: Action,
}

impl Hit {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

pub struct Ui {
    pub data: Data,
    pub tab: Tab,
    /// De eerste dag van de getoonde maand.
    pub month: NaiveDate,
    pub selected: NaiveDate,
    pub now: NaiveDateTime,
    last_check: NaiveDateTime,
    pub draft: Option<Draft>,
    pub ringing: Option<Ringing>,
    /// Welke wekker sluimert, en tot wanneer.
    pub snooze: Option<(u64, NaiveDateTime)>,
    /// De wekkers zijn veranderd en moeten bewaard worden.
    pub dirty: bool,
    /// Gaat de wekker in dit programma zelf af? Op Android doet het systeem dat, ook als
    /// de app dicht is.
    pub rings_itself: bool,
    /// Toon "Deel deze app".
    pub can_share: bool,
    /// Toon de keuze van een eigen geluid.
    pub can_pick_sound: bool,
    /// Toon de Belgische feestdagen in de kalender.
    pub holidays: bool,
    /// Wat de statusbalk bovenaan en de navigatie onderaan innemen, in pixels.
    pub insets: (f32, f32),
    /// Vragen aan het platform, opgehaald na elke tik.
    pub requests: Vec<Request>,
    hits: Vec<Hit>,
}

impl Ui {
    pub fn new(data: Data, now: NaiveDateTime) -> Self {
        let today = now.date();
        Ui {
            data: data.fixed(today),
            tab: Tab::Calendar,
            month: schedule::first_of_month(today),
            selected: today,
            now,
            last_check: now,
            draft: None,
            ringing: None,
            snooze: None,
            dirty: false,
            rings_itself: true,
            can_share: false,
            can_pick_sound: false,
            holidays: false,
            insets: (0.0, 0.0),
            requests: Vec::new(),
            hits: Vec::new(),
        }
    }

    fn today(&self) -> NaiveDate {
        self.now.date()
    }

    /// De naam van de feestdag op die dag, als feestdagen aanstaan.
    pub fn holiday(&self, date: NaiveDate) -> Option<&'static str> {
        if self.holidays {
            holidays::belgian(date)
        } else {
            None
        }
    }

    pub fn alarm(&self, id: u64) -> Option<&Alarm> {
        self.data.alarms.iter().find(|alarm| alarm.id == id)
    }

    fn alarm_mut(&mut self, id: u64) -> Option<&mut Alarm> {
        self.data.alarms.iter_mut().find(|alarm| alarm.id == id)
    }

    fn month_range(&self) -> (NaiveDate, NaiveDate) {
        let base = schedule::first_of_month(self.today());
        (schedule::add_months(base, -MONTHS_AROUND), schedule::add_months(base, MONTHS_AROUND))
    }

    fn clamp_month(&self, month: NaiveDate) -> NaiveDate {
        let (first, last) = self.month_range();
        month.clamp(first, last)
    }

    fn day_word(&self, date: NaiveDate) -> String {
        let today = self.today();
        if date == today {
            t("vandaag", "today").to_string()
        } else if Some(date) == today.succ_opt() {
            t("morgen", "tomorrow").to_string()
        } else {
            schedule::short_date(date)
        }
    }

    /// De eerste kleur die nog geen wekker heeft.
    fn free_color(&self) -> Rgb {
        PALETTE
            .iter()
            .copied()
            .find(|color| !self.data.alarms.iter().any(|alarm| alarm.color == *color))
            .unwrap_or(PALETTE[self.data.alarms.len() % PALETTE.len()])
    }

    /// De klok tikt. Zet de wekker aan als het tijd is. Geeft `true` als het scherm
    /// opnieuw getekend moet worden.
    pub fn tick(&mut self, now: NaiveDateTime) -> bool {
        let before = self.now;
        self.now = now;
        let from = self.last_check.max(now - TimeDelta::minutes(MISSED_MINUTES));
        self.last_check = now;
        let new_minute = (before.date(), before.hour(), before.minute()) != (now.date(), now.hour(), now.minute());
        if !self.rings_itself {
            return new_minute;
        }

        if let Some(ringing) = self.ringing {
            let seconds = self.alarm(ringing.id).map_or(schedule::RING_SECONDS_MAX, |alarm| alarm.ring_seconds);
            if now - ringing.since >= TimeDelta::seconds(i64::from(seconds)) {
                self.ringing = None;
                return true;
            }
            return new_minute;
        }
        if let Some((id, until)) = self.snooze {
            if now >= until {
                self.snooze = None;
                if self.alarm(id).is_some() {
                    self.ringing = Some(Ringing { id, since: now });
                }
                return true;
            }
        }
        if let Some(id) = schedule::due(&self.data.alarms, from, now) {
            self.snooze = None;
            self.ringing = Some(Ringing { id, since: now });
            return true;
        }
        new_minute
    }

    /// Wat er op dit punt staat, volgens de laatste keer tekenen.
    pub fn action_at(&self, x: f32, y: f32) -> Option<Action> {
        self.hits.iter().rev().find(|hit| hit.contains(x, y)).map(|hit| hit.action.clone())
    }

    pub fn tap(&mut self, x: f32, y: f32) -> bool {
        match self.action_at(x, y) {
            Some(action) => {
                self.act(action);
                true
            }
            None => false,
        }
    }

    /// Scrollen of vegen op de kalender: een maand verder of terug.
    pub fn scroll(&mut self, months: i32) -> bool {
        if self.ringing.is_some() || self.draft.is_some() || self.tab != Tab::Calendar {
            return false;
        }
        let before = self.month;
        self.month = self.clamp_month(schedule::add_months(self.month, months));
        self.month != before
    }

    /// Typen gaat altijd naar de naam in het bewerkscherm.
    pub fn typed(&mut self, key: Typed) -> bool {
        if self.ringing.is_some() || self.draft.is_none() {
            return false;
        }
        match key {
            Typed::Enter => self.act(Action::Save),
            Typed::Escape => self.act(Action::Cancel),
            Typed::Backspace => self.edit(|alarm| {
                alarm.name.pop();
            }),
            Typed::Char(ch) => self.edit(|alarm| {
                if alarm.name.chars().count() < NAME_MAX {
                    alarm.name.push(ch);
                }
            }),
        }
        true
    }

    /// De naam die op het toetsenbord van de gsm getypt werd.
    pub fn set_name(&mut self, name: &str) {
        let name: String = name.trim().chars().take(NAME_MAX).collect();
        self.edit(move |alarm| alarm.name = name);
    }

    /// Een geluidsbestand dat net op de gsm opgeladen werd: het komt in de lijst, zodat
    /// het later met één tik te kiezen is, en wordt meteen gekozen.
    pub fn set_sound(&mut self, uri: &str, name: &str) {
        let sound = Sound { uri: uri.to_string(), name: name.to_string() };
        if !self.data.sounds.iter().any(|known| known.uri == sound.uri) {
            self.data.sounds.push(sound.clone());
            self.dirty = true;
        }
        self.edit(move |alarm| alarm.sound = Some(sound));
    }

    /// De terugknop. `false` als er niets meer terug te gaan is; dan mag de app weg.
    pub fn back(&mut self) -> bool {
        if self.ringing.is_some() {
            // Eerst kiezen: stop of sluimer.
            return true;
        }
        if self.draft.is_some() {
            self.act(Action::Cancel);
            return true;
        }
        if self.tab != Tab::Calendar {
            self.tab = Tab::Calendar;
            return true;
        }
        false
    }

    fn edit(&mut self, change: impl FnOnce(&mut Alarm)) {
        if let Some(draft) = &mut self.draft {
            change(&mut draft.alarm);
        }
    }

    pub fn act(&mut self, action: Action) {
        if action != Action::Delete {
            if let Some(draft) = &mut self.draft {
                draft.confirm_delete = false;
            }
        }
        match action {
            Action::Tab(tab) => {
                self.tab = tab;
                self.draft = None;
            }
            Action::Month(n) => self.month = self.clamp_month(schedule::add_months(self.month, n)),
            Action::Today => {
                self.selected = self.today();
                self.month = schedule::first_of_month(self.selected);
            }
            Action::Select(date) => {
                self.selected = date;
                self.month = self.clamp_month(schedule::first_of_month(date));
            }
            Action::ToggleDay(id, date) => {
                if let Some(alarm) = self.alarm_mut(id) {
                    alarm.toggle_day(date);
                    self.dirty = true;
                }
            }
            Action::New => {
                let start = if self.tab == Tab::Calendar { self.selected } else { self.today() };
                let alarm = Alarm::new("", self.free_color(), start);
                self.draft = Some(Draft { alarm, new: true, confirm_delete: false });
            }
            Action::Edit(id) => {
                if let Some(alarm) = self.alarm(id) {
                    self.draft = Some(Draft { alarm: alarm.clone(), new: false, confirm_delete: false });
                }
            }
            Action::Switch(id) => {
                if let Some(alarm) = self.alarm_mut(id) {
                    alarm.on = !alarm.on;
                    self.dirty = true;
                }
            }
            Action::Color(i) => self.edit(|alarm| alarm.color = PALETTE[i % PALETTE.len()]),
            Action::Hour(n) => self.edit(|alarm| alarm.hour = (i32::from(alarm.hour) + n).rem_euclid(24) as u8),
            Action::Minute(n) => self.edit(|alarm| alarm.minute = (i32::from(alarm.minute) + n).rem_euclid(60) as u8),
            Action::Start(n) => self.edit(|alarm| alarm.start = alarm.start + TimeDelta::days(n)),
            Action::Days(n) => self.edit(|alarm| alarm.days = (alarm.days as i32 + n).clamp(1, MAX_DAYS) as u32),
            Action::RepeatUnit(unit) => self.edit(|alarm| {
                let repeat = unit.map(|unit| match alarm.repeat {
                    Some(repeat) if repeat.unit == unit => repeat,
                    _ => Repeat { every: default_every(alarm.days, unit), unit },
                });
                alarm.repeat = repeat;
            }),
            Action::Every(n) => self.edit(|alarm| {
                if let Some(repeat) = &mut alarm.repeat {
                    repeat.every = (repeat.every as i32 + n).clamp(1, 99) as u32;
                }
            }),
            Action::Save => self.save(),
            Action::Cancel => self.draft = None,
            Action::Delete => self.delete(),
            Action::Stop => {
                self.ringing = None;
                self.snooze = None;
            }
            Action::Snooze => {
                if let Some(ringing) = self.ringing.take() {
                    self.snooze = Some((ringing.id, self.now + TimeDelta::minutes(SNOOZE_MINUTES)));
                }
            }
            Action::AskName => {
                if let Some(draft) = &self.draft {
                    self.requests.push(Request::AskName(draft.alarm.name.clone()));
                }
            }
            Action::Share => self.requests.push(Request::Share),
            Action::PickSound => {
                if self.draft.is_some() {
                    self.requests.push(Request::PickSound);
                }
            }
            Action::ChooseSound(choice) => {
                if self.draft.is_some() {
                    let sound = choice.and_then(|i| self.data.sounds.get(i).cloned());
                    let uri = sound.as_ref().map_or(String::new(), |sound| sound.uri.clone());
                    self.edit(move |alarm| alarm.sound = sound);
                    self.requests.push(Request::Preview(uri));
                }
            }
            Action::RingSeconds(n) => self.edit(|alarm| {
                let seconds = alarm.ring_seconds as i32 + n;
                alarm.ring_seconds =
                    seconds.clamp(schedule::RING_SECONDS_MIN as i32, schedule::RING_SECONDS_MAX as i32) as u32;
            }),
        }
    }

    fn save(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        let mut alarm = draft.alarm;
        alarm.name = alarm.name.trim().to_string();
        if alarm.name.is_empty() {
            alarm.name = t("Wekker", "Alarm").to_string();
        }
        if draft.new {
            alarm.id = self.data.next_id;
            self.data.next_id += 1;
            self.data.alarms.push(alarm);
        } else if let Some(slot) = self.alarm_mut(alarm.id) {
            *slot = alarm;
        }
        self.dirty = true;
    }

    fn delete(&mut self) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        if !draft.confirm_delete {
            draft.confirm_delete = true;
            return;
        }
        let id = draft.alarm.id;
        self.data.alarms.retain(|alarm| alarm.id != id);
        if self.snooze.is_some_and(|(snoozing, _)| snoozing == id) {
            self.snooze = None;
        }
        self.draft = None;
        self.dirty = true;
    }

    // ---- Tekenen ----

    pub fn draw(&mut self, pix: &mut Pixmap, text: &mut Text) {
        let (w, full) = (pix.width() as f32, pix.height() as f32);
        // Alles wordt getekend tussen de statusbalk en de navigatie; die randen krijgen
        // alleen de kleur van de balk ernaast.
        let top = self.insets.0.clamp(0.0, full / 4.0);
        let bottom = self.insets.1.clamp(0.0, full / 4.0);
        let h = full - top - bottom;
        let mut hits = std::mem::take(&mut self.hits);
        hits.clear();
        let mut pen = Pen { s: scale(w, h), top, bottom, pix, text, hits: &mut hits };
        pen.fill(BG);
        if let Some(ringing) = &self.ringing {
            self.draw_ringing(&mut pen, w, h, ringing);
        } else if let Some(draft) = &self.draft {
            self.draw_editor(&mut pen, w, h, draft);
        } else {
            self.draw_header(&mut pen, w);
            match self.tab {
                Tab::Calendar => self.draw_calendar(&mut pen, w, h),
                Tab::Alarms => self.draw_alarms(&mut pen, w, h),
            }
            self.draw_tabs(&mut pen, w, h);
        }
        self.hits = hits;
    }

    /// Bovenaan: wanneer de volgende wekker afgaat.
    fn draw_header(&self, pen: &mut Pen, w: f32) {
        let s = pen.s;
        let h = HEADER * s;
        pen.rect(0.0, -pen.top, w, h + pen.top, PANEL);
        let (dot, left, right) = if let Some((id, until)) = self.snooze {
            let color = self.alarm(id).map_or(ACCENT, |alarm| alarm.color);
            (color, format!("{} {}", t("Sluimert tot", "Snoozing until"), schedule::hhmm(until.time())), String::new())
        } else if let Some((at, alarm)) = schedule::next_ring(&self.data.alarms, self.now) {
            let left = format!("{} {} · {}", self.day_word(at.date()), schedule::hhmm(at.time()), alarm.name);
            (alarm.color, left, schedule::until(at - self.now))
        } else {
            (FAINT, t("Geen wekker gepland", "No alarm set").to_string(), String::new())
        };
        pen.circle(22.0 * s, h / 2.0, 6.0 * s, dot);
        let right_w = pen.width(&right, 13.0 * s, false);
        pen.text_mid(&right, w - 16.0 * s, 0.0, h, 13.0 * s, MUTED, Align::Right, false);
        let left = pen.fit(&left, 15.0 * s, true, w - 36.0 * s - 16.0 * s - right_w - 12.0 * s, true);
        pen.text_mid(&left, 36.0 * s, 0.0, h, 15.0 * s, INK, Align::Left, true);
    }

    fn draw_tabs(&self, pen: &mut Pen, w: f32, h: f32) {
        let s = pen.s;
        let th = TABS * s;
        let y = h - th;
        pen.rect(0.0, y, w, th + pen.bottom, PANEL);
        let tabs = [(Tab::Calendar, t("Kalender", "Calendar")), (Tab::Alarms, t("Wekkers", "Alarms"))];
        for (i, (tab, label)) in tabs.into_iter().enumerate() {
            let x = i as f32 * w / 2.0;
            let active = self.tab == tab;
            if active {
                pen.rect(x + w * 0.125, y, w * 0.25, 3.0 * s, ACCENT);
            }
            pen.text_mid(label, x + w / 4.0, y, th, 16.0 * s, if active { ACCENT } else { MUTED }, Align::Center, true);
            pen.hit(x, y, w / 2.0, th, Action::Tab(tab));
        }
    }

    fn draw_calendar(&self, pen: &mut Pen, w: f32, h: f32) {
        let s = pen.s;
        let today = self.today();
        let (first, last) = self.month_range();
        let top = HEADER * s;
        let bar = 52.0 * s;

        // De maand, met pijltjes en "Vandaag".
        pen.icon_button(8.0 * s, top + 6.0 * s, 44.0 * s, 40.0 * s, Icon::Left, self.month > first, Action::Month(-1));
        pen.icon_button(w - 52.0 * s, top + 6.0 * s, 44.0 * s, 40.0 * s, Icon::Right, self.month < last, Action::Month(1));
        let title = schedule::month_title(self.month);
        let title_w = pen.width(&title, 20.0 * s, true);
        let mut title_x = w / 2.0;
        if self.month != schedule::first_of_month(today) || self.selected != today {
            let bw = 84.0 * s;
            let bx = w - 60.0 * s - bw;
            pen.button(bx, top + 11.0 * s, bw, 30.0 * s, t("Vandaag", "Today"), 13.0 * s, RAISED, ACCENT, Action::Today);
            // Een lange maand schuift wat naar links, weg van de knop.
            title_x = title_x.min(bx - 8.0 * s - title_w / 2.0).max(60.0 * s + title_w / 2.0);
        }
        pen.text_mid(&title, title_x, top, bar, 20.0 * s, INK, Align::Center, true);

        // Ma tot zo.
        let margin = 6.0 * s;
        let cw = (w - 2.0 * margin) / 7.0;
        let wy = top + bar;
        for (i, name) in schedule::weekdays_short().iter().enumerate() {
            let color = if i >= 5 { mix(ACCENT, MUTED, 0.35) } else { MUTED };
            pen.text_mid(name, margin + cw * (i as f32 + 0.5), wy, 22.0 * s, 12.0 * s, color, Align::Center, false);
        }

        // Zes weken, zodat de kalender niet verspringt van maand tot maand.
        let grid = wy + 22.0 * s;
        let tabs = h - TABS * s;
        let ch = ((tabs - grid - DAY_MIN * s) / 6.0).clamp(36.0 * s, 104.0 * s);
        let start = self.month - TimeDelta::days(i64::from(self.month.weekday().num_days_from_monday()));
        let shown: Vec<&Alarm> = self.data.alarms.iter().filter(|alarm| alarm.on).collect();
        for i in 0..42 {
            let date = start + TimeDelta::days(i);
            let (x, y) = (margin + (i % 7) as f32 * cw, grid + (i / 7) as f32 * ch);
            self.draw_cell(pen, x, y, cw, ch, date, &shown);
            pen.hit(x, y, cw, ch, Action::Select(date));
        }

        let py = grid + 6.0 * ch + 4.0 * s;
        self.draw_day(pen, py, w, tabs - py);
    }

    /// Eén dag in de kalender: het nummer, en per wekker een gekleurd balkje met de naam.
    fn draw_cell(&self, pen: &mut Pen, x: f32, y: f32, w: f32, h: f32, date: NaiveDate, alarms: &[&Alarm]) {
        let s = pen.s;
        let inside = date.month() == self.month.month();
        let today = date == self.today();
        if date == self.selected {
            pen.round(x + 1.0 * s, y + 1.0 * s, w - 2.0 * s, h - 2.0 * s, 7.0 * s, RAISED);
        }
        if today {
            pen.outline(x + 1.5 * s, y + 1.5 * s, w - 3.0 * s, h - 3.0 * s, 7.0 * s, 2.0 * s, ACCENT);
        }
        let holiday = self.holiday(date).is_some();
        let number = match (today, holiday, inside) {
            (true, _, _) => ACCENT,
            (false, true, true) => HOLIDAY,
            (false, true, false) => mix(HOLIDAY, BG, 0.5),
            (false, false, true) => INK,
            (false, false, false) => FAINT,
        };
        let label = date.day().to_string();
        pen.text(&label, x + 6.0 * s, y + 16.0 * s, 13.0 * s, number, Align::Left, today || holiday);
        if holiday {
            // Een bolletje naast het nummer: ook te zien als de dag vandaag is.
            let after = x + 6.0 * s + pen.width(&label, 13.0 * s, true) + 5.0 * s;
            pen.circle(after, y + 11.0 * s, 2.5 * s, if inside { HOLIDAY } else { mix(HOLIDAY, BG, 0.5) });
        }

        let here: Vec<&&Alarm> = alarms.iter().filter(|alarm| alarm.in_period(date)).collect();
        let (bh, gap) = (15.0 * s, 2.0 * s);
        let room = (((h - 23.0 * s) / (bh + gap)).floor() as usize).max(1);
        for (k, alarm) in here.iter().enumerate() {
            let by = y + 21.0 * s + k as f32 * (bh + gap);
            if k + 1 == room && here.len() > room {
                pen.text_mid(&format!("+{}", here.len() - k), x + w / 2.0, by, bh, 11.0 * s, MUTED, Align::Center, true);
                break;
            }
            let off = alarm.off.contains(&date);
            let mut color = if off { mix(alarm.color, BG, 0.72) } else { alarm.color };
            if !inside {
                color = mix(color, BG, 0.45);
            }
            let (bx, bw) = (x + 3.0 * s, w - 6.0 * s);
            pen.round(bx, by, bw, bh, 4.0 * s, color);
            let label = pen.fit(&alarm.name, 10.5 * s, true, bw - 6.0 * s, false);
            pen.text_mid(&label, bx + 3.0 * s, by, bh, 10.5 * s, if off { MUTED } else { ink_on(color) }, Align::Left, true);
            if off {
                pen.line(bx + 2.0 * s, by + bh / 2.0, bx + bw - 2.0 * s, by + bh / 2.0, 1.5 * s, MUTED);
            }
        }
    }

    /// Onder de kalender: de gekozen dag, met per wekker een schakelaar voor die dag.
    fn draw_day(&self, pen: &mut Pen, y: f32, w: f32, h: f32) {
        let s = pen.s;
        let m = 16.0 * s;
        let date = self.selected;
        pen.rect(0.0, y, w, h, PANEL);

        let mut title = schedule::long_date(date);
        if date.year() != self.today().year() {
            title = format!("{title} {}", date.year());
        }
        // De feestdag op een eigen regel: naast de datum is er te weinig plaats.
        let holiday = self.holiday(date);
        let extra = if holiday.is_some() { 20.0 * s } else { 0.0 };
        if let Some(name) = holiday {
            pen.text(name, m, y + 52.0 * s, 13.5 * s, HOLIDAY, Align::Left, true);
        }
        let bw = 104.0 * s;
        let title = pen.fit(&title, 16.0 * s, true, w - 2.0 * m - bw - 8.0 * s, true);
        pen.text(&title, m, y + 30.0 * s, 16.0 * s, INK, Align::Left, true);
        pen.button(w - m - bw, y + 10.0 * s, bw, 30.0 * s, t("+ Wekker", "+ Alarm"), 13.0 * s, RAISED, ACCENT, Action::New);

        let list: Vec<&Alarm> = self.data.alarms.iter().filter(|alarm| alarm.on && alarm.in_period(date)).collect();
        if list.is_empty() {
            pen.text(t("Geen wekker op deze dag.", "No alarm on this day."), m, y + 70.0 * s + extra, 14.0 * s, MUTED, Align::Left, false);
            return;
        }
        let row = 46.0 * s;
        let toggle_w = 52.0 * s;
        let mut ry = y + 46.0 * s + extra;
        for (i, alarm) in list.iter().enumerate() {
            if ry + row > y + h {
                let rest = more(list.len() - i);
                pen.text(&rest, w - m, y + h - 6.0 * s, 12.0 * s, MUTED, Align::Right, false);
                break;
            }
            let off = alarm.off.contains(&date);
            pen.hit(0.0, ry, w, row, Action::ToggleDay(alarm.id, date));
            pen.circle(m + 7.0 * s, ry + row / 2.0, 7.0 * s, if off { mix(alarm.color, PANEL, 0.6) } else { alarm.color });
            let name = pen.fit(&alarm.name, 15.0 * s, true, w - 2.0 * m - 24.0 * s - toggle_w - 12.0 * s, true);
            pen.text(&name, m + 24.0 * s, ry + 20.0 * s, 15.0 * s, if off { MUTED } else { INK }, Align::Left, true);
            let sub = if off {
                t("uitgezet voor deze dag", "switched off for this day").to_string()
            } else {
                format!("{} {}", t("gaat af om", "rings at"), alarm.hhmm())
            };
            pen.text(&sub, m + 24.0 * s, ry + 38.0 * s, 12.5 * s, MUTED, Align::Left, false);
            pen.toggle(w - m - toggle_w, ry + (row - 28.0 * s) / 2.0, !off, alarm.color);
            ry += row;
        }
    }

    fn draw_alarms(&self, pen: &mut Pen, w: f32, h: f32) {
        let s = pen.s;
        let m = 12.0 * s;
        let top = HEADER * s;
        pen.text(t("Wekkers", "Alarms"), 16.0 * s, top + 38.0 * s, 22.0 * s, INK, Align::Left, true);
        if self.can_share {
            let bw = 140.0 * s;
            pen.button(w - 16.0 * s - bw, top + 14.0 * s, bw, 32.0 * s, t("Deel deze app", "Share this app"), 13.0 * s, RAISED, ACCENT, Action::Share);
        }

        let add_h = 50.0 * s;
        let add_y = h - TABS * s - add_h - 10.0 * s;
        pen.button(16.0 * s, add_y, w - 32.0 * s, add_h, t("+ Nieuwe wekker", "+ New alarm"), 17.0 * s, ACCENT, ink_on(ACCENT), Action::New);

        let row = 76.0 * s;
        let mut y = top + 54.0 * s;
        if self.data.alarms.is_empty() {
            pen.text(t("Nog geen wekkers.", "No alarms yet."), w / 2.0, y + 50.0 * s, 16.0 * s, MUTED, Align::Center, false);
            pen.text(t("Maak er een met de knop hieronder.", "Create one with the button below."), w / 2.0, y + 76.0 * s, 14.0 * s, MUTED, Align::Center, false);
            return;
        }
        for (i, alarm) in self.data.alarms.iter().enumerate() {
            if y + row > add_y - 4.0 * s {
                let rest = format!("{} …", more(self.data.alarms.len() - i));
                pen.text(&rest, w / 2.0, add_y - 10.0 * s, 13.0 * s, MUTED, Align::Center, false);
                break;
            }
            let (card_x, card_w) = (m, w - 2.0 * m);
            pen.round(card_x, y + 4.0 * s, card_w, row - 8.0 * s, 12.0 * s, PANEL);
            pen.hit(card_x, y + 4.0 * s, card_w, row - 8.0 * s, Action::Edit(alarm.id));

            let color = if alarm.on { alarm.color } else { mix(alarm.color, PANEL, 0.6) };
            let ink = if alarm.on { INK } else { MUTED };
            let (cx, cy) = (card_x + 32.0 * s, y + row / 2.0);
            pen.circle(cx, cy, 20.0 * s, color);
            pen.text_mid(&alarm.initials(), cx, cy - 20.0 * s, 40.0 * s, 14.0 * s, ink_on(color), Align::Center, true);

            let switch_x = card_x + card_w - 14.0 * s - 52.0 * s;
            pen.toggle(switch_x, cy - 14.0 * s, alarm.on, alarm.color);
            pen.hit(switch_x - 8.0 * s, cy - 22.0 * s, 68.0 * s, 44.0 * s, Action::Switch(alarm.id));

            let time = alarm.hhmm();
            let time_right = switch_x - 14.0 * s;
            let time_w = pen.width(&time, 24.0 * s, true);
            pen.text(&time, time_right, cy + 9.0 * s, 24.0 * s, ink, Align::Right, true);

            let tx = cx + 34.0 * s;
            let max = time_right - time_w - 10.0 * s - tx;
            let name = pen.fit(&alarm.name, 17.0 * s, true, max, true);
            pen.text(&name, tx, cy - 3.0 * s, 17.0 * s, ink, Align::Left, true);
            let summary = pen.fit(&schedule::summary(alarm), 12.5 * s, false, max, true);
            pen.text(&summary, tx, cy + 17.0 * s, 12.5 * s, MUTED, Align::Left, false);
            y += row;
        }
    }

    fn draw_editor(&self, pen: &mut Pen, w: f32, h: f32, draft: &Draft) {
        let s = pen.s;
        let m = 16.0 * s;
        let alarm = &draft.alarm;
        pen.rect(0.0, -pen.top, w, 56.0 * s + pen.top, PANEL);
        let title = if draft.new { t("Nieuwe wekker", "New alarm") } else { t("Wekker aanpassen", "Edit alarm") };
        pen.text(title, m, 36.0 * s, 19.0 * s, INK, Align::Left, true);
        let mut y = 66.0 * s;

        // Naam: typen op het toetsenbord; op een gsm opent een tik het toetsenbord.
        pen.label(t("Naam", "Name"), m, y);
        let (fy, fh) = (y + 20.0 * s, 44.0 * s);
        pen.hit(m, fy, w - 2.0 * m, fh, Action::AskName);
        pen.round(m, fy, w - 2.0 * m, fh, 10.0 * s, RAISED);
        pen.outline(m, fy, w - 2.0 * m, fh, 10.0 * s, 1.5 * s, alarm.color);
        if alarm.name.is_empty() {
            let hint = t("typ een naam, bv. Vroege", "type a name, e.g. Early shift");
            pen.text_mid(hint, m + 12.0 * s, fy, fh, 16.0 * s, FAINT, Align::Left, false);
        } else {
            pen.text_mid(&format!("{}|", alarm.name), m + 12.0 * s, fy, fh, 17.0 * s, INK, Align::Left, false);
        }
        y += 72.0 * s;

        // Kleur.
        pen.label(t("Kleur", "Colour"), m, y);
        let step = (w - 2.0 * m) / PALETTE.len() as f32;
        let cy = y + 42.0 * s;
        let r = (step * 0.36).min(17.0 * s);
        for (i, color) in PALETTE.iter().enumerate() {
            let cx = m + step * (i as f32 + 0.5);
            if *color == alarm.color {
                pen.circle(cx, cy, r + 4.0 * s, INK);
                pen.circle(cx, cy, r + 2.0 * s, BG);
            }
            pen.circle(cx, cy, r, *color);
            pen.hit(cx - step / 2.0, cy - 22.0 * s, step, 44.0 * s, Action::Color(i));
        }
        y += 70.0 * s;

        // Uur: [−] 06 [+] : [−] 00 [+]
        pen.label(t("Uur", "Time"), m, y);
        let (row_y, bh, bw, num, colon, gap) = (y + 20.0 * s, 46.0 * s, 46.0 * s, 58.0 * s, 22.0 * s, 6.0 * s);
        let mut x = (w - (4.0 * bw + 2.0 * num + colon + 4.0 * gap)) / 2.0;
        pen.icon_button(x, row_y, bw, bh, Icon::Minus, true, Action::Hour(-1));
        x += bw + gap;
        pen.text_mid(&format!("{:02}", alarm.hour), x + num / 2.0, row_y, bh, 30.0 * s, INK, Align::Center, true);
        x += num + gap;
        pen.icon_button(x, row_y, bw, bh, Icon::Plus, true, Action::Hour(1));
        x += bw;
        pen.text_mid(":", x + colon / 2.0, row_y, bh, 30.0 * s, INK, Align::Center, true);
        x += colon;
        pen.icon_button(x, row_y, bw, bh, Icon::Minus, true, Action::Minute(-5));
        x += bw + gap;
        pen.text_mid(&format!("{:02}", alarm.minute), x + num / 2.0, row_y, bh, 30.0 * s, INK, Align::Center, true);
        x += num + gap;
        pen.icon_button(x, row_y, bw, bh, Icon::Plus, true, Action::Minute(5));
        y += 72.0 * s;

        // Eerste dag: [−7] [‹] datum [›] [+7]
        pen.label(t("Eerste dag", "First day"), m, y);
        let (row_y, bh, bw, gap) = (y + 20.0 * s, 44.0 * s, 48.0 * s, 6.0 * s);
        let date_w = w - 2.0 * m - 4.0 * bw - 4.0 * gap;
        let mut x = m;
        pen.button(x, row_y, bw, bh, "−7", 15.0 * s, RAISED, INK, Action::Start(-7));
        x += bw + gap;
        pen.icon_button(x, row_y, bw, bh, Icon::Left, true, Action::Start(-1));
        x += bw + gap;
        let date = pen.fit(&schedule::short_date_year(alarm.start), 17.0 * s, true, date_w, false);
        pen.text_mid(&date, x + date_w / 2.0, row_y, bh, 17.0 * s, INK, Align::Center, true);
        x += date_w + gap;
        pen.icon_button(x, row_y, bw, bh, Icon::Right, true, Action::Start(1));
        x += bw + gap;
        pen.button(x, row_y, bw, bh, "+7", 15.0 * s, RAISED, INK, Action::Start(7));
        y += 72.0 * s;

        // Periode.
        pen.label(t("Hoeveel dagen na elkaar", "Days in a row"), m, y);
        pen.stepper(w / 2.0, y + 20.0 * s, &schedule::days_word(i64::from(alarm.days)), Action::Days(-1), Action::Days(1));
        y += 72.0 * s;

        // Herhalen.
        pen.label(t("Herhalen", "Repeat"), m, y);
        let (chip_y, chip_h, gap) = (y + 20.0 * s, 40.0 * s, 8.0 * s);
        let chip_w = (w - 2.0 * m - 2.0 * gap) / 3.0;
        let chips = [
            (t("Nooit", "Never"), None),
            (t("Per dagen", "In days"), Some(Unit::Days)),
            (t("Per weken", "In weeks"), Some(Unit::Weeks)),
        ];
        for (i, (label, unit)) in chips.into_iter().enumerate() {
            let chosen = alarm.repeat.map(|repeat| repeat.unit) == unit;
            let (fill, ink) = if chosen { (ACCENT, ink_on(ACCENT)) } else { (RAISED, INK) };
            let x = m + i as f32 * (chip_w + gap);
            pen.button(x, chip_y, chip_w, chip_h, label, 15.0 * s, fill, ink, Action::RepeatUnit(unit));
        }
        y += 66.0 * s;
        if let Some(repeat) = alarm.repeat {
            pen.stepper(w / 2.0, y, &schedule::every_word(repeat), Action::Every(-1), Action::Every(1));
            y += 54.0 * s;
        }

        // Geluid: het wekkergeluid van de gsm, elk opgeladen geluid (mp3, m4a, ogg, wav…),
        // en een nieuw opladen.
        // Alleen op de gsm.
        if self.can_pick_sound {
            pen.label(t("Geluid", "Sound"), m, y);
            let chosen = alarm.sound.as_ref().map(|sound| sound.uri.as_str());
            let mut chips: Vec<(String, bool, Action)> = vec![(t("Standaard", "Default").to_string(), chosen.is_none(), Action::ChooseSound(None))];
            for (i, sound) in self.data.sounds.iter().enumerate() {
                chips.push((sound.name.clone(), chosen == Some(sound.uri.as_str()), Action::ChooseSound(Some(i))));
            }
            chips.push((t("+ geluid toevoegen", "+ Add sound").to_string(), false, Action::PickSound));
            y = pen.chips(m, y + 20.0 * s, w - 2.0 * m, &chips) + 10.0 * s;
        }

        // Hoelang bellen.
        pen.label(t("Hoelang bellen", "Ring for"), m, y);
        let seconds = format!("{} {}", alarm.ring_seconds, t("seconden", "seconds"));
        pen.stepper(w / 2.0, y + 20.0 * s, &seconds, Action::RingSeconds(-5), Action::RingSeconds(5));
        y += 72.0 * s;

        // Uitleg in gewone woorden, en een waarschuwing als het niet klopt.
        for line in pen.wrap(&schedule::describe(alarm), 14.0 * s, w - 2.0 * m) {
            pen.text(&line, m, y + 16.0 * s, 14.0 * s, MUTED, Align::Left, false);
            y += 20.0 * s;
        }
        if alarm.repeat.is_some_and(|repeat| repeat.cycle_days() < i64::from(alarm.days)) {
            let warning = t(
                "Let op: de herhaling is korter dan het aantal dagen, dus hij gaat elke dag af.",
                "Note: the repeat is shorter than the number of days, so it rings every day.",
            );
            for line in pen.wrap(warning, 14.0 * s, w - 2.0 * m) {
                pen.text(&line, m, y + 18.0 * s, 14.0 * s, RED, Align::Left, false);
                y += 20.0 * s;
            }
        }

        // Knoppen onderaan.
        let (bh, gap) = (50.0 * s, 8.0 * s);
        let by = h - bh - 14.0 * s;
        let count = if draft.new { 2.0 } else { 3.0 };
        let bw = (w - 2.0 * m - (count - 1.0) * gap) / count;
        let mut x = m;
        if !draft.new {
            let label = if draft.confirm_delete { t("Zeker?", "Sure?") } else { t("Verwijderen", "Delete") };
            pen.button(x, by, bw, bh, label, 16.0 * s, RAISED, RED, Action::Delete);
            x += bw + gap;
        }
        pen.button(x, by, bw, bh, t("Annuleren", "Cancel"), 16.0 * s, RAISED, INK, Action::Cancel);
        x += bw + gap;
        pen.button(x, by, bw, bh, t("Bewaren", "Save"), 16.0 * s, ACCENT, ink_on(ACCENT), Action::Save);
    }

    /// De wekker gaat af: het hele scherm in zijn kleur, met Stop en Sluimer.
    fn draw_ringing(&self, pen: &mut Pen, w: f32, h: f32, ringing: &Ringing) {
        let s = pen.s;
        let (name, color) = self.alarm(ringing.id).map_or((t("Wekker", "Alarm").to_string(), ACCENT), |alarm| (alarm.name.clone(), alarm.color));
        let pulse = self.now.second() % 2 == 0;
        pen.fill(mix(color, BLACK, if pulse { 0.55 } else { 0.7 }));
        let cy = h * 0.3;
        pen.text_mid(&schedule::hhmm(self.now.time()), w / 2.0, cy - 50.0 * s, 100.0 * s, 88.0 * s, INK, Align::Center, true);
        let name = pen.fit(&name, 30.0 * s, true, w - 32.0 * s, true);
        pen.text_mid(&name, w / 2.0, cy + 58.0 * s, 40.0 * s, 30.0 * s, INK, Align::Center, true);
        let date = schedule::long_date(self.today());
        pen.text_mid(&date, w / 2.0, cy + 100.0 * s, 30.0 * s, 17.0 * s, mix(INK, color, 0.3), Align::Center, false);

        let bw = (w - 64.0 * s).min(420.0 * s);
        let bx = (w - bw) / 2.0;
        let snooze = format!("{} {SNOOZE_MINUTES} min", t("Sluimer", "Snooze"));
        pen.button(bx, h - 236.0 * s, bw, 70.0 * s, &snooze, 22.0 * s, mix(color, BLACK, 0.3), INK, Action::Snooze);
        pen.button(bx, h - 146.0 * s, bw, 96.0 * s, "Stop", 32.0 * s, color, ink_on(color), Action::Stop);
    }
}

/// "en nog 2" / "2 more": wat niet meer op het scherm paste.
fn more(n: usize) -> String {
    match lang::get() {
        Lang::Nl => format!("en nog {n}"),
        Lang::En => format!("{n} more"),
    }
}

/// Om de hoeveel dagen of weken een nieuwe herhaling standaard begint.
fn default_every(days: u32, unit: Unit) -> u32 {
    match unit {
        Unit::Days => days + 1,
        Unit::Weeks => days.div_ceil(7) + 1,
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Plus,
    Minus,
    Left,
    Right,
}

/// Tekent en onthoudt meteen waar de knoppen staan.
///
/// Alle `y` zijn geteld vanaf de onderkant van de statusbalk (`top`); alleen de
/// tekenfuncties hieronder tellen die er nog bij.
struct Pen<'a> {
    s: f32,
    top: f32,
    bottom: f32,
    pix: &'a mut Pixmap,
    text: &'a mut Text,
    hits: &'a mut Vec<Hit>,
}

impl Pen<'_> {
    fn fill(&mut self, color: Rgb) {
        paint::fill(self.pix, color);
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        paint::rect(self.pix, x, y + self.top, w, h, color);
    }

    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgb) {
        paint::round(self.pix, x, y + self.top, w, h, r, color);
    }

    fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Rgb) {
        paint::outline(self.pix, x, y + self.top, w, h, r, width, color);
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgb) {
        paint::circle(self.pix, cx, cy + self.top, r, color);
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Rgb) {
        paint::line(self.pix, x1, y1 + self.top, x2, y2 + self.top, width, color);
    }

    /// `y` is de basislijn.
    fn text(&mut self, text: &str, x: f32, y: f32, size: f32, color: Rgb, align: Align, bold: bool) {
        self.text.draw(self.pix, text, x, y + self.top, size, color, align, bold);
    }

    /// Tekst verticaal in het midden van de strook `top` tot `top + h`.
    fn text_mid(&mut self, text: &str, x: f32, top: f32, h: f32, size: f32, color: Rgb, align: Align, bold: bool) {
        self.text(text, x, top + h / 2.0 + size * 0.36, size, color, align, bold);
    }

    fn label(&mut self, text: &str, x: f32, y: f32) {
        let size = 13.0 * self.s;
        self.text(text, x, y + size, size, MUTED, Align::Left, true);
    }

    fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        self.text.width(text, size, bold)
    }

    fn fit(&mut self, text: &str, size: f32, bold: bool, max: f32, dots: bool) -> String {
        self.text.fit(text, size, bold, max, dots)
    }

    fn wrap(&mut self, text: &str, size: f32, max: f32) -> Vec<String> {
        self.text.wrap(text, size, false, max)
    }

    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, action: Action) {
        self.hits.push(Hit { x, y: y + self.top, w, h, action });
    }

    fn button(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, size: f32, fill: Rgb, ink: Rgb, action: Action) {
        self.round(x, y, w, h, (h / 2.0).min(14.0 * self.s), fill);
        let label = self.fit(label, size, true, w - 8.0 * self.s, true);
        self.text_mid(&label, x + w / 2.0, y, h, size, ink, Align::Center, true);
        self.hit(x, y, w, h, action);
    }

    fn icon_button(&mut self, x: f32, y: f32, w: f32, h: f32, icon: Icon, enabled: bool, action: Action) {
        let s = self.s;
        self.round(x, y, w, h, 10.0 * s, if enabled { RAISED } else { PANEL });
        let color = if enabled { INK } else { FAINT };
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let size = w.min(h) * 0.42;
        let (half, lw) = (size / 2.0, 2.4 * s);
        match icon {
            Icon::Plus => {
                self.line(cx - half, cy, cx + half, cy, lw, color);
                self.line(cx, cy - half, cx, cy + half, lw, color);
            }
            Icon::Minus => self.line(cx - half, cy, cx + half, cy, lw, color),
            Icon::Left | Icon::Right => {
                let d = if matches!(icon, Icon::Left) { 1.0 } else { -1.0 };
                self.line(cx + d * size * 0.22, cy - half, cx - d * size * 0.22, cy, lw, color);
                self.line(cx - d * size * 0.22, cy, cx + d * size * 0.22, cy + half, lw, color);
            }
        }
        if enabled {
            self.hit(x, y, w, h, action);
        }
    }

    /// Knoppen naast elkaar, op zoveel regels als nodig, binnen `x` tot `x + w`. De
    /// gekozen knop is oranje. Geeft de onderkant van de laatste regel.
    fn chips(&mut self, x: f32, y: f32, w: f32, chips: &[(String, bool, Action)]) -> f32 {
        let s = self.s;
        let (h, gap, size) = (40.0 * s, 8.0 * s, 15.0 * s);
        let (mut cx, mut cy) = (x, y);
        for (label, chosen, action) in chips {
            // Breed genoeg voor de naam, maar nooit meer dan een halve regel.
            let width = (self.width(label, size, true) + 28.0 * s).clamp(72.0 * s, (w - gap) / 2.0);
            if cx > x && cx + width > x + w {
                cx = x;
                cy += h + gap;
            }
            let (fill, ink) = if *chosen { (ACCENT, ink_on(ACCENT)) } else { (RAISED, INK) };
            self.button(cx, cy, width, h, label, size, fill, ink, action.clone());
            cx += width + gap;
        }
        cy + h
    }

    /// [−] tekst [+], gecentreerd rond `cx`.
    fn stepper(&mut self, cx: f32, y: f32, label: &str, minus: Action, plus: Action) {
        let s = self.s;
        let (bw, bh, lw, gap) = (46.0 * s, 44.0 * s, 150.0 * s, 6.0 * s);
        let left = cx - lw / 2.0 - gap - bw;
        self.icon_button(left, y, bw, bh, Icon::Minus, true, minus);
        self.text_mid(label, cx, y, bh, 18.0 * s, INK, Align::Center, true);
        self.icon_button(cx + lw / 2.0 + gap, y, bw, bh, Icon::Plus, true, plus);
    }

    /// Een schakelaar van 52 × 28.
    fn toggle(&mut self, x: f32, y: f32, on: bool, color: Rgb) {
        let s = self.s;
        let (w, h) = (52.0 * s, 28.0 * s);
        self.round(x, y, w, h, h / 2.0, if on { color } else { FAINT });
        let knob = if on { x + w - h / 2.0 } else { x + h / 2.0 };
        self.circle(knob, y + h / 2.0, h / 2.0 - 3.0 * s, [255, 255, 255]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32, sec: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, sec).unwrap()
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    const SIZES: [(u32, u32); 5] = [(480, 860), (1080, 2400), (720, 1280), (1200, 800), (360, 560)];

    fn draw(ui: &mut Ui, w: u32, h: u32) {
        let mut pix = Pixmap::new(w, h).unwrap();
        ui.draw(&mut pix, &mut Text::none());
    }

    /// Tikt op de knop voor deze actie, zoals een vinger dat zou doen: in het midden.
    fn press(ui: &mut Ui, action: Action) {
        draw(ui, 480, 860);
        let hit = ui.hits.iter().rev().find(|hit| hit.action == action).unwrap_or_else(|| panic!("{action:?} staat niet op het scherm"));
        let (x, y) = (hit.x + hit.w / 2.0, hit.y + hit.h / 2.0);
        assert_eq!(ui.action_at(x, y), Some(action.clone()), "iets anders ligt over {action:?}");
        assert!(ui.tap(x, y));
    }

    /// Een wekker om 06:00, elke dag vanaf 23 november 2026.
    fn daily() -> Data {
        let mut alarm = Alarm::new("Vroege", PALETTE[0], day(2026, 11, 23));
        alarm.id = 1;
        alarm.repeat = Some(Repeat { every: 1, unit: Unit::Days });
        Data { alarms: vec![alarm], next_id: 2, ..Data::default() }
    }

    #[test]
    fn making_a_wekker_with_taps_and_typing() {
        let mut ui = Ui::new(Data::default(), at(2026, 11, 24, 12, 0, 0));
        press(&mut ui, Action::Tab(Tab::Alarms));
        press(&mut ui, Action::New);
        for ch in "Vroege".chars() {
            assert!(ui.typed(Typed::Char(ch)));
        }
        press(&mut ui, Action::Color(5));
        press(&mut ui, Action::Hour(-1));
        press(&mut ui, Action::Minute(-5));
        press(&mut ui, Action::Minute(5));
        press(&mut ui, Action::Minute(5));
        for _ in 0..3 {
            press(&mut ui, Action::Days(1));
        }
        press(&mut ui, Action::Start(-1));
        press(&mut ui, Action::RepeatUnit(Some(Unit::Weeks)));
        assert_eq!(ui.draft.as_ref().unwrap().alarm.repeat, Some(Repeat { every: 2, unit: Unit::Weeks }));
        press(&mut ui, Action::Every(1));
        press(&mut ui, Action::Save);

        assert!(ui.draft.is_none());
        assert!(ui.dirty);
        let alarm = &ui.data.alarms[0];
        assert_eq!((alarm.id, alarm.name.as_str(), alarm.color), (1, "Vroege", PALETTE[5]));
        assert_eq!((alarm.hour, alarm.minute), (5, 5));
        assert_eq!((alarm.start, alarm.days), (day(2026, 11, 23), 4));
        assert_eq!(alarm.repeat, Some(Repeat { every: 3, unit: Unit::Weeks }));
        assert_eq!(ui.data.next_id, 2);
    }

    #[test]
    fn a_new_wekker_from_the_calendar_starts_on_the_chosen_day() {
        let mut ui = Ui::new(Data::default(), at(2026, 11, 24, 12, 0, 0));
        press(&mut ui, Action::Select(day(2026, 11, 30)));
        press(&mut ui, Action::New);
        press(&mut ui, Action::Save);
        assert_eq!(ui.data.alarms[0].start, day(2026, 11, 30));
        assert_eq!(ui.data.alarms[0].name, "Wekker");
    }

    #[test]
    fn switching_one_day_off_in_the_calendar() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 12, 0, 0));
        let wednesday = day(2026, 11, 25);
        press(&mut ui, Action::Select(wednesday));
        press(&mut ui, Action::ToggleDay(1, wednesday));
        assert!(!ui.data.alarms[0].rings_on(wednesday));
        assert!(ui.data.alarms[0].rings_on(day(2026, 11, 26)));
        press(&mut ui, Action::ToggleDay(1, wednesday));
        assert!(ui.data.alarms[0].rings_on(wednesday));
    }

    #[test]
    fn it_rings_snoozes_and_stops() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 5, 58, 0));
        ui.tick(at(2026, 11, 24, 5, 59, 30));
        assert_eq!(ui.ringing, None);
        assert!(ui.tick(at(2026, 11, 24, 6, 0, 0)));
        assert_eq!(ui.ringing.map(|r| r.id), Some(1));

        press(&mut ui, Action::Snooze);
        assert_eq!(ui.ringing, None);
        assert_eq!(ui.snooze, Some((1, at(2026, 11, 24, 6, 5, 0))));
        ui.tick(at(2026, 11, 24, 6, 4, 59));
        assert_eq!(ui.ringing, None);
        ui.tick(at(2026, 11, 24, 6, 5, 0));
        assert_eq!(ui.ringing.map(|r| r.id), Some(1));

        press(&mut ui, Action::Stop);
        ui.tick(at(2026, 11, 24, 6, 10, 0));
        assert_eq!((ui.ringing, ui.snooze), (None, None));

        // De volgende ochtend weer, ook al tikte de klok de hele nacht niet.
        ui.tick(at(2026, 11, 25, 6, 0, 1));
        assert_eq!(ui.ringing.map(|r| r.id), Some(1));
    }

    #[test]
    fn a_day_switched_off_stays_quiet() {
        let mut data = daily();
        data.alarms[0].toggle_day(day(2026, 11, 24));
        let mut ui = Ui::new(data, at(2026, 11, 24, 5, 59, 0));
        ui.tick(at(2026, 11, 24, 6, 0, 30));
        assert_eq!(ui.ringing, None);
    }

    #[test]
    fn a_wekker_missed_long_ago_does_not_ring_late() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 5, 0, 0));
        ui.tick(at(2026, 11, 24, 7, 0, 0));
        assert_eq!(ui.ringing, None);
    }

    #[test]
    fn ringing_stops_by_itself_after_the_chosen_time() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 5, 59, 0));
        ui.tick(at(2026, 11, 24, 6, 0, 0));
        ui.tick(at(2026, 11, 24, 6, 0, 59));
        assert!(ui.ringing.is_some(), "standaard een minuut");
        ui.tick(at(2026, 11, 24, 6, 1, 0));
        assert!(ui.ringing.is_none());

        // Op 10 seconden gezet in het bewerkscherm.
        ui.act(Action::Tab(Tab::Alarms));
        press(&mut ui, Action::Edit(1));
        for _ in 0..12 {
            press(&mut ui, Action::RingSeconds(-5));
        }
        assert_eq!(ui.draft.as_ref().unwrap().alarm.ring_seconds, 5, "niet korter dan 5 seconden");
        press(&mut ui, Action::RingSeconds(5));
        press(&mut ui, Action::Save);
        ui.tick(at(2026, 11, 25, 6, 0, 0));
        ui.tick(at(2026, 11, 25, 6, 0, 9));
        assert!(ui.ringing.is_some());
        ui.tick(at(2026, 11, 25, 6, 0, 10));
        assert!(ui.ringing.is_none());
    }

    #[test]
    fn an_uploaded_mp3_stays_in_the_list_for_every_wekker() {
        let haan = Sound { uri: "content://media/42".into(), name: "haan.mp3".into() };
        let mut data = daily();
        let mut late = Alarm::new("Late", PALETTE[5], day(2026, 11, 24));
        late.id = 2;
        data.alarms.push(late);
        let mut ui = Ui::new(data, at(2026, 11, 24, 12, 0, 0));
        ui.can_pick_sound = true;
        ui.act(Action::Tab(Tab::Alarms));

        // Opladen bij de eerste wekker: meteen gekozen, en in de lijst bewaard.
        press(&mut ui, Action::Edit(1));
        press(&mut ui, Action::PickSound);
        assert_eq!(ui.requests, vec![Request::PickSound]);
        ui.requests.clear();
        ui.set_sound(&haan.uri, &haan.name);
        assert!(ui.dirty, "de lijst moet bewaard worden, ook als de wekker niet bewaard wordt");
        press(&mut ui, Action::Save);
        assert_eq!(ui.data.alarms[0].sound.as_ref(), Some(&haan));

        // Bij de tweede wekker staat hij klaar: één tik, en je hoort hem even.
        press(&mut ui, Action::Edit(2));
        press(&mut ui, Action::ChooseSound(Some(0)));
        assert_eq!(ui.requests, vec![Request::Preview(haan.uri.clone())]);
        press(&mut ui, Action::Save);
        assert_eq!(ui.data.alarms[1].sound.as_ref(), Some(&haan));

        // Nog eens opladen maakt geen dubbel; terug naar het gsm-geluid kan altijd.
        press(&mut ui, Action::Edit(2));
        ui.set_sound(&haan.uri, &haan.name);
        assert_eq!(ui.data.sounds.len(), 1);
        press(&mut ui, Action::ChooseSound(None));
        press(&mut ui, Action::Save);
        assert_eq!(ui.data.alarms[1].sound, None);
    }

    #[test]
    fn deleting_asks_once_more() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 12, 0, 0));
        press(&mut ui, Action::Tab(Tab::Alarms));
        press(&mut ui, Action::Edit(1));
        press(&mut ui, Action::Delete);
        assert_eq!(ui.data.alarms.len(), 1);
        press(&mut ui, Action::Delete);
        assert!(ui.data.alarms.is_empty());
        assert!(ui.draft.is_none());
    }

    #[test]
    fn switching_a_whole_wekker_off_from_the_list() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 12, 0, 0));
        press(&mut ui, Action::Tab(Tab::Alarms));
        press(&mut ui, Action::Switch(1));
        assert!(!ui.data.alarms[0].on);
        assert!(ui.draft.is_none(), "de schakelaar opent het bewerkscherm niet");
    }

    #[test]
    fn the_calendar_goes_one_year_back_and_one_year_ahead() {
        let mut ui = Ui::new(Data::default(), at(2026, 11, 24, 12, 0, 0));
        for _ in 0..20 {
            ui.scroll(1);
        }
        assert_eq!(ui.month, day(2027, 11, 1));
        for _ in 0..40 {
            ui.act(Action::Month(-1));
        }
        assert_eq!(ui.month, day(2025, 11, 1));
        press(&mut ui, Action::Today);
        assert_eq!(ui.month, day(2026, 11, 1));
    }

    #[test]
    fn every_button_fits_on_every_screen() {
        let mut data = daily();
        for (i, name) in ["Late", "Nacht", "Tandarts met een heel lange naam"].iter().enumerate() {
            let mut alarm = Alarm::new(name, PALETTE[i + 1], day(2026, 11, 24));
            alarm.id = i as u64 + 2;
            data.alarms.push(alarm);
        }
        // Op een gsm nemen de statusbalk en de navigatie een rand in.
        let insets = [(0.0, 0.0), (110.0, 60.0), (0.0, 0.0), (0.0, 0.0), (24.0, 16.0)];
        for ((w, h), (top, bottom)) in SIZES.into_iter().zip(insets) {
            let mut ui = Ui::new(data.clone(), at(2026, 11, 24, 12, 0, 0));
            ui.insets = (top, bottom);
            ui.can_share = true;
            ui.can_pick_sound = true;
            ui.set_sound("content://x", "een heel lang geluidsbestand met de naam van een liedje.mp3");
            for (i, name) in ["haan.mp3", "klok.mp3", "radio 1 wekker.mp3", "zee.mp3"].iter().enumerate() {
                ui.data.sounds.push(Sound { uri: format!("content://{i}"), name: name.to_string() });
            }
            let sound = ui.data.sounds[0].clone();
            ui.data.alarms[0].sound = Some(sound);
            ui.data.alarms[0].repeat = Some(Repeat { every: 1, unit: Unit::Weeks });
            ui.data.alarms[0].days = 9;
            let mut screens: Vec<Box<dyn Fn(&mut Ui)>> = vec![
                Box::new(|_| {}),
                Box::new(|ui| ui.act(Action::Tab(Tab::Alarms))),
                Box::new(|ui| ui.act(Action::Edit(1))),
                Box::new(|ui| {
                    ui.act(Action::Cancel);
                    ui.act(Action::New);
                    ui.act(Action::RepeatUnit(Some(Unit::Days)));
                    ui.act(Action::Days(4));
                }),
                Box::new(|ui| {
                    ui.act(Action::Cancel);
                    ui.ringing = Some(Ringing { id: 1, since: ui.now });
                }),
            ];
            for (n, screen) in screens.iter_mut().enumerate() {
                screen(&mut ui);
                draw(&mut ui, w, h);
                assert!(!ui.hits.is_empty());
                for hit in &ui.hits {
                    let inside = hit.x >= -0.5
                        && hit.y >= top - 0.5
                        && hit.x + hit.w <= w as f32 + 0.5
                        && hit.y + hit.h <= h as f32 - bottom + 0.5;
                    assert!(inside, "scherm {n} op {w}x{h}: {:?} valt buiten beeld", hit.action);
                }
                // In het bewerkscherm ligt niets over elkaar, ook niet met alle rijen erbij.
                if n == 2 || n == 3 {
                    for (i, a) in ui.hits.iter().enumerate() {
                        for b in &ui.hits[i + 1..] {
                            let apart = a.x + a.w <= b.x + 0.5
                                || b.x + b.w <= a.x + 0.5
                                || a.y + a.h <= b.y + 0.5
                                || b.y + b.h <= a.y + 0.5;
                            assert!(apart, "scherm {n} op {w}x{h}: {:?} en {:?} overlappen", a.action, b.action);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn on_a_phone_the_name_comes_from_the_phone_keyboard_and_sharing_is_a_button() {
        let mut ui = Ui::new(Data::default(), at(2026, 11, 24, 12, 0, 0));
        ui.can_share = true;
        ui.insets = (110.0, 60.0);
        press(&mut ui, Action::Tab(Tab::Alarms));
        press(&mut ui, Action::Share);
        assert_eq!(ui.requests, vec![Request::Share]);
        ui.requests.clear();

        press(&mut ui, Action::New);
        press(&mut ui, Action::AskName);
        assert_eq!(ui.requests, vec![Request::AskName(String::new())]);
        ui.set_name("  Nachtdienst met een lange naam ");
        assert_eq!(ui.draft.as_ref().unwrap().alarm.name, "Nachtdienst met ");
    }

    #[test]
    fn holidays_only_when_switched_on() {
        let mut ui = Ui::new(Data::default(), at(2026, 11, 24, 12, 0, 0));
        assert_eq!(ui.holiday(day(2026, 11, 11)), None);
        ui.holidays = true;
        assert_eq!(ui.holiday(day(2026, 11, 11)), Some("Wapenstilstand"));
        assert_eq!(ui.holiday(day(2026, 11, 12)), None);
    }

    #[test]
    fn the_back_button_closes_the_editor_then_the_list_then_lets_go() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 12, 0, 0));
        ui.act(Action::Tab(Tab::Alarms));
        ui.act(Action::Edit(1));
        assert!(ui.back());
        assert!(ui.draft.is_none());
        assert!(ui.back());
        assert_eq!(ui.tab, Tab::Calendar);
        assert!(!ui.back());
    }

    #[test]
    fn on_a_phone_the_app_itself_never_rings() {
        let mut ui = Ui::new(daily(), at(2026, 11, 24, 5, 59, 0));
        ui.rings_itself = false;
        ui.tick(at(2026, 11, 24, 6, 0, 0));
        assert_eq!(ui.ringing, None);
    }
}
