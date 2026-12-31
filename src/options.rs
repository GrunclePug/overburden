//! What the player can set about this game. The rest, such as sound and keys,
//! is the runner's.

use oxel_core::libm;
use serde::{Deserialize, Serialize};

/// The frame around every panel, in the order of [`crate::panel::LOOKS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    #[default]
    Timber,
    Steel,
    Shell,
}

impl Frame {
    /// All of them, with the names the player sees.
    pub const ALL: [(Self, &str); 3] = [
        (Self::Timber, "Timber"),
        (Self::Steel, "Steel"),
        (Self::Shell, "Robot shell"),
    ];
}

/// The options, as they are in the settings file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// The frame around every panel.
    pub frame: Frame,
    /// Screen pixels per pixel of the interface, or `None` for as many as fit.
    pub size: Option<u32>,
    /// Whether the hold shows names beside its icons.
    pub names: bool,
    /// Whether big numbers are cut short, as in 12.5k.
    pub short: bool,
    /// Whether the depth strip shows.
    pub strip: bool,
    /// Whether finds are named above the robot.
    pub pickups: bool,
    /// Whether tips show.
    pub tips: bool,
    /// Whether machines that stop show around the screen.
    pub warnings: bool,
    /// Whether one click starts digging and another stops it.
    pub click: bool,
    /// Whether blasts shake the picture and light it up.
    pub jolts: bool,
    /// How bright unlit caves are, from 0 to 1.
    pub bright: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            frame: Frame::Timber,
            size: None,
            names: true,
            short: false,
            strip: true,
            pickups: true,
            tips: true,
            warnings: true,
            click: false,
            jolts: true,
            bright: 0.5,
        }
    }
}

impl Options {
    /// The interface's scale where at most `fit` fits.
    pub fn scale(&self, fit: u32) -> u32 {
        self.size.map_or(fit, |size| size.clamp(1, fit))
    }

    /// The light where none falls. Eyes see ratios, so equal steps multiply it.
    pub fn ambient(&self) -> f32 {
        0.004 * libm::powf(12.0, self.bright.clamp(0.0, 1.0) * 2.0 - 1.0)
    }

    /// A number as the player wants it.
    pub fn number(&self, number: u64) -> String {
        if self.short {
            short(number)
        } else {
            commas(number)
        }
    }
}

/// A number with a comma after every three digits.
pub fn commas(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A number in three digits and a letter, once it has five.
pub fn short(number: u64) -> String {
    let (unit, letter) = match number {
        0..10_000 => return commas(number),
        10_000..1_000_000 => (1000, 'k'),
        1_000_000..1_000_000_000 => (1_000_000, 'M'),
        _ => (1_000_000_000, 'B'),
    };
    // Rounded down, so that it never claims more than there is.
    let (whole, tenth) = (number / unit, number % unit / (unit / 10));
    if whole >= 100 || tenth == 0 {
        format!("{whole}{letter}")
    } else {
        format!("{whole}.{tenth}{letter}")
    }
}

/// A number for where there is no room for four digits.
pub fn tight(number: u64) -> String {
    match number {
        1_000..100_000 => format!("{}k", number / 1000),
        100_000..1_000_000 => format!("0.{}M", number / 100_000),
        _ => short(number),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        for (number, long, cut) in [
            (0, "0", "0"),
            (999, "999", "999"),
            (1000, "1,000", "1,000"),
            (12_480, "12,480", "12.4k"),
            (20_000, "20,000", "20k"),
            (999_999, "999,999", "999k"),
            (1_234_567, "1,234,567", "1.2M"),
            (4_294_967_295, "4,294,967,295", "4.2B"),
        ] {
            assert_eq!(commas(number), long);
            assert_eq!(short(number), cut);
        }
        for (number, cut) in [
            (999, "999"),
            (9_999, "9k"),
            (99_999, "99k"),
            (999_999, "0.9M"),
        ] {
            assert_eq!(tight(number), cut);
        }
    }

    #[test]
    fn the_interface_never_outgrows_the_window() {
        for (size, fit, scale) in [
            (None, 3, 3),
            (Some(2), 3, 2),
            (Some(4), 2, 2),
            (Some(0), 2, 1),
        ] {
            let options = Options {
                size,
                ..Options::default()
            };
            assert_eq!(options.scale(fit), scale, "{size:?} {fit}");
        }
    }
}
