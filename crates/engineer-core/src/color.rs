//! Colors as plain data, with the contrast maths the interface depends on.
//!
//! Everything here is sRGB bytes. Derivation happens in sRGB space because
//! that is what designers and users see in a color picker; only luminance is
//! computed in linear space, where the WCAG formula requires it.

use std::fmt;

/// An sRGB color with alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Why a hex string could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HexError {
    /// The string was not exactly six hex digits, optionally after `#`.
    InvalidLength,
    /// The string contained a character that is not a hex digit.
    InvalidDigit,
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HexError::InvalidLength => f.write_str("expected six hex digits, for example #3b82f6"),
            HexError::InvalidDigit => f.write_str("contains a character that is not a hex digit"),
        }
    }
}

impl std::error::Error for HexError {}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);
    pub const WHITE: Rgba = Rgba::new(255, 255, 255, 255);
    pub const BLACK: Rgba = Rgba::new(0, 0, 0, 255);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// Parse `#rrggbb` or `rrggbb`.
    pub fn from_hex(text: &str) -> Result<Self, HexError> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 {
            return Err(HexError::InvalidLength);
        }
        let byte = |i: usize| -> Result<u8, HexError> {
            let pair = &digits[i..i + 2];
            u8::from_str_radix(pair, 16).map_err(|_| HexError::InvalidDigit)
        };
        Ok(Self::rgb(byte(0)?, byte(2)?, byte(4)?))
    }

    /// Format as `#rrggbb`.
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// WCAG relative luminance, 0.0 (black) to 1.0 (white).
    pub fn relative_luminance(self) -> f32 {
        fn channel(c: u8) -> f32 {
            let s = c as f32 / 255.0;
            if s <= 0.039_28 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// Mix towards white. `amount` is clamped to 0.0..=1.0.
    pub fn lighten(self, amount: f32) -> Self {
        self.mix(Self::WHITE, amount)
    }

    /// Mix towards black. `amount` is clamped to 0.0..=1.0.
    pub fn darken(self, amount: f32) -> Self {
        self.mix(Self::BLACK, amount)
    }

    /// Linear blend of the color channels; alpha is taken from `self`.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);
        let blend = |a: u8, b: u8| -> u8 { (a as f32 + (b as f32 - a as f32) * t).round() as u8 };
        Self {
            r: blend(self.r, other.r),
            g: blend(self.g, other.g),
            b: blend(self.b, other.b),
            a: self.a,
        }
    }
}

/// WCAG contrast ratio between two colors, from 1.0 to 21.0.
///
/// Alpha is ignored: this answers "how readable is this text on this
/// surface", and both colors are assumed opaque at that point.
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (a.relative_luminance(), b.relative_luminance());
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Pick whichever candidate reads best on `background`.
pub fn best_text_on(background: Rgba, candidates: &[Rgba]) -> Rgba {
    candidates
        .iter()
        .copied()
        .max_by(|a, b| {
            contrast_ratio(*a, background)
                .partial_cmp(&contrast_ratio(*b, background))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(Rgba::WHITE)
}

/// Move `color` away from `background` until it reaches `minimum` contrast.
///
/// Used for accents that would otherwise vanish into the surface. Returns the
/// color unchanged when it already passes, so passing accents keep the exact
/// value the user chose.
pub fn ensure_contrast(color: Rgba, background: Rgba, minimum: f32) -> Rgba {
    if contrast_ratio(color, background) >= minimum {
        return color;
    }
    let away_from_white = background.relative_luminance() > 0.5;
    let mut candidate = color;
    for _ in 0..24 {
        candidate = if away_from_white {
            candidate.darken(0.06)
        } else {
            candidate.lighten(0.06)
        };
        if contrast_ratio(candidate, background) >= minimum {
            break;
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let c = Rgba::from_hex("#3b82f6").expect("valid hex");
        assert_eq!(c, Rgba::rgb(0x3b, 0x82, 0xf6));
        assert_eq!(c.to_hex(), "#3b82f6");
    }

    #[test]
    fn hex_without_hash_is_accepted() {
        assert_eq!(Rgba::from_hex("3b82f6").unwrap(), Rgba::rgb(0x3b, 0x82, 0xf6));
    }

    #[test]
    fn short_hex_is_rejected() {
        assert_eq!(Rgba::from_hex("#fff"), Err(HexError::InvalidLength));
    }

    #[test]
    fn non_hex_characters_are_rejected() {
        assert_eq!(Rgba::from_hex("#gggggg"), Err(HexError::InvalidDigit));
    }

    #[test]
    fn black_and_white_have_maximum_contrast() {
        let ratio = contrast_ratio(Rgba::BLACK, Rgba::WHITE);
        assert!((ratio - 21.0).abs() < 0.01, "got {ratio}");
    }

    #[test]
    fn a_color_against_itself_is_one_to_one() {
        let c = Rgba::rgb(90, 120, 200);
        assert!((contrast_ratio(c, c) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn best_text_picks_the_readable_one() {
        let on_dark = best_text_on(Rgba::rgb(16, 17, 19), &[Rgba::WHITE, Rgba::BLACK]);
        assert_eq!(on_dark, Rgba::WHITE);
        let on_light = best_text_on(Rgba::rgb(245, 246, 248), &[Rgba::WHITE, Rgba::BLACK]);
        assert_eq!(on_light, Rgba::BLACK);
    }

    #[test]
    fn lighten_and_darken_move_the_right_way() {
        let mid = Rgba::rgb(128, 128, 128);
        assert!(mid.lighten(0.2).relative_luminance() > mid.relative_luminance());
        assert!(mid.darken(0.2).relative_luminance() < mid.relative_luminance());
    }

    #[test]
    fn ensure_contrast_leaves_passing_colors_alone() {
        let accent = Rgba::rgb(0x3b, 0x82, 0xf6);
        assert_eq!(ensure_contrast(accent, Rgba::rgb(16, 17, 19), 3.0), accent);
    }

    #[test]
    fn ensure_contrast_rescues_an_invisible_accent() {
        let invisible = Rgba::rgb(20, 21, 23);
        let background = Rgba::rgb(16, 17, 19);
        let fixed = ensure_contrast(invisible, background, 3.0);
        assert!(contrast_ratio(fixed, background) >= 3.0);
    }
}
