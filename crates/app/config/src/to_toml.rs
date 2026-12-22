use std::fmt::Write as _;

use dartel_color::Rgb;

use crate::hosts::written;
use crate::keys::Action;
use crate::{Ambiguous, Config, Ligatures, SHADES};

pub(crate) fn listed(names: &[String]) -> String {
    format!(
        "[{}]",
        names
            .iter()
            .map(|name| quoted(name))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn hex(rgb: Rgb) -> String {
    format!("\"#{:02X}{:02X}{:02X}\"", rgb.r, rgb.g, rgb.b)
}

#[must_use]
pub fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(quoted, "\\u{:04X}", u32::from(c));
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

impl Config {
    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut text = format!(
            "[interface]\nlanguage = {}\n\n[control]\nenabled = {}\nscope = {}\n\n[clipboard]\nread = {}\n\n[paste]\nconfirm = {}\n\n[font]\nfamily = {}\nfallback = {}\nsize = {:?}\ncell-height = {}\ncell-width = {}\nligatures = {}\nfeatures = {}\nambiguous-wide = {}\n\n[window]\ncolumns = {}\nlines = {}\npadding = {:?}\n\n[scrollback]\nlines = {}\n\n[keyboard]\noption-as-meta = {}\n\n[cursor]\nshape = {}\nblink = {}\n\n[shell]\nprogram = {}\narguments = {}\ndirectory = {}\nhold = {}\n\n[mouse]\nhide-while-typing = {}\n\n[remote]\nport = {}\nbind = {}\nhosts = {}\n\n[colors]\nforeground = {}\nbackground = {}\ncursor = {}\n",
            quoted(self.language.code()),
            self.control,
            quoted(self.control_scope.name()),
            self.clipboard_read,
            self.paste.confirm,
            quoted(&self.font_family),
            listed(&self.font_fallback),
            self.font_size,
            self.cell_height,
            self.cell_width,
            self.ligatures == Ligatures::On,
            listed(
                &self
                    .font_features
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            ),
            self.ambiguous == Ambiguous::Wide,
            self.columns,
            self.lines,
            self.padding,
            self.scrollback,
            quoted(self.option_as_meta.code()),
            quoted(self.cursor_shape.name()),
            self.cursor_blink,
            quoted(&self.program),
            listed(&self.arguments),
            quoted(&self.directory),
            quoted(self.hold.name()),
            self.mouse.hide_while_typing,
            self.remote.port,
            quoted(&self.remote.bind.to_string()),
            written(&self.remote.hosts),
            hex(self.foreground),
            hex(self.background),
            hex(self.cursor),
        );
        for (section, shades) in [("normal", &self.ansi[..8]), ("bright", &self.ansi[8..])] {
            let _ = write!(text, "\n[colors.{section}]\n");
            for (name, rgb) in SHADES.iter().zip(shades) {
                let _ = writeln!(text, "{name} = {}", hex(*rgb));
            }
        }
        let _ = write!(
            text,
            "\n[colors.selection]\nbackground = {}\nforeground = {}\n",
            hex(self.selection_background),
            self.selection_foreground.map_or_else(|| quoted(""), hex),
        );
        text.push_str("\n[keys]\n");
        for action in Action::ALL {
            let shortcut = self
                .keys
                .get(action)
                .map_or_default(|shortcut| shortcut.to_string());
            let _ = writeln!(text, "{} = {}", action.name(), quoted(&shortcut));
        }
        text
    }
}
