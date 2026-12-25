use slint::Color;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accent {
    pub accent: Color,
    pub tone: Color,
    pub on: Color,
}

pub fn hex(value: &str) -> Option<Color> {
    let digits = value.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(Color::from_argb_encoded(
        0xff00_0000 | u32::from_str_radix(digits, 16).ok()?,
    ))
}

fn blend(color: Color, base: Color, amount: f32) -> Color {
    let part = |a: u8, b: u8| (a as f32 * amount + b as f32 * (1.0 - amount)).round() as u8;
    Color::from_rgb_u8(
        part(color.red(), base.red()),
        part(color.green(), base.green()),
        part(color.blue(), base.blue()),
    )
}

pub fn chosen(value: &str, dark: bool) -> Accent {
    let rgb = Color::from_rgb_u8;
    match (hex(value), dark) {
        (Some(color), true) => Accent {
            accent: blend(color, rgb(255, 255, 255), 0.53),
            tone: blend(color, rgb(0x21, 0x1f, 0x26), 0.32),
            on: rgb(0x15, 0x12, 0x1d),
        },
        (Some(color), false) => Accent {
            accent: blend(color, rgb(0, 0, 0), 0.83),
            tone: blend(color, rgb(255, 255, 255), 0.21),
            on: rgb(255, 255, 255),
        },
        (None, true) => Accent {
            accent: rgb(0xcf, 0xbd, 0xff),
            tone: rgb(0x4a, 0x39, 0x6f),
            on: rgb(0x35, 0x20, 0x8a),
        },
        (None, false) => Accent {
            accent: rgb(0x62, 0x47, 0xd6),
            tone: rgb(0xe8, 0xdd, 0xff),
            on: rgb(255, 255, 255),
        },
    }
}

#[derive(Debug, Default)]
pub struct Palette(BTreeMap<String, String>);

impl Palette {
    pub fn new(colors: Option<&BTreeMap<String, String>>) -> Self {
        Self(colors.cloned().unwrap_or_default())
    }

    pub fn get(&self, key: &str) -> Option<Color> {
        hex(self.0.get(key)?)
    }

    pub fn seed(&self, chosen: &str) -> String {
        let own = self.0.get("accent").filter(|_| hex(chosen).is_none());
        own.map_or(chosen, String::as_str).to_owned()
    }

    pub fn accent(&self, value: &str, dark: bool) -> Accent {
        let base = chosen(value, dark);
        if hex(value).is_some() {
            return base;
        }
        Accent {
            accent: self.get("accent").unwrap_or(base.accent),
            tone: self.get("tone").unwrap_or(base.tone),
            on: self.get("on_accent").unwrap_or(base.on),
        }
    }
}

pub fn hue(value: &str) -> f32 {
    let color = hex(value).unwrap_or(Color::from_rgb_u8(0x62, 0x47, 0xd6));
    let (r, g, b) = (
        color.red() as f32,
        color.green() as f32,
        color.blue() as f32,
    );
    let max = r.max(g).max(b);
    let range = max - r.min(g).min(b);
    if range == 0.0 {
        return 283.0;
    }
    let hue = if max == r {
        (g - b) / range
    } else if max == g {
        2.0 + (b - r) / range
    } else {
        4.0 + (r - g) / range
    };
    (hue * 60.0 + 33.0).rem_euclid(360.0)
}

fn oklch(lightness: f32, chroma: f32, hue: f32) -> Color {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cos, chroma * sin);
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let encode = |value: f32| {
        let value = value.clamp(0.0, 1.0);
        let value = if value <= 0.003_130_8 {
            12.92 * value
        } else {
            1.055 * value.powf(1.0 / 2.4) - 0.055
        };
        (value * 255.0).round() as u8
    };
    Color::from_rgb_u8(
        encode(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        encode(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s),
        encode(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    )
}

pub fn tinted(hue: f32, dark: bool) -> Accent {
    if dark {
        Accent {
            accent: oklch(0.82, 0.105, hue),
            tone: oklch(0.32, 0.072, hue),
            on: Color::from_rgb_u8(0x15, 0x12, 0x1d),
        }
    } else {
        Accent {
            accent: oklch(0.44, 0.15, hue),
            tone: oklch(0.91, 0.05, hue),
            on: Color::from_rgb_u8(255, 255, 255),
        }
    }
}

#[derive(Default)]
pub struct Beat {
    average: f32,
    previous: f32,
    last: u64,
    pulse: f32,
    turn: f32,
}

impl Beat {
    pub fn sample(&mut self, level: f32, now: u64) -> f32 {
        let onset = level > (self.average * 1.35).max(0.012) && level > self.previous * 1.12;
        self.average += 0.12 * (level - self.average);
        self.previous = level;
        if onset && now.saturating_sub(self.last) > 245 {
            self.last = now;
            self.turn = (self.turn + 19.0) % 360.0;
            self.pulse = 23.0;
        }
        let offset = self.turn + self.pulse;
        self.pulse *= 0.76;
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_follow_the_web_palette() {
        assert_eq!(hex("#2f6fed"), Some(Color::from_rgb_u8(0x2f, 0x6f, 0xed)));
        assert!(hex("2f6fed").is_none() && hex("#2f6fe").is_none() && hex("#+f6fed").is_none());
        let light = chosen("#ffffff", false);
        assert_eq!(light.accent, Color::from_rgb_u8(212, 212, 212));
        assert_eq!(oklch(1.0, 0.0, 0.0), Color::from_rgb_u8(255, 255, 255));
        assert_eq!(oklch(0.0, 0.0, 0.0), Color::from_rgb_u8(0, 0, 0));
        assert!((hue("#ff0000") - 33.0).abs() < 0.01);
        assert_eq!(hue("#808080"), 283.0);
    }

    #[test]
    fn plugin_colors_yield_to_a_chosen_accent() {
        let colors = BTreeMap::from([
            ("accent".to_owned(), "#7ad9c0".to_owned()),
            ("text".to_owned(), "red".to_owned()),
        ]);
        let palette = Palette::new(Some(&colors));
        assert_eq!(palette.get("accent"), hex("#7ad9c0"));
        assert!(palette.get("text").is_none() && palette.get("muted").is_none());
        let own = palette.accent("", true);
        assert_eq!(own.accent, Color::from_rgb_u8(0x7a, 0xd9, 0xc0));
        assert_eq!(own.tone, chosen("", true).tone);
        assert_eq!(palette.accent("#2f6fed", true), chosen("#2f6fed", true));
        assert_eq!(palette.seed(""), "#7ad9c0");
        assert_eq!(palette.seed("#2f6fed"), "#2f6fed");
        assert_eq!(Palette::default().accent("", false), chosen("", false));
    }

    #[test]
    fn bass_hits_turn_the_hue_once() {
        let mut beat = Beat::default();
        assert_eq!(beat.sample(0.0, 1000), 0.0);
        assert_eq!(beat.sample(0.5, 1300), 42.0);
        assert!(beat.sample(0.9, 1350) < 42.0);
        assert!(beat.sample(0.0, 1400) < beat.sample(3.0, 1700));
    }
}
