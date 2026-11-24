//! Bewaren en inladen van de wekkers, als JSON-bestand.

use std::fs;
use std::io;
use std::path::Path;

use chrono::{NaiveDate, TimeDelta};
use serde::{Deserialize, Serialize};

use crate::schedule::{Alarm, Sound};

/// Uitgezette dagen die langer geleden zijn dan dit worden opgeruimd. De kalender kijkt
/// een jaar terug, dus dat blijft zichtbaar.
const KEEP_DAYS: i64 = 400;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Data {
    #[serde(default)]
    pub alarms: Vec<Alarm>,
    /// Het nummer voor de volgende nieuwe wekker.
    #[serde(default)]
    pub next_id: u64,
    /// Eigen geluiden die ooit opgeladen werden, om snel opnieuw te kiezen.
    #[serde(default)]
    pub sounds: Vec<Sound>,
}

impl Data {
    /// Zet het volgnummer goed en ruimt oude uitgezette dagen op.
    pub fn fixed(mut self, today: NaiveDate) -> Self {
        let highest = self.alarms.iter().map(|alarm| alarm.id).max().unwrap_or(0);
        self.next_id = self.next_id.max(highest + 1).max(1);
        let oldest = today - TimeDelta::days(KEEP_DAYS);
        for alarm in &mut self.alarms {
            alarm.off.retain(|day| *day >= oldest);
        }
        self
    }
}

/// Leest de wekkers. Geen bestand: een lege lijst. Een kapot bestand wordt eerst opzij
/// gezet (`.kapot`), zodat het bij het volgende bewaren niet verloren gaat.
pub fn load(path: &Path) -> Data {
    let Ok(text) = fs::read_to_string(path) else {
        return Data::default();
    };
    match serde_json::from_str(&text) {
        Ok(data) => data,
        Err(_) => {
            let _ = fs::copy(path, path.with_extension("json.kapot"));
            Data::default()
        }
    }
}

/// Schrijft eerst naar een tijdelijk bestand en zet dat dan op zijn plaats, zodat een
/// onderbreking nooit een half bestand achterlaat.
pub fn save(path: &Path, data: &Data) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(data).map_err(io::Error::other)?;
    let temp = path.with_extension("json.nieuw");
    fs::write(&temp, json)?;
    fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{Repeat, Unit};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("shiftalarm-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("wekkers.json")
    }

    #[test]
    fn what_is_saved_comes_back_the_same() {
        let path = temp_file("terug");
        let mut alarm = Alarm::new("Late", [30, 136, 229], d(2026, 11, 30));
        alarm.id = 3;
        alarm.days = 7;
        alarm.repeat = Some(Repeat { every: 3, unit: Unit::Weeks });
        alarm.toggle_day(d(2026, 12, 2));
        let data = Data { alarms: vec![alarm], next_id: 4, ..Data::default() };
        save(&path, &data).unwrap();
        assert_eq!(load(&path), data);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_missing_file_is_an_empty_list_and_a_broken_one_is_kept_aside() {
        let path = temp_file("kapot");
        assert_eq!(load(&path), Data::default());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ dit is geen json").unwrap();
        assert_eq!(load(&path), Data::default());
        assert!(path.with_extension("json.kapot").exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn fixed_sets_the_next_number_and_forgets_very_old_days_off() {
        let mut alarm = Alarm::new("Nacht", [0, 0, 0], d(2025, 1, 1));
        alarm.id = 7;
        alarm.toggle_day(d(2025, 1, 2));
        alarm.toggle_day(d(2026, 11, 2));
        let data = Data { alarms: vec![alarm], next_id: 0, ..Data::default() }.fixed(d(2026, 11, 24));
        assert_eq!(data.next_id, 8);
        assert_eq!(data.alarms[0].off.iter().copied().collect::<Vec<_>>(), vec![d(2026, 11, 2)]);
    }
}
