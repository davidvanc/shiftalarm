//! Tekent elk scherm met voorbeeldwekkers naar een PNG, om te bekijken zonder de app te
//! openen. `cargo run --example schermen` schrijft ze naar de map `schermen`.

use chrono::{NaiveDate, NaiveDateTime};
use shiftalarm::schedule::{Alarm, Repeat, Unit};
use shiftalarm::store::Data;
use shiftalarm::text::Text;
use shiftalarm::ui::{Action, Ringing, Tab, Ui, PALETTE};
use tiny_skia::Pixmap;

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    day(y, m, d).and_hms_opt(h, min, 0).unwrap()
}

/// Drie ploegen van een week, om de drie weken, en één losse afspraak.
fn example() -> Data {
    let shift = |id: u64, name: &str, color: usize, hour: u8, minute: u8, start: NaiveDate| {
        let mut alarm = Alarm::new(name, PALETTE[color], start);
        alarm.id = id;
        alarm.hour = hour;
        alarm.minute = minute;
        alarm.days = 7;
        alarm.repeat = Some(Repeat { every: 3, unit: Unit::Weeks });
        alarm
    };
    let mut early = shift(1, "Vroege", 0, 4, 45, day(2026, 11, 2));
    early.toggle_day(day(2026, 11, 26));
    let late = shift(2, "Late", 5, 11, 30, day(2026, 11, 9));
    let night = shift(3, "Nacht", 6, 19, 30, day(2026, 11, 16));
    let mut dentist = Alarm::new("Tandarts", PALETTE[3], day(2026, 12, 3));
    dentist.id = 4;
    dentist.hour = 7;
    dentist.minute = 30;
    Data { alarms: vec![early, late, night, dentist], next_id: 5, ..Data::default() }
}

fn save(ui: &mut Ui, text: &mut Text, dir: &str, name: &str, w: u32, h: u32) {
    let mut pix = Pixmap::new(w, h).unwrap();
    ui.draw(&mut pix, text);
    let path = format!("{dir}/{name}.png");
    pix.save_png(&path).unwrap();
    println!("{path}");
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "schermen".to_string());
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = Text::load();
    let mut ui = Ui::new(example(), at(2026, 11, 24, 14, 5));
    ui.holidays = true;

    save(&mut ui, &mut text, &dir, "1-kalender", 480, 860);
    ui.act(Action::Select(day(2026, 11, 26)));
    save(&mut ui, &mut text, &dir, "2-dag-uitgezet", 480, 860);
    ui.act(Action::Tab(Tab::Alarms));
    save(&mut ui, &mut text, &dir, "3-wekkers", 480, 860);
    ui.act(Action::Edit(1));
    save(&mut ui, &mut text, &dir, "4-bewerken", 480, 860);
    ui.act(Action::Cancel);
    ui.ringing = Some(Ringing { id: 1, since: ui.now });
    save(&mut ui, &mut text, &dir, "5-afgaan", 480, 860);
    ui.act(Action::Stop);
    ui.act(Action::Tab(Tab::Calendar));

    // Zoals op de Z Flip: 1080 × 2640, statusbalk 94 en navigatie 144 pixels.
    ui.insets = (94.0, 144.0);
    ui.can_share = true;
    ui.can_pick_sound = true;
    ui.act(Action::Select(day(2026, 11, 11)));
    save(&mut ui, &mut text, &dir, "6-gsm-kalender", 1080, 2640);
    ui.act(Action::Tab(Tab::Alarms));
    save(&mut ui, &mut text, &dir, "7-gsm-wekkers", 1080, 2640);
    ui.act(Action::Edit(1));
    ui.set_sound("content://media/external/audio/media/41", "Klokkenspel.mp3");
    ui.set_sound("content://media/external/audio/media/43", "Radio 1 ochtendshow.mp3");
    ui.set_sound("content://media/external/audio/media/42", "Haan op het erf.mp3");
    ui.act(Action::RingSeconds(-30));
    save(&mut ui, &mut text, &dir, "8-gsm-bewerken", 1080, 2640);

    // De Play Store-versie: Engels, zonder Deel deze app.
    shiftalarm::lang::set(shiftalarm::lang::Lang::En);
    ui.can_share = false;
    ui.holidays = false;
    ui.act(Action::Cancel);
    ui.act(Action::Tab(Tab::Calendar));
    ui.act(Action::Select(day(2026, 11, 26)));
    save(&mut ui, &mut text, &dir, "9-store-kalender", 1080, 2640);
    ui.act(Action::Tab(Tab::Alarms));
    save(&mut ui, &mut text, &dir, "10-store-wekkers", 1080, 2640);
    ui.act(Action::Edit(1));
    save(&mut ui, &mut text, &dir, "11-store-bewerken", 1080, 2640);
}
