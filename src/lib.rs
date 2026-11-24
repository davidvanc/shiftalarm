//! Shiftalarm: een wekker voor ploegwerk.
//!
//! - `schedule` rekent uit wanneer een wekker afgaat.
//! - `store` bewaart de wekkers als JSON.
//! - `ui` is alles wat je ziet en waar je op tikt; het weet niets van vensters.
//! - Dit bestand is de dunne laag errond: het venster, de klok, de bel, en wat het
//!   platform eigen heeft (`Platform`).
//! - `android` is de brug met het Kotlin-deel van de Android-app. Daar zet Android zelf
//!   de wekker, zodat hij ook afgaat als de app dicht is.
//!
//! Getekend wordt op de processor (tiny-skia + softbuffer); dezelfde code draait op
//! Windows en op Android.

#[cfg(target_os = "android")]
mod android;
pub mod holidays;
pub mod lang;
pub mod paint;
pub mod schedule;
mod sound;
pub mod store;
pub mod text;
pub mod ui;

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDateTime, TimeDelta, TimeZone};
use tiny_skia::Pixmap;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{UserAttentionType, Window, WindowId, WindowLevel};

use sound::Bell;
use store::Data;
use text::Text;
use ui::{Request, Typed, Ui};

/// Hoe vaak de klok kijkt of er een wekker af moet gaan.
const TICK: Duration = Duration::from_secs(1);

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// Wat het ene platform kan en het andere niet. Op een computer doet dit niets.
pub trait Platform {
    /// Gaat de wekker in de app zelf af (computer), of zet het systeem hem (Android)?
    fn rings_itself(&self) -> bool {
        true
    }
    fn can_share(&self) -> bool {
        false
    }
    fn can_pick_sound(&self) -> bool {
        false
    }
    /// De taal van het scherm. Op een computer Nederlands.
    fn language(&self) -> lang::Lang {
        lang::Lang::Nl
    }
    /// De Belgische feestdagen in de kalender? Op een computer wel.
    fn holidays(&self) -> bool {
        true
    }
    /// De wekkers zijn bewaard; zet de eerstvolgende bij het systeem.
    fn alarms_changed(&self) {}
    fn share(&self) {}
    /// Laat een geluidsbestand kiezen; het antwoord komt via `poll`.
    fn pick_sound(&self) {}
    /// Laat een geluid even horen (leeg: het wekkergeluid van het toestel).
    fn preview(&self, _uri: &str) {}
    /// Laat de naam typen met het toetsenbord van het toestel.
    fn ask_name(&self, _current: &str) {}
    /// De terugknop op het beginscherm: de app naar de achtergrond.
    fn go_home(&self) {}
    /// Wat er intussen van het platform binnenkwam.
    fn poll(&self) -> Polled {
        Polled::default()
    }
}

#[derive(Debug, Default)]
pub struct Polled {
    pub name: Option<String>,
    /// Een gekozen geluid: adres en bestandsnaam.
    pub sound: Option<(String, String)>,
    pub insets: Option<(f32, f32)>,
    pub back: bool,
}

#[cfg(not(target_os = "android"))]
struct Desktop;

#[cfg(not(target_os = "android"))]
impl Platform for Desktop {}

/// Voor het Android-deel: de eerstvolgende wekker na `after` (seconden sinds 1970), als
/// `seconden<tab>id<tab>naam<tab>RRGGBB<tab>belduur<tab>geluid`, of een lege tekst als er
/// geen is. `geluid` is leeg voor het wekkergeluid van het toestel.
pub fn next_ring_line(file: &Path, after: i64) -> String {
    let Some(after) = DateTime::from_timestamp(after, 0) else {
        return String::new();
    };
    next_ring_in(&store::load(file), after.with_timezone(&Local).naive_local(), &Local)
}

fn next_ring_in<Tz: TimeZone>(data: &Data, after: NaiveDateTime, zone: &Tz) -> String {
    let Some((at, alarm)) = schedule::next_ring(&data.alarms, after) else {
        return String::new();
    };
    // Valt het uur in het gat van de zomertijd (02:30 bestaat dan niet), dan een uur later.
    let instant = zone
        .from_local_datetime(&at)
        .earliest()
        .or_else(|| zone.from_local_datetime(&(at + TimeDelta::hours(1))).earliest());
    let Some(instant) = instant else {
        return String::new();
    };
    let [r, g, b] = alarm.color;
    let name = alarm.name.replace(['\t', '\n'], " ");
    let sound = alarm.sound.as_ref().map_or("", |sound| sound.uri.as_str());
    format!(
        "{}\t{}\t{}\t{r:02x}{g:02x}{b:02x}\t{}\t{}",
        instant.timestamp(),
        alarm.id,
        name,
        alarm.ring_seconds,
        sound.replace(['\t', '\n'], "")
    )
}

struct Screen {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    ui: Ui,
    text: Text,
    file: Option<PathBuf>,
    platform: Box<dyn Platform>,
    screen: Option<Screen>,
    frame: Option<Pixmap>,
    cursor: (f32, f32),
    touch: Option<(u64, f32, f32)>,
    last_tick: Instant,
    bell: Option<Bell>,
    ringing_since: Option<Instant>,
}

impl App {
    fn new(file: Option<PathBuf>, platform: Box<dyn Platform>) -> Self {
        lang::set(platform.language());
        let data = file.as_deref().map(store::load).unwrap_or_default();
        let mut ui = Ui::new(data, now());
        ui.rings_itself = platform.rings_itself();
        ui.can_share = platform.can_share();
        ui.can_pick_sound = platform.can_pick_sound();
        ui.holidays = platform.holidays();
        App {
            ui,
            text: Text::load(),
            file,
            platform,
            screen: None,
            frame: None,
            cursor: (0.0, 0.0),
            touch: None,
            last_tick: Instant::now(),
            bell: None,
            ringing_since: None,
        }
    }

    /// Na elke wijziging: bewaren, het platform inlichten, de bel aan- of uitzetten,
    /// opnieuw tekenen.
    fn changed(&mut self) {
        if self.ui.dirty {
            if let Some(file) = &self.file {
                if let Err(error) = store::save(file, &self.ui.data) {
                    eprintln!("Bewaren mislukt: {error}");
                }
            }
            self.ui.dirty = false;
            self.platform.alarms_changed();
        }
        for request in std::mem::take(&mut self.ui.requests) {
            match request {
                Request::AskName(current) => self.platform.ask_name(&current),
                Request::Share => self.platform.share(),
                Request::PickSound => self.platform.pick_sound(),
                Request::Preview(uri) => self.platform.preview(&uri),
            }
        }
        self.sync_bell();
        if let Some(screen) = &self.screen {
            screen.window.request_redraw();
        }
    }

    /// Haalt op wat het platform intussen meldde. `true` als er iets veranderde.
    fn poll(&mut self) -> bool {
        let polled = self.platform.poll();
        let mut used = false;
        if let Some(name) = polled.name {
            self.ui.set_name(&name);
            used = true;
        }
        if let Some((uri, name)) = polled.sound {
            self.ui.set_sound(&uri, &name);
            used = true;
        }
        if let Some(insets) = polled.insets {
            used |= insets != self.ui.insets;
            self.ui.insets = insets;
        }
        if polled.back {
            self.back();
            used = true;
        }
        used
    }

    fn back(&mut self) {
        if !self.ui.back() {
            self.platform.go_home();
        }
    }

    fn sync_bell(&mut self) {
        match (self.ui.ringing.is_some(), self.ringing_since) {
            (true, None) => {
                self.ringing_since = Some(Instant::now());
                self.bell = Bell::start();
                if let Some(screen) = &self.screen {
                    // Naar voren, ook als het venster weggeklikt was.
                    screen.window.set_minimized(false);
                    screen.window.set_window_level(WindowLevel::AlwaysOnTop);
                    screen.window.focus_window();
                    screen.window.request_user_attention(Some(UserAttentionType::Critical));
                }
            }
            (false, Some(_)) => {
                self.ringing_since = None;
                self.bell = None;
                if let Some(screen) = &self.screen {
                    screen.window.set_window_level(WindowLevel::Normal);
                }
            }
            _ => {}
        }
        if let (Some(bell), Some(since)) = (&self.bell, self.ringing_since) {
            // Zacht beginnen en in een halve minuut aanzwellen.
            bell.set_volume((0.25 + since.elapsed().as_secs_f32() / 40.0).min(1.0));
        }
    }

    fn draw(&mut self) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let size = screen.window.inner_size();
        let (Some(width), Some(height)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        let frame = match &mut self.frame {
            Some(frame) if frame.width() == size.width && frame.height() == size.height => frame,
            slot => slot.insert(Pixmap::new(size.width, size.height).expect("venster is niet leeg")),
        };
        self.ui.draw(frame, &mut self.text);

        if screen.surface.resize(width, height).is_err() {
            return;
        }
        let Ok(mut buffer) = screen.surface.buffer_mut() else {
            return;
        };
        // tiny-skia levert RGBA; het scherm wil per pixel één getal 0x00RRGGBB.
        for (out, pixel) in buffer.iter_mut().zip(frame.pixels()) {
            *out = u32::from(pixel.red()) << 16 | u32::from(pixel.green()) << 8 | u32::from(pixel.blue());
        }
        let _ = buffer.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("Shiftalarm")
            .with_inner_size(LogicalSize::new(480.0, 860.0))
            .with_min_inner_size(LogicalSize::new(360.0, 560.0));
        let window = Rc::new(event_loop.create_window(attributes).expect("venster aanmaken"));
        let context = softbuffer::Context::new(window.clone()).expect("tekenoppervlak aanmaken");
        let surface = softbuffer::Surface::new(&context, window.clone()).expect("tekenoppervlak aanmaken");
        self.screen = Some(Screen { window, surface });
        self.poll();
        self.changed();
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // Android neemt het scherm af als de app naar de achtergrond gaat.
        self.screen = None;
    }

    /// Het Kotlin-deel meldt iets (een getypte naam, de terugknop, de randen).
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        if self.poll() {
            self.changed();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let used = match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                false
            }
            WindowEvent::Resized(_) => true,
            WindowEvent::RedrawRequested => {
                self.draw();
                false
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                false
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let (x, y) = self.cursor;
                self.ui.tap(x, y)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => (position.y / 40.0) as f32,
                };
                // Naar beneden scrollen is de volgende maand.
                dy.abs() >= 0.5 && self.ui.scroll(if dy < 0.0 { 1 } else { -1 })
            }
            WindowEvent::Touch(touch) => match touch.phase {
                TouchPhase::Started => {
                    self.touch = Some((touch.id, touch.location.x as f32, touch.location.y as f32));
                    false
                }
                TouchPhase::Ended => match self.touch.take() {
                    Some((id, x, y)) if id == touch.id => {
                        let dx = touch.location.x as f32 - x;
                        let dy = touch.location.y as f32 - y;
                        // Opzij vegen is een andere maand, anders is het een tik.
                        if dx.abs() > 60.0 && dx.abs() > 2.0 * dy.abs() {
                            self.ui.scroll(if dx < 0.0 { 1 } else { -1 })
                        } else {
                            self.ui.tap(x, y)
                        }
                    }
                    _ => false,
                },
                TouchPhase::Cancelled => {
                    self.touch = None;
                    false
                }
                TouchPhase::Moved => false,
            },
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => match &event.logical_key {
                Key::Named(NamedKey::BrowserBack | NamedKey::GoBack) => {
                    self.back();
                    true
                }
                Key::Named(NamedKey::Backspace) => self.ui.typed(Typed::Backspace),
                Key::Named(NamedKey::Enter) => self.ui.typed(Typed::Enter),
                Key::Named(NamedKey::Escape) => self.ui.typed(Typed::Escape),
                _ => {
                    let mut used = false;
                    for ch in event.text.as_deref().unwrap_or("").chars().filter(|ch| !ch.is_control()) {
                        used |= self.ui.typed(Typed::Char(ch));
                    }
                    used
                }
            },
            _ => false,
        };
        if used {
            self.changed();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.last_tick.elapsed() >= TICK {
            self.last_tick = Instant::now();
            let polled = self.poll();
            // Tijdens het bellen elke seconde: het scherm knippert en de bel zwelt aan.
            if self.ui.tick(now()) || polled || self.ui.ringing.is_some() {
                self.changed();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.last_tick + TICK));
    }
}

/// Waar de wekkers bewaard worden: `%APPDATA%\shiftalarm\wekkers.json` op Windows.
#[cfg(not(target_os = "android"))]
fn data_file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    base.map(|dir| dir.join("shiftalarm").join("wekkers.json"))
}

/// Het startpunt op een computer.
#[cfg(not(target_os = "android"))]
pub fn run_desktop() {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::new(data_file(), Box::new(Desktop));
    event_loop.run_app(&mut app).expect("event loop");
}

/// Het startpunt op Android: MainActivity laadt deze bibliotheek en Android roept dit aan.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let file = app.internal_data_path().map(|dir| dir.join("wekkers.json"));
    let platform = android::Android::new(&app);
    let event_loop = EventLoop::builder().with_android_app(app).build().expect("event loop");
    android::set_waker(event_loop.create_proxy());
    let mut state = App::new(file, Box::new(platform));
    event_loop.run_app(&mut state).expect("event loop");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::{Alarm, Repeat, Unit};
    use chrono::{FixedOffset, NaiveDate};

    #[test]
    fn the_line_for_android_has_the_instant_the_id_the_name_and_the_colour() {
        let mut alarm = Alarm::new("Vroege\tdienst", [229, 57, 53], NaiveDate::from_ymd_opt(2026, 11, 23).unwrap());
        alarm.id = 7;
        alarm.hour = 4;
        alarm.minute = 45;
        alarm.repeat = Some(Repeat { every: 1, unit: Unit::Days });
        let data = Data { alarms: vec![alarm], next_id: 8, ..Data::default() };
        let brussels = FixedOffset::east_opt(3600).unwrap();
        let after = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap().and_hms_opt(12, 0, 0).unwrap();
        // 25 november 04:45 in Brussel is 03:45 UTC.
        let expected = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap().and_hms_opt(3, 45, 0).unwrap().and_utc().timestamp();
        assert_eq!(next_ring_in(&data, after, &brussels), format!("{expected}\t7\tVroege dienst\te53935\t60\t"));
        assert_eq!(next_ring_in(&Data::default(), after, &brussels), "");

        let mut data = data;
        data.alarms[0].ring_seconds = 15;
        data.alarms[0].sound = Some(schedule::Sound { uri: "content://media/42".into(), name: "haan.mp3".into() });
        assert!(next_ring_in(&data, after, &brussels).ends_with("\t15\tcontent://media/42"));
    }
}
