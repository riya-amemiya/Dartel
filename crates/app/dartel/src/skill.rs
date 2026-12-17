use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const TEXT: &str = include_str!("../skill/SKILL.md");

fn destination(home: &Path) -> PathBuf {
    home.join(".claude/skills/dartel/SKILL.md")
}

fn write(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, TEXT)
}

pub fn export(home: Option<&Path>) -> Result<PathBuf, String> {
    let home = home
        .filter(|home| home.is_absolute())
        .ok_or_else(|| "the skill was not exported: the home directory is unknown".to_owned())?;
    let path = destination(home);
    write(&path)
        .map_err(|error| format!("the skill was not exported to {}: {error}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::iter;
    use std::process;

    use hc_internal::args::HIDE;

    use super::*;
    use crate::arguments::DARTEL;

    fn scratch(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("dartel-skill-{}-{name}", process::id()));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn names() -> Vec<String> {
        DARTEL
            .subcommands
            .iter()
            .flat_map(|command| {
                iter::once(command.name.to_owned()).chain(
                    command
                        .subcommands
                        .iter()
                        .filter(|sub| !sub.has(HIDE))
                        .map(|sub| format!("{} {}", command.name, sub.name)),
                )
            })
            .collect()
    }

    #[test]
    fn destination_is_the_personal_skill_file_under_the_home_directory() {
        assert_eq!(
            destination(Path::new("/home/u")),
            PathBuf::from("/home/u/.claude/skills/dartel/SKILL.md")
        );
    }

    #[test]
    fn export_creates_the_missing_directories() {
        let home = scratch("empty");
        let path = export(Some(&home)).unwrap();
        assert_eq!(path, home.join(".claude/skills/dartel/SKILL.md"));
        assert_eq!(fs::read_to_string(&path).unwrap(), TEXT);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn export_replaces_an_existing_file() {
        let home = scratch("existing");
        let path = destination(&home);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "changed by hand").unwrap();
        export(Some(&home)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), TEXT);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn export_reports_a_destination_that_cannot_be_created() {
        let directory = scratch("file");
        let home = directory.join("home");
        fs::write(&home, "").unwrap();
        let error = export(Some(&home)).unwrap_err();
        assert!(error.starts_with(&format!(
            "the skill was not exported to {}: ",
            destination(&home).display()
        )));
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn export_without_a_home_directory_reports_it() {
        assert_eq!(
            export(None),
            Err("the skill was not exported: the home directory is unknown".to_owned())
        );
    }

    #[test]
    fn export_refuses_a_relative_home_directory() {
        assert_eq!(
            export(Some(Path::new(""))),
            Err("the skill was not exported: the home directory is unknown".to_owned())
        );
    }

    #[test]
    fn text_starts_with_front_matter_that_names_the_skill() {
        assert!(TEXT.starts_with("---\nname: dartel\ndescription: "));
    }

    #[test]
    fn text_stays_under_500_lines() {
        assert!(TEXT.lines().count() < 500);
    }

    #[test]
    fn names_hold_each_command_and_its_visible_subcommands() {
        let names = names();
        for name in [
            "config save",
            "config",
            "mux attach",
            "serve allow",
            "find",
            "connect",
        ] {
            assert!(names.iter().any(|known| known == name), "{name}");
        }
        assert!(!names.iter().any(|known| known == "mux server"));
    }

    #[test]
    fn text_names_every_subcommand_of_the_table() {
        for name in names() {
            assert!(
                TEXT.contains(&format!("\"$DARTEL_BIN\" {name}")),
                "the skill has no line for {name}"
            );
        }
    }
}
