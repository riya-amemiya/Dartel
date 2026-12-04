use std::fmt;

use dartel_color::Rgb;
use umt_rust::color::{RgbaInput, umt_get_contrast_ratio};
use umt_rust::string::umt_fuzzy_search;

use crate::Config;
use crate::to_toml::quoted;

const TEXT_CONTRAST: f64 = 4.5;
const CURSOR_CONTRAST: f64 = 3.0;
const CLOSE_FAMILY: f64 = 0.6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for Warning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(formatter, "line {line}: {}", self.message),
            None => formatter.write_str(&self.message),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub config: Config,
    pub warnings: Vec<Warning>,
}

fn rgba(rgb: Rgb) -> RgbaInput {
    RgbaInput {
        r: f64::from(rgb.r),
        g: f64::from(rgb.g),
        b: f64::from(rgb.b),
        a: None,
    }
}

fn contrast(key: &str, ink: Rgb, paper: Rgb, least: f64) -> Option<Warning> {
    let ratio = umt_get_contrast_ratio(rgba(ink), rgba(paper)).ok()?;
    (ratio < least).then(|| Warning {
        line: None,
        message: format!(
            "`{key}` on `colors.background` has a contrast ratio of {:.2}:1, below {least}:1",
            (ratio * 100.0).floor() / 100.0
        ),
    })
}

fn missing(key: &str, name: &str, installed: &[String]) -> Option<Warning> {
    if installed.iter().any(|family| family == name) {
        return None;
    }
    let families: Vec<&str> = installed.iter().map(String::as_str).collect();
    let message = match umt_fuzzy_search(name, &families, CLOSE_FAMILY).first() {
        Some(found) => format!(
            "`{key}` {} is not installed, the closest installed family is {}",
            quoted(name),
            quoted(&found.item)
        ),
        None => format!("`{key}` {} is not installed", quoted(name)),
    };
    Some(Warning {
        line: None,
        message,
    })
}

impl Config {
    #[must_use]
    pub fn warnings(&self, installed: &[String]) -> Vec<Warning> {
        [
            contrast(
                "colors.foreground",
                self.foreground,
                self.background,
                TEXT_CONTRAST,
            ),
            contrast(
                "colors.cursor",
                self.cursor,
                self.background,
                CURSOR_CONTRAST,
            ),
            missing("font.family", &self.font_family, installed),
        ]
        .into_iter()
        .chain(
            self.font_fallback
                .iter()
                .map(|name| missing("font.fallback", name, installed)),
        )
        .flatten()
        .collect()
    }
}
