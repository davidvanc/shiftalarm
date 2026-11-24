//! Letters tekenen met het lettertype van het toestel zelf (Segoe UI op Windows, Roboto
//! op Android). Er wordt geen lettertype meegeleverd. Zonder lettertype werkt alles nog,
//! alleen zonder tekst; de tests gebruiken dat.

#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;

use fontdue::{Font, FontSettings, Metrics};
use tiny_skia::{Pixmap, PremultipliedColorU8};

use crate::paint::Rgb;

/// Gewoon en vet van dezelfde familie, in volgorde van voorkeur. Samsung heeft geen
/// Roboto-Bold (Roboto is daar één variabel lettertype, dat fontdue alleen gewoon kan
/// tekenen), wel Source Sans Pro in beide diktes.
const PAIRS: &[(&str, &str)] = &[
    ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"),
    ("/system/fonts/Roboto-Regular.ttf", "/system/fonts/Roboto-Bold.ttf"),
    ("/system/fonts/SourceSansPro-Regular.ttf", "/system/fonts/SourceSansPro-Bold.ttf"),
    ("C:\\Windows\\Fonts\\arial.ttf", "C:\\Windows\\Fonts\\arialbd.ttf"),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
    ("/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Text {
    /// Gewoon en vet.
    fonts: [Option<Font>; 2],
    /// Elk teken wordt per grootte één keer omgezet naar pixels en dan hergebruikt.
    glyphs: HashMap<(bool, char, u32), (Metrics, Vec<u8>)>,
}

fn load(path: &str) -> Option<Font> {
    let bytes = std::fs::read(path).ok()?;
    Font::from_bytes(bytes, FontSettings::default()).ok()
}

impl Text {
    /// Het eerste paar waarvan beide diktes er zijn; anders het eerste gewone lettertype,
    /// ook voor vet.
    pub fn load() -> Self {
        let pair = PAIRS.iter().find_map(|(regular, bold)| Some((load(regular)?, load(bold)?)));
        let fonts = match pair {
            Some((regular, bold)) => [Some(regular), Some(bold)],
            None => {
                let regular = PAIRS.iter().find_map(|(regular, _)| load(regular));
                [regular.clone(), regular]
            }
        };
        Text { fonts, glyphs: HashMap::new() }
    }

    /// Zonder lettertype: niets wordt getekend en alles is 0 breed.
    pub fn none() -> Self {
        Text { fonts: [None, None], glyphs: HashMap::new() }
    }

    fn glyph(&mut self, ch: char, size: u32, bold: bool) -> Option<&(Metrics, Vec<u8>)> {
        let font = self.fonts[usize::from(bold)].as_ref()?;
        Some(self.glyphs.entry((bold, ch, size)).or_insert_with(|| font.rasterize(ch, size as f32)))
    }

    pub fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        let size = size.round().max(1.0) as u32;
        text.chars().filter_map(|ch| self.glyph(ch, size, bold).map(|(m, _)| m.advance_width)).sum()
    }

    /// Kort de tekst in tot ze in `max` past, met `…` als `dots` en er iets wegviel.
    pub fn fit(&mut self, text: &str, size: f32, bold: bool, max: f32, dots: bool) -> String {
        if self.width(text, size, bold) <= max {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while chars.pop().is_some() {
            let mut short: String = chars.iter().collect::<String>().trim_end().to_string();
            if dots {
                short.push('…');
            }
            if self.width(&short, size, bold) <= max {
                return short;
            }
        }
        String::new()
    }

    /// Verdeelt tekst over regels van hoogstens `max` breed.
    pub fn wrap(&mut self, text: &str, size: f32, bold: bool, max: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && self.width(&longer, size, bold) > max {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = longer;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// Tekent één regel. `y` is de basislijn, `x` het punt waaraan uitgelijnd wordt.
    pub fn draw(&mut self, target: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, color: Rgb, align: Align, bold: bool) {
        let width = self.width(text, size, bold);
        let size = size.round().max(1.0) as u32;
        let mut pen = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let (target_w, target_h) = (target.width() as i32, target.height() as i32);
        for ch in text.chars() {
            let Some((metrics, coverage)) = self.glyph(ch, size, bold) else {
                return;
            };
            let left = (pen + metrics.xmin as f32).round() as i32;
            let top = (y - metrics.ymin as f32 - metrics.height as f32).round() as i32;
            let pixels = target.pixels_mut();
            for row in 0..metrics.height as i32 {
                let py = top + row;
                if py < 0 || py >= target_h {
                    continue;
                }
                for col in 0..metrics.width as i32 {
                    let px = left + col;
                    if px < 0 || px >= target_w {
                        continue;
                    }
                    let alpha = u32::from(coverage[(row * metrics.width as i32 + col) as usize]);
                    if alpha == 0 {
                        continue;
                    }
                    let pixel = &mut pixels[(py * target_w + px) as usize];
                    let mix = |new: u8, old: u8| ((u32::from(new) * alpha + u32::from(old) * (255 - alpha)) / 255) as u8;
                    // De achtergrond is altijd dekkend, dus het resultaat ook.
                    if let Some(mixed) = PremultipliedColorU8::from_rgba(
                        mix(color[0], pixel.red()),
                        mix(color[1], pixel.green()),
                        mix(color[2], pixel.blue()),
                        255,
                    ) {
                        *pixel = mixed;
                    }
                }
            }
            pen += metrics.advance_width;
        }
    }
}
