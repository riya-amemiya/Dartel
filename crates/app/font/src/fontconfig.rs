use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::xml::{self, Element};

pub(crate) struct Vars {
    pub(crate) home: Option<String>,
    pub(crate) config_home: Option<String>,
    pub(crate) data_home: Option<String>,
    pub(crate) config_file: Option<String>,
}

impl Vars {
    pub(crate) fn read() -> Vars {
        Vars {
            home: env::var("HOME").ok(),
            config_home: env::var("XDG_CONFIG_HOME").ok(),
            data_home: env::var("XDG_DATA_HOME").ok(),
            config_file: env::var("FONTCONFIG_FILE").ok(),
        }
    }

    fn expand(&self, path: &str) -> PathBuf {
        let path = Path::new(path);
        match path.strip_prefix("~") {
            Ok(rest) => Path::new(self.home.as_deref().unwrap_or("/")).join(rest),
            Err(_) => path.to_path_buf(),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Dir,
    Include,
}

#[derive(Default)]
pub(crate) struct Fontconfig {
    files: HashSet<PathBuf>,
    pub(crate) dirs: Vec<PathBuf>,
    pub(crate) monospace: Option<String>,
}

impl Fontconfig {
    pub(crate) fn read(vars: &Vars) -> Fontconfig {
        let mut config = Fontconfig::default();
        if let Some(file) = &vars.config_file {
            config.merge(Path::new(file), vars);
        } else {
            let user = vars.config_home.as_ref().map(PathBuf::from).or_else(|| {
                vars.home
                    .as_ref()
                    .map(|home| Path::new(home).join(".config"))
            });
            if user.is_none_or(|dir| {
                config
                    .merge(&dir.join("fontconfig/fonts.conf"), vars)
                    .is_none()
            }) {
                config.merge(Path::new("/etc/fonts/local.conf"), vars);
            }
            config.merge(Path::new("/etc/fonts/fonts.conf"), vars);
        }
        config
    }

    fn merge(&mut self, path: &Path, vars: &Vars) -> Option<()> {
        if !self.files.insert(fs::canonicalize(path).ok()?) {
            return Some(());
        }
        let root = xml::parse(&fs::read_to_string(path).ok()?)?;
        if root.name() != "fontconfig" {
            return None;
        }
        for part in root.elements() {
            match part.name() {
                "dir" => {
                    let dir = locate(part, Kind::Dir, path, vars)?;
                    self.dirs.push(dir);
                }
                "reset-dirs" => self.dirs.clear(),
                "include" => {
                    let target = locate(part, Kind::Include, path, vars)?;
                    self.include(&target, vars);
                }
                "alias" => self.alias(part)?,
                _ => {}
            }
        }
        Some(())
    }

    fn include(&mut self, path: &Path, vars: &Vars) {
        let Ok(metadata) = fs::metadata(path) else {
            return;
        };
        if metadata.is_file() {
            self.merge(path, vars);
        } else if metadata.is_dir()
            && let Ok(entries) = fs::read_dir(path)
        {
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .filter(|entry| {
                    entry
                        .file_type()
                        .is_ok_and(|kind| kind.is_file() || kind.is_symlink())
                })
                .map(|entry| entry.path())
                .collect();
            files.sort();
            for file in files {
                self.merge(&file, vars);
            }
        }
    }

    fn alias(&mut self, part: &Element) -> Option<()> {
        let mut name = "";
        let mut first: [Option<&str>; 3] = [None; 3];
        for child in part.elements() {
            let slot = match child.name() {
                "family" => {
                    name = child.text()?;
                    continue;
                }
                "prefer" => 0,
                "accept" => 1,
                "default" => 2,
                _ => continue,
            };
            first[slot] = first[slot].or_else(|| {
                child
                    .elements()
                    .filter(|family| family.name() == "family")
                    .find_map(Element::text)
            });
        }
        if name.eq_ignore_ascii_case("monospace")
            && let Some(family) = first.into_iter().flatten().next()
        {
            self.monospace = Some(family.to_owned());
        }
        Some(())
    }
}

fn locate(part: &Element, kind: Kind, config: &Path, vars: &Vars) -> Option<PathBuf> {
    let prefix = part.attribute("prefix").unwrap_or("default");
    if !matches!(prefix, "default" | "cwd" | "xdg" | "relative") {
        return None;
    }
    let path = vars.expand(part.text()?);
    if path.is_absolute() {
        return Some(path);
    }
    Some(match (prefix, kind) {
        ("default", Kind::Include) => Path::new("/etc/fonts").join(path),
        ("relative", _) => config.parent().unwrap_or(Path::new(".")).join(path),
        ("xdg", Kind::Dir) => vars
            .expand(vars.data_home.as_deref().unwrap_or("~/.local/share"))
            .join(path),
        ("xdg", Kind::Include) => vars
            .expand(vars.config_home.as_deref().unwrap_or("~/.config"))
            .join(path),
        _ => Path::new(".").join(path),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::{env, fs, process};

    use super::{Fontconfig, Vars};

    fn scratch(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("dartel-fontconfig-{}-{name}", process::id()));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn vars(dir: &Path, file: &str) -> Vars {
        Vars {
            home: Some(dir.join("home").to_string_lossy().into_owned()),
            config_home: None,
            data_home: None,
            config_file: Some(dir.join(file).to_string_lossy().into_owned()),
        }
    }

    fn config(body: &str) -> String {
        format!("<?xml version=\"1.0\"?>\n<fontconfig>\n{body}\n</fontconfig>\n")
    }

    #[test]
    fn dirs_resolve_each_prefix() {
        let dir = scratch("prefixes");
        fs::write(
            dir.join("fonts.conf"),
            config(
                "<dir>/usr/share/fonts</dir><dir prefix=\"xdg\">fonts</dir><dir>~/.fonts</dir><dir prefix=\"relative\">here</dir><dir>there</dir>",
            ),
        )
        .unwrap();
        let read = Fontconfig::read(&vars(&dir, "fonts.conf"));
        let home = dir.join("home");
        assert_eq!(
            read.dirs,
            [
                PathBuf::from("/usr/share/fonts"),
                home.join(".local/share/fonts"),
                home.join(".fonts"),
                dir.join("here"),
                PathBuf::from("./there"),
            ]
        );
    }

    #[test]
    fn include_reads_a_directory_in_name_order_and_reset_clears_dirs() {
        let dir = scratch("include");
        fs::create_dir(dir.join("conf.d")).unwrap();
        fs::write(dir.join("conf.d/20-b.conf"), config("<dir>/b</dir>")).unwrap();
        fs::write(
            dir.join("conf.d/10-a.conf"),
            config("<reset-dirs/><dir>/a</dir>"),
        )
        .unwrap();
        fs::write(dir.join("conf.d/README"), "not xml").unwrap();
        fs::write(
            dir.join("fonts.conf"),
            config(
                "<dir>/first</dir><include prefix=\"relative\">conf.d</include><dir>/last</dir>",
            ),
        )
        .unwrap();
        let read = Fontconfig::read(&vars(&dir, "fonts.conf"));
        assert_eq!(
            read.dirs,
            [Path::new("/a"), Path::new("/b"), Path::new("/last")]
        );
    }

    #[test]
    fn last_monospace_alias_names_the_family() {
        let dir = scratch("alias");
        fs::write(
            dir.join("fonts.conf"),
            config(
                "<alias><family>monospace</family><prefer><family>First</family></prefer></alias>\
                 <alias><family>serif</family><prefer><family>Serif</family></prefer></alias>\
                 <alias><family>Monospace</family><default><family>Default</family></default><accept><family>Accepted</family></accept></alias>",
            ),
        )
        .unwrap();
        let read = Fontconfig::read(&vars(&dir, "fonts.conf"));
        assert_eq!(read.monospace.as_deref(), Some("Accepted"));
    }

    #[test]
    fn unknown_prefix_stops_the_rest_of_its_file() {
        let dir = scratch("stop");
        fs::write(
            dir.join("fonts.conf"),
            config("<dir>/kept</dir><dir prefix=\"elsewhere\">x</dir><dir>/lost</dir>"),
        )
        .unwrap();
        let read = Fontconfig::read(&vars(&dir, "fonts.conf"));
        assert_eq!(read.dirs, [Path::new("/kept")]);
    }

    #[test]
    fn file_read_twice_counts_once() {
        let dir = scratch("twice");
        fs::write(dir.join("other.conf"), config("<dir>/other</dir>")).unwrap();
        fs::write(
            dir.join("fonts.conf"),
            config("<include prefix=\"relative\">other.conf</include><include prefix=\"relative\">./other.conf</include>"),
        )
        .unwrap();
        let read = Fontconfig::read(&vars(&dir, "fonts.conf"));
        assert_eq!(read.dirs, [Path::new("/other")]);
    }
}
