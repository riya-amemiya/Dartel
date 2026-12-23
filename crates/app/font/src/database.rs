use std::cmp::Ordering;
use std::collections::HashSet;
use std::env;
use std::ffi::OsStr;
use std::fs::{self, DirEntry, FileType};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use hc_internal::par;

use super::coverage::Coverage;
#[cfg(not(target_os = "macos"))]
use super::fontconfig::{Fontconfig, Vars};
use super::{FALLBACKS, sfnt};

const NORMAL: u16 = 400;
const BOLD: u16 = 700;
const STRETCH: u16 = 5;
const STYLES: [(u16, Style); 4] = [
    (NORMAL, Style::Normal),
    (BOLD, Style::Normal),
    (NORMAL, Style::Italic),
    (BOLD, Style::Italic),
];
const EXTENSIONS: [&str; 8] = ["ttf", "ttc", "TTF", "TTC", "otf", "otc", "OTF", "OTC"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Normal,
    Italic,
    Oblique,
}

pub(crate) struct Info {
    pub(crate) path: PathBuf,
    pub(crate) file: usize,
    pub(crate) index: u32,
    pub(crate) families: Vec<String>,
    pub(crate) style: Style,
    pub(crate) weights: [u16; 2],
    pub(crate) stretch: u16,
    pub(crate) monospaced: bool,
}

impl Info {
    fn weight(&self, wanted: u16) -> u16 {
        let [lightest, heaviest] = self.weights;
        wanted.max(lightest).min(heaviest)
    }
}

pub(crate) struct Database {
    faces: Vec<Info>,
    monospace: String,
    coverage: OnceLock<Coverage>,
}

#[cfg(target_os = "macos")]
fn directories() -> (Vec<PathBuf>, String) {
    let mut directories = vec![
        PathBuf::from("/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts"),
    ];
    if let Ok(assets) = fs::read_dir("/System/Library/AssetsV2") {
        directories.extend(
            assets
                .flatten()
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("com_apple_MobileAsset_Font")
                })
                .map(|entry| entry.path()),
        );
    }
    directories.push(PathBuf::from("/Network/Library/Fonts"));
    directories.extend(
        env::var("HOME")
            .ok()
            .map(|home| Path::new(&home).join("Library/Fonts")),
    );
    (directories, String::from("Courier New"))
}

#[cfg(not(target_os = "macos"))]
fn directories() -> (Vec<PathBuf>, String) {
    let config = Fontconfig::read(&Vars::read());
    let monospace = config
        .monospace
        .unwrap_or_else(|| String::from("Courier New"));
    if !config.dirs.is_empty() {
        return (config.dirs, monospace);
    }
    let mut directories = vec![
        PathBuf::from("/usr/share/fonts/"),
        PathBuf::from("/usr/local/share/fonts/"),
    ];
    if let Ok(home) = env::var("HOME") {
        directories.push(Path::new(&home).join(".fonts"));
        directories.push(Path::new(&home).join(".local/share/fonts"));
    }
    (directories, monospace)
}

fn resolve(entry: &DirEntry, seen: &mut HashSet<PathBuf>) -> Option<(PathBuf, FileType)> {
    let path = entry.path();
    let kind = entry.file_type().ok()?;
    let (path, kind) = if kind.is_symlink() {
        (
            fs::canonicalize(&path).ok()?,
            fs::metadata(&path).ok()?.file_type(),
        )
    } else {
        (path, kind)
    };
    seen.insert(path.clone()).then_some((path, kind))
}

fn scan(directory: &Path, seen: &mut HashSet<PathBuf>, found: &mut impl FnMut(PathBuf)) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let Some((path, kind)) = resolve(&entry, seen) else {
            continue;
        };
        if kind.is_file()
            && path
                .extension()
                .and_then(OsStr::to_str)
                .is_some_and(|extension| EXTENSIONS.contains(&extension))
        {
            found(path);
        } else if kind.is_dir() {
            scan(&path, seen, found);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn parse(files: &Mutex<Receiver<(usize, PathBuf)>>, faces: &Mutex<Vec<(usize, Vec<Info>)>>) {
    let mut mine = Vec::new();
    loop {
        let next = lock(files).recv();
        let Ok((file, path)) = next else {
            break;
        };
        mine.push((file, sfnt::faces(&path, file)));
    }
    lock(faces).append(&mut mine);
}

fn rank(face: &Info, weight: u16, style: Style) -> (u16, u8, u32) {
    const FAR: u32 = 1 << 16;
    let stretch = match face.stretch.cmp(&STRETCH) {
        Ordering::Equal => 0,
        Ordering::Less => 1 + STRETCH - face.stretch,
        Ordering::Greater => 16 + face.stretch - STRETCH,
    };
    let slant = match (style, face.style) {
        (Style::Normal, Style::Normal)
        | (Style::Italic, Style::Italic)
        | (Style::Oblique, Style::Oblique) => 0,
        (Style::Normal | Style::Italic, Style::Oblique) | (Style::Oblique, Style::Italic) => 1,
        (_, Style::Normal) | (Style::Normal, Style::Italic) => 2,
    };
    let found = face.weight(weight);
    let distance = u32::from(found.abs_diff(weight));
    let near = if found == weight {
        0
    } else if ((400..450).contains(&weight) && found == 500)
        || ((450..=500).contains(&weight) && found == 400)
    {
        1
    } else if (weight <= 500) == (found < weight) {
        2 + distance
    } else {
        2 + FAR + distance
    };
    (stretch, slant, near)
}

fn choose<'a>(
    faces: impl Iterator<Item = (usize, &'a Info)>,
    weight: u16,
    style: Style,
) -> Option<usize> {
    faces
        .min_by_key(|(_, face)| rank(face, weight, style))
        .map(|(id, _)| id)
}

impl Database {
    pub(crate) fn new(faces: Vec<Info>, monospace: String) -> Database {
        Database {
            faces,
            monospace,
            coverage: OnceLock::new(),
        }
    }

    pub(crate) fn load() -> Database {
        Database::gather(directories)
    }

    pub(crate) fn open(directory: PathBuf) -> Database {
        Database::gather(|| (vec![directory], String::new()))
    }

    fn gather(source: impl FnOnce() -> (Vec<PathBuf>, String)) -> Database {
        let lease = par::lease(par::threads().saturating_sub(1));
        let (sender, receiver) = mpsc::channel();
        let files = Mutex::new(receiver);
        let faces = Mutex::new(Vec::new());
        let monospace = par::scope(|scope| {
            for _ in 0..lease.helpers() {
                scope.spawn(|| parse(&files, &faces));
            }
            let (directories, monospace) = source();
            let mut seen = HashSet::new();
            let mut count = 0;
            for directory in &directories {
                scan(directory, &mut seen, &mut |path| {
                    let _ = sender.send((count, path));
                    count += 1;
                });
            }
            drop(sender);
            parse(&files, &faces);
            monospace
        });
        let mut faces = faces.into_inner().unwrap_or_else(PoisonError::into_inner);
        faces.sort_unstable_by_key(|&(file, _)| file);
        Database::new(
            faces.into_iter().flat_map(|(_, faces)| faces).collect(),
            monospace,
        )
    }

    pub(crate) fn faces(&self) -> &[Info] {
        &self.faces
    }

    pub(crate) fn monospace(&self) -> &str {
        &self.monospace
    }

    pub(crate) fn order(&self) -> impl Iterator<Item = usize> + '_ {
        FALLBACKS
            .iter()
            .filter_map(|name| self.family(name))
            .chain(
                self.faces
                    .iter()
                    .enumerate()
                    .filter(|(_, face)| face.monospaced)
                    .map(|(id, _)| id),
            )
            .chain(0..self.faces.len())
    }

    pub(crate) fn index(&self) {
        self.coverage.get_or_init(|| Coverage::read(self));
    }

    pub(crate) fn coverage(&self) -> Option<&Coverage> {
        self.coverage.get()
    }

    fn query(&self, family: &str, weight: u16, style: Style) -> Option<usize> {
        choose(
            self.faces
                .iter()
                .enumerate()
                .filter(|(_, face)| face.families.iter().any(|name| name == family)),
            weight,
            style,
        )
    }

    pub(crate) fn family(&self, family: &str) -> Option<usize> {
        self.query(family, NORMAL, Style::Normal)
    }

    pub(crate) fn styled(&self, id: usize, style: usize) -> Option<usize> {
        let family = self.faces[id].families.first()?;
        let (weight, style) = STYLES[style];
        self.query(family, weight, style)
    }

    pub(crate) fn weight(&self, id: usize, style: usize) -> Option<u16> {
        let (weight, _) = STYLES[style];
        Some(self.faces.get(id)?.weight(weight))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{BOLD, Database, Info, NORMAL, Style, choose};

    fn face(weight: u16, style: Style, stretch: u16) -> Info {
        Info {
            path: PathBuf::new(),
            file: 0,
            index: 0,
            families: Vec::new(),
            style,
            weights: [weight; 2],
            stretch,
            monospaced: false,
        }
    }

    fn pick(faces: &[Info], weight: u16, style: Style) -> Option<usize> {
        choose(faces.iter().enumerate(), weight, style)
    }

    #[test]
    fn exact_weight_and_style_win() {
        let faces = [
            face(NORMAL, Style::Normal, 5),
            face(BOLD, Style::Normal, 5),
            face(NORMAL, Style::Italic, 5),
            face(BOLD, Style::Italic, 5),
        ];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(0));
        assert_eq!(pick(&faces, BOLD, Style::Normal), Some(1));
        assert_eq!(pick(&faces, NORMAL, Style::Italic), Some(2));
        assert_eq!(pick(&faces, BOLD, Style::Italic), Some(3));
    }

    #[test]
    fn bold_takes_the_nearest_heavier_weight_before_a_lighter_one() {
        let faces = [face(600, Style::Normal, 5), face(900, Style::Normal, 5)];
        assert_eq!(pick(&faces, BOLD, Style::Normal), Some(1));
        let faces = [face(300, Style::Normal, 5), face(600, Style::Normal, 5)];
        assert_eq!(pick(&faces, BOLD, Style::Normal), Some(1));
    }

    #[test]
    fn normal_takes_medium_then_the_nearest_lighter_weight() {
        let faces = [face(300, Style::Normal, 5), face(500, Style::Normal, 5)];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(1));
        let faces = [
            face(300, Style::Normal, 5),
            face(200, Style::Normal, 5),
            face(600, Style::Normal, 5),
        ];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(0));
        let faces = [face(600, Style::Normal, 5), face(800, Style::Normal, 5)];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(0));
    }

    #[test]
    fn variable_face_takes_every_weight_of_its_range() {
        let faces = [
            face(500, Style::Normal, 5),
            Info {
                weights: [300, 600],
                ..face(300, Style::Normal, 5)
            },
            face(BOLD, Style::Normal, 5),
        ];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(1));
        assert_eq!(pick(&faces[..2], BOLD, Style::Normal), Some(1));
        assert_eq!(pick(&faces, BOLD, Style::Normal), Some(2));
        assert_eq!(faces[1].weight(NORMAL), NORMAL);
        assert_eq!(faces[1].weight(BOLD), 600);
        assert_eq!(faces[1].weight(200), 300);
    }

    #[test]
    fn italic_falls_back_to_oblique_and_then_upright() {
        let faces = [
            face(NORMAL, Style::Normal, 5),
            face(NORMAL, Style::Oblique, 5),
        ];
        assert_eq!(pick(&faces, NORMAL, Style::Italic), Some(1));
        let faces = [face(NORMAL, Style::Normal, 5)];
        assert_eq!(pick(&faces, NORMAL, Style::Italic), Some(0));
    }

    #[test]
    fn normal_width_comes_before_a_narrower_and_then_a_wider_one() {
        let faces = [
            face(NORMAL, Style::Normal, 3),
            face(NORMAL, Style::Normal, 5),
        ];
        assert_eq!(pick(&faces, BOLD, Style::Normal), Some(1));
        let faces = [
            face(NORMAL, Style::Normal, 7),
            face(NORMAL, Style::Normal, 4),
            face(NORMAL, Style::Normal, 3),
        ];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(1));
        let faces = [
            face(NORMAL, Style::Normal, 8),
            face(NORMAL, Style::Normal, 7),
        ];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(1));
    }

    #[test]
    fn first_of_equal_faces_wins() {
        let faces = [face(BOLD, Style::Normal, 5), face(BOLD, Style::Normal, 5)];
        assert_eq!(pick(&faces, NORMAL, Style::Normal), Some(0));
    }

    fn member(family: &str, weight: u16, style: Style) -> Info {
        Info {
            families: vec![String::from(family)],
            ..face(weight, style, 5)
        }
    }

    fn styled(faces: Vec<Info>, id: usize) -> [Option<usize>; 4] {
        let database = Database::new(faces, String::new());
        [0, 1, 2, 3].map(|style| database.styled(id, style))
    }

    #[test]
    fn styled_faces_come_from_the_family_of_the_face() {
        let faces = vec![
            member("Mincho", BOLD, Style::Italic),
            member("Gothic", NORMAL, Style::Normal),
            member("Gothic", NORMAL, Style::Italic),
            member("Gothic", BOLD, Style::Normal),
            member("Gothic", BOLD, Style::Italic),
        ];
        assert_eq!(styled(faces, 1), [Some(1), Some(3), Some(2), Some(4)]);
    }

    #[test]
    fn face_without_a_family_name_has_no_styled_face() {
        assert_eq!(styled(vec![face(NORMAL, Style::Normal, 5)], 0), [None; 4]);
    }
}
