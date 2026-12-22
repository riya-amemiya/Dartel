use std::fmt;

use dartel_color::Rgb;

use crate::Config;
use crate::from_toml::edits;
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
    Lacking {
        key: &'static str,
        name: String,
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
            Issue::Lacking { key, name } => write!(
                formatter,
                "`{key}` {} is not a feature of the font",
                quoted(name)
            ),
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

fn contrast(key: &'static str, ink: Rgb, paper: Rgb, least: f64) -> Option<Warning> {
    let ratio = ink.contrast(paper);
    (ratio < least).then(|| Warning {
        line: None,
        issue: Issue::Contrast {
            key,
            ratio: (ratio * 100.0).floor() / 100.0,
            least,
        },
    })
}

fn closest_family<'f>(name: &str, installed: &'f [String]) -> Option<&'f str> {
    let length = name.chars().count();
    let lower = name.to_lowercase();
    installed
        .iter()
        .filter_map(|family| {
            let longest = length.max(family.chars().count()) as f64;
            let distance = edits(&lower, &family.to_lowercase(), false) as f64;
            (distance <= longest * (1.0 - CLOSE_FAMILY))
                .then_some((family.as_str(), 1.0 - distance / longest))
        })
        .min_by(|(_, first), (_, second)| second.total_cmp(first))
        .map(|(family, _)| family)
}

fn missing(key: &'static str, name: &str, installed: &[String]) -> Option<Warning> {
    if installed.iter().any(|family| family == name) {
        return None;
    }
    Some(Warning {
        line: None,
        issue: Issue::Missing {
            key,
            name: name.to_owned(),
            closest: closest_family(name, installed).map(str::to_owned),
        },
    })
}

impl Config {
    #[must_use]
    pub fn warnings(&self, installed: &[String], features: &[[u8; 4]]) -> Vec<Warning> {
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
        .chain(
            self.font_features
                .iter()
                .filter(|feature| !features.contains(&feature.tag))
                .map(|feature| Warning {
                    line: None,
                    issue: Issue::Lacking {
                        key: "font.features",
                        name: feature.name(),
                    },
                }),
        )
        .collect()
    }
}
