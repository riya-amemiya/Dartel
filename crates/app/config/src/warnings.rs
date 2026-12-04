use std::fmt;

use dartel_color::Rgb;
use umt_rust::color::{RgbaInput, umt_get_contrast_ratio};
use umt_rust::string::umt_fuzzy_search;

use crate::Config;
use crate::to_toml::quoted;

const TEXT_CONTRAST: f64 = 4.5;
const CURSOR_CONTRAST: f64 = 3.0;
const CLOSE_FAMILY: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub enum Issue {
    Alpha {
        key: String,
    },
    Contrast {
        key: &'static str,
        ratio: f64,
        least: f64,
    },
    Missing {
        key: &'static str,
        name: String,
        closest: Option<String>,
    },
}

impl fmt::Display for Issue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Issue::Alpha { key } => {
                write!(formatter, "`{key}` has an alpha channel, which is ignored")
            }
            Issue::Contrast { key, ratio, least } => write!(
                formatter,
                "`{key}` on `colors.background` has a contrast ratio of {ratio:.2}:1, below {least}:1"
            ),
            Issue::Missing {
                key,
                name,
                closest: Some(closest),
            } => write!(
                formatter,
                "`{key}` {} is not installed, the closest installed family is {}",
                quoted(name),
                quoted(closest)
            ),
            Issue::Missing {
                key,
                name,
                closest: None,
            } => write!(formatter, "`{key}` {} is not installed", quoted(name)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub line: Option<usize>,
    pub issue: Issue,
}

impl fmt::Display for Warning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(formatter, "line {line}: {}", self.issue),
            None => write!(formatter, "{}", self.issue),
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

fn contrast(key: &'static str, ink: Rgb, paper: Rgb, least: f64) -> Option<Warning> {
    let ratio = umt_get_contrast_ratio(rgba(ink), rgba(paper)).ok()?;
    (ratio < least).then(|| Warning {
        line: None,
        issue: Issue::Contrast {
            key,
            ratio: (ratio * 100.0).floor() / 100.0,
            least,
        },
    })
}

fn missing(key: &'static str, name: &str, installed: &[String]) -> Option<Warning> {
    if installed.iter().any(|family| family == name) {
        return None;
    }
    let families: Vec<&str> = installed.iter().map(String::as_str).collect();
    Some(Warning {
        line: None,
        issue: Issue::Missing {
            key,
            name: name.to_owned(),
            closest: umt_fuzzy_search(name, &families, CLOSE_FAMILY)
                .into_iter()
                .next()
                .map(|found| found.item),
        },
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
