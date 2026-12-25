use std::collections::HashMap;
#[cfg(not(target_os = "macos"))]
use std::fs;
#[cfg(target_os = "macos")]
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(not(target_os = "macos"))]
const PAGE_SIZE: u64 = 6;
#[cfg(not(target_os = "macos"))]
const CLOCK_TICKS: u64 = 17;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Process {
    parent: u32,
    time: Duration,
    memory: u64,
    name: String,
}

pub struct Table {
    at: Instant,
    processes: HashMap<u32, Process>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    pub cpu: f64,
    pub memory: u64,
    pub busiest: Option<(String, f64)>,
}

#[derive(Debug, PartialEq)]
pub struct Shares {
    pub own: Share,
    pub shells: Vec<Share>,
    pub rest: Share,
}

#[cfg(target_os = "macos")]
fn clock(text: &str) -> Option<Duration> {
    text.split(':')
        .try_fold(0.0, |seconds, part| {
            Some(seconds * 60.0 + part.parse::<f64>().ok()?)
        })
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
}

#[cfg(target_os = "macos")]
fn process(line: &str) -> Option<(u32, Process)> {
    let mut rest = line;
    let mut word = || {
        let (word, after) = rest.trim_start().split_once(' ')?;
        rest = after;
        Some(word)
    };
    let id = word()?.parse().ok()?;
    let parent = word()?.parse().ok()?;
    let memory = word()?.parse::<u64>().ok()? * 1024;
    let time = clock(word()?)?;
    let path = rest.trim();
    Some((
        id,
        Process {
            parent,
            time,
            memory,
            name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        },
    ))
}

#[cfg(target_os = "macos")]
fn processes() -> Option<HashMap<u32, Process>> {
    let output = Command::new("/bin/ps")
        .env("LC_ALL", "C")
        .arg("-Aww")
        .args(["-o", "pid=", "-o", "ppid=", "-o", "rss="])
        .args(["-o", "time=", "-o", "comm="])
        .output()
        .ok()?;
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(process)
            .collect(),
    )
}

#[cfg(not(target_os = "macos"))]
fn auxiliary(vector: &[u8], key: u64) -> Option<u64> {
    let (words, _) = vector.as_chunks::<8>();
    words
        .as_chunks::<2>()
        .0
        .iter()
        .find(|pair| u64::from_ne_bytes(pair[0]) == key)
        .map(|pair| u64::from_ne_bytes(pair[1]))
}

#[cfg(not(target_os = "macos"))]
fn process(line: &str, page: u64, ticks: u64) -> Option<(u32, Process)> {
    let (start, end) = (line.find('(')?, line.rfind(')')?);
    let fields: Vec<&str> = line[end + 1..].split_whitespace().collect();
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    Some((
        line[..start].trim().parse().ok()?,
        Process {
            parent: number(1)? as u32,
            time: Duration::from_secs(number(11)? + number(12)?) / ticks as u32,
            memory: number(21)? * page,
            name: line[start + 1..end].to_owned(),
        },
    ))
}

#[cfg(not(target_os = "macos"))]
fn processes() -> Option<HashMap<u32, Process>> {
    let vector = fs::read("/proc/self/auxv").ok()?;
    let page = auxiliary(&vector, PAGE_SIZE)?;
    let ticks = auxiliary(&vector, CLOCK_TICKS)?;
    Some(
        fs::read_dir("/proc")
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().as_encoded_bytes()[0].is_ascii_digit())
            .filter_map(|entry| fs::read(entry.path().join("stat")).ok())
            .filter_map(|line| process(&String::from_utf8_lossy(&line), page, ticks))
            .collect(),
    )
}

impl Share {
    fn add(&mut self, process: &Process, cpu: f64) {
        self.cpu += cpu;
        self.memory += process.memory;
        if self.busiest.as_ref().is_none_or(|(_, most)| cpu > *most) {
            self.busiest = Some((process.name.clone(), cpu));
        }
    }
}

impl Table {
    pub fn read() -> Option<Table> {
        Some(Table {
            at: Instant::now(),
            processes: processes()?,
        })
    }

    fn shell(&self, id: u32, shells: &[Option<u32>]) -> Option<usize> {
        let mut id = id;
        for _ in 0..self.processes.len() {
            if let Some(index) = shells.iter().position(|shell| *shell == Some(id)) {
                return Some(index);
            }
            id = self.processes.get(&id)?.parent;
        }
        None
    }

    fn cpu(&self, before: &Table, id: u32, process: &Process) -> f64 {
        let spent = before
            .processes
            .get(&id)
            .and_then(|before| process.time.checked_sub(before.time))
            .unwrap_or(process.time);
        100.0 * spent.as_secs_f64() / self.at.duration_since(before.at).as_secs_f64()
    }

    pub fn shares(&self, before: &Table, own: u32, shells: &[Option<u32>]) -> Shares {
        let mut shares = Shares {
            own: Share::default(),
            shells: vec![Share::default(); shells.len()],
            rest: Share::default(),
        };
        for (&id, process) in &self.processes {
            let share = if id == own {
                &mut shares.own
            } else if let Some(index) = self.shell(id, shells) {
                &mut shares.shells[index]
            } else {
                &mut shares.rest
            };
            share.add(process, self.cpu(before, id, process));
        }
        shares
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    fn table(at: Instant, rows: &[(u32, u32, u64, &str)]) -> Table {
        Table {
            at,
            processes: rows
                .iter()
                .map(|&(id, parent, millis, name)| {
                    (
                        id,
                        Process {
                            parent,
                            time: Duration::from_millis(millis),
                            memory: MIB,
                            name: name.to_owned(),
                        },
                    )
                })
                .collect(),
        }
    }

    fn shares(
        before: &[(u32, u32, u64, &str)],
        after: &[(u32, u32, u64, &str)],
        shells: &[Option<u32>],
    ) -> Shares {
        let start = Instant::now();
        table(start + Duration::from_secs(2), after).shares(&table(start, before), 10, shells)
    }

    #[test]
    fn processor_time_is_given_for_each_second_between_two_tables() {
        let shares = shares(&[(10, 1, 4000, "dartel")], &[(10, 1, 5000, "dartel")], &[]);
        assert_eq!(
            shares.own,
            Share {
                cpu: 50.0,
                memory: MIB,
                busiest: Some(("dartel".to_owned(), 50.0)),
            }
        );
    }

    #[test]
    fn programs_below_a_shell_count_for_its_tab() {
        let shares = shares(
            &[
                (10, 1, 0, "dartel"),
                (20, 10, 0, "zsh"),
                (21, 20, 0, "claude"),
                (22, 21, 0, "rg"),
                (30, 10, 0, "zsh"),
            ],
            &[
                (10, 1, 0, "dartel"),
                (20, 10, 0, "zsh"),
                (21, 20, 1000, "claude"),
                (22, 21, 500, "rg"),
                (30, 10, 200, "zsh"),
            ],
            &[Some(20), Some(30)],
        );
        assert_eq!(
            shares.shells,
            [
                Share {
                    cpu: 75.0,
                    memory: 3 * MIB,
                    busiest: Some(("claude".to_owned(), 50.0)),
                },
                Share {
                    cpu: 10.0,
                    memory: MIB,
                    busiest: Some(("zsh".to_owned(), 10.0)),
                },
            ]
        );
    }

    #[test]
    fn programs_outside_every_shell_count_for_the_rest() {
        let shares = shares(
            &[
                (1, 0, 0, "init"),
                (10, 1, 0, "dartel"),
                (40, 1, 0, "Safari"),
            ],
            &[
                (1, 0, 0, "init"),
                (10, 1, 0, "dartel"),
                (40, 1, 600, "Safari"),
            ],
            &[Some(20)],
        );
        assert_eq!(shares.rest.busiest, Some(("Safari".to_owned(), 30.0)));
        assert_eq!(shares.rest.memory, 2 * MIB);
        assert_eq!(shares.shells, [Share::default()]);
    }

    #[test]
    fn tab_without_a_shell_has_no_programs() {
        let rows = [(10, 1, 0, "dartel"), (20, 10, 0, "zsh")];
        assert_eq!(shares(&rows, &rows, &[None]).shells, [Share::default()]);
    }

    #[test]
    fn program_that_started_after_the_first_table_counts_from_zero() {
        let shares = shares(&[], &[(40, 1, 200, "make")], &[]);
        assert_eq!(shares.rest.busiest, Some(("make".to_owned(), 10.0)));
    }

    #[test]
    fn program_that_took_the_number_of_an_ended_one_counts_from_zero() {
        let shares = shares(&[(40, 1, 9000, "old")], &[(40, 1, 200, "new")], &[]);
        assert_eq!(shares.rest.busiest, Some(("new".to_owned(), 10.0)));
    }

    #[test]
    fn parents_that_form_a_loop_end_the_search_for_a_shell() {
        let rows = [(40, 41, 0, "one"), (41, 40, 0, "other")];
        assert_eq!(shares(&rows, &rows, &[Some(20)]).rest.memory, 2 * MIB);
    }

    #[test]
    fn table_of_this_computer_holds_this_process() {
        let table = Table::read().unwrap();
        let process = &table.processes[&std::process::id()];
        assert!(process.memory > 0);
        assert!(table.processes.contains_key(&process.parent));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn line_of_ps_gives_the_last_part_of_the_path() {
        assert_eq!(
            process("  812     1  34560   3:07.25 /Applications/Google Chrome.app/Google Chrome"),
            Some((
                812,
                Process {
                    parent: 1,
                    time: Duration::from_millis(187_250),
                    memory: 34560 * 1024,
                    name: "Google Chrome".to_owned(),
                }
            ))
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn line_of_ps_without_every_column_is_left_out() {
        assert_eq!(process("812 1 34560"), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn line_of_proc_is_read_past_parentheses_in_the_name() {
        let line =
            "812 (tmux: (1) x) S 7 812 812 0 -1 4194560 100 0 0 0 250 50 9 9 20 0 1 0 5 1000 30 0";
        assert_eq!(
            process(line, 4096, 100),
            Some((
                812,
                Process {
                    parent: 7,
                    time: Duration::from_secs(3),
                    memory: 30 * 4096,
                    name: "tmux: (1) x".to_owned(),
                }
            ))
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn line_of_proc_without_every_field_is_left_out() {
        assert_eq!(process("812 (sh) S 7", 4096, 100), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn auxiliary_vector_gives_the_value_after_its_key() {
        let vector: Vec<u8> = [PAGE_SIZE, 4096, CLOCK_TICKS, 100, 0, 0]
            .iter()
            .flat_map(|word| word.to_ne_bytes())
            .collect();
        assert_eq!(auxiliary(&vector, CLOCK_TICKS), Some(100));
        assert_eq!(auxiliary(&vector, 5), None);
    }
}
