use std::num::NonZero;
use std::ops::Range;
use std::sync::LazyLock;

pub use hc_internal::grep::matcher::Match;
use hc_internal::grep::matcher::Matcher;
use hc_internal::grep::regex::{Error, RegexMatcher, RegexMatcherBuilder};
use hc_internal::grep::searcher::split_chunks;
use hc_internal::memchr::{memchr, memrchr};
use hc_internal::re::Regex;
use hc_internal::walker::tree_threads;

const PARALLEL_THRESHOLD: usize = 1 << 20;
const BLOCK: usize = 1 << 16;

static URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?:https?|ftp|file)://[^\s<>"'`\\^{}|]+"#).ok());

fn occurrences(bytes: &[u8], wanted: u8) -> usize {
    bytes.iter().map(|&byte| usize::from(byte == wanted)).sum()
}

fn trimmed(url: &[u8]) -> usize {
    let mut end = url.len();
    loop {
        let count = |wanted: u8| occurrences(&url[..end], wanted);
        match url[..end].last() {
            Some(b'.' | b',' | b';' | b':' | b'!' | b'?') => end -= 1,
            Some(b')') if count(b')') > count(b'(') => end -= 1,
            Some(b']') if count(b']') > count(b'[') => end -= 1,
            _ => return end,
        }
    }
}

#[must_use]
pub fn url_at(text: &[u8], offset: usize) -> Option<Range<usize>> {
    URL.as_ref()?
        .find_iter(text)
        .map(|found| found.start()..found.start() + trimmed(found.as_bytes()))
        .find(|range| range.contains(&offset))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Case {
    Sensitive,
    Insensitive,
    #[default]
    Smart,
}

#[derive(Clone, Debug)]
pub struct Query(RegexMatcher);

impl Query {
    pub fn literal(text: &str, case: Case) -> Result<Query, Error> {
        Query::build(text, case, true)
    }

    pub fn regex(pattern: &str, case: Case) -> Result<Query, Error> {
        Query::build(pattern, case, false)
    }

    fn build(pattern: &str, case: Case, fixed: bool) -> Result<Query, Error> {
        RegexMatcherBuilder::new()
            .fixed_strings(fixed)
            .case_insensitive(case == Case::Insensitive)
            .case_smart(case == Case::Smart)
            .multi_line(true)
            .line_terminator(Some(b'\n'))
            .build_many(&[pattern])
            .map(Query)
    }

    #[inline]
    #[must_use]
    pub fn find_at(&self, haystack: &[u8], at: usize) -> Option<Match> {
        (at <= haystack.len())
            .then(|| self.0.find_at(haystack, at).ok().flatten())
            .flatten()
    }
}

fn worker_count() -> usize {
    tree_threads(std::thread::available_parallelism().map_or(1, NonZero::get))
}

fn line_end(haystack: &[u8], at: usize) -> usize {
    if haystack[..at].last() == Some(&b'\n') {
        return at;
    }
    memchr(b'\n', &haystack[at..]).map_or(haystack.len(), |line| at + line + 1)
}

fn find_in(query: &Query, haystack: &[u8], range: Range<usize>, limit: usize) -> Vec<Match> {
    let text = &haystack[..line_end(haystack, range.end)];
    let mut found = Vec::new();
    let mut at = range.start;
    while found.len() < limit
        && let Some(hit) = query.find_at(text, at)
        && hit.start() < range.end
    {
        at = hit.end().max(hit.start() + 1);
        if !hit.is_empty() && !haystack[hit.range()].contains(&b'\n') {
            found.push(hit);
        }
    }
    found
}

fn find_back(query: &Query, haystack: &[u8], range: Range<usize>, limit: usize) -> Vec<Match> {
    let mut found = Vec::new();
    let mut end = range.end;
    let mut size = BLOCK;
    while found.len() < limit && end > range.start {
        let floor = end.saturating_sub(size).max(range.start);
        let start = memrchr(b'\n', &haystack[range.start..floor])
            .map_or(range.start, |line| range.start + line + 1);
        let block = find_in(query, haystack, start..end, usize::MAX);
        size = if block.is_empty() {
            PARALLEL_THRESHOLD.min(size * 2)
        } else {
            BLOCK
        };
        found.extend(block.into_iter().rev().take(limit - found.len()));
        end = start;
    }
    found
}

#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    pub start: usize,
    pub text: &'a [u8],
}

struct Part<'a> {
    piece: Piece<'a>,
    range: Range<usize>,
}

fn shares<'a>(pieces: &[Piece<'a>], range: &Range<usize>) -> Vec<Vec<Part<'a>>> {
    let parts = || {
        pieces.iter().filter_map(|piece| {
            let local = |at: usize| at.saturating_sub(piece.start).min(piece.text.len());
            let range = local(range.start)..local(range.end);
            (!range.is_empty()).then_some((*piece, range))
        })
    };
    let total: usize = parts().map(|(_, range)| range.len()).sum();
    let share = if worker_count() < 2 || total < PARALLEL_THRESHOLD {
        total
    } else {
        total.div_ceil(worker_count())
    };
    let mut shares: Vec<Vec<Part>> = Vec::new();
    let mut room = 0;
    for (piece, range) in parts() {
        for (start, end) in split_chunks(&piece.text[range.clone()], b'\n', share) {
            if room == 0 {
                shares.push(Vec::new());
                room = share;
            }
            room = room.saturating_sub(end - start);
            if let Some(parts) = shares.last_mut() {
                parts.push(Part {
                    piece,
                    range: range.start + start..range.start + end,
                });
            }
        }
    }
    shares
}

fn gather(
    shares: Vec<Vec<Part>>,
    limit: usize,
    find: impl Fn(&[u8], Range<usize>, usize) -> Vec<Match> + Sync,
) -> Vec<Match> {
    let run = |parts: Vec<Part>| {
        let mut found = Vec::new();
        for Part { piece, range } in parts {
            if found.len() == limit {
                break;
            }
            found.extend(
                find(piece.text, range, limit - found.len())
                    .into_iter()
                    .map(|hit| hit.offset(piece.start)),
            );
        }
        found
    };
    if shares.len() < 2 {
        return shares.into_iter().flat_map(run).collect();
    }
    std::thread::scope(|scope| {
        shares
            .into_iter()
            .map(|parts| scope.spawn(|| run(parts)))
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .take(limit)
            .collect()
    })
}

#[must_use]
pub fn find_all(query: &Query, haystack: &[u8], limit: usize) -> Vec<Match> {
    find_from(
        query,
        &[Piece {
            start: 0,
            text: haystack,
        }],
        0,
        limit,
    )
}

#[must_use]
pub fn find_from(query: &Query, pieces: &[Piece], from: usize, limit: usize) -> Vec<Match> {
    gather(
        shares(pieces, &(from..usize::MAX)),
        limit,
        |text, range, limit| find_in(query, text, range, limit),
    )
}

#[must_use]
pub fn find_before(
    query: &Query,
    pieces: &[Piece],
    range: Range<usize>,
    limit: usize,
) -> Vec<Match> {
    let mut shares = shares(pieces, &range);
    shares.reverse();
    for parts in &mut shares {
        parts.reverse();
    }
    let mut found = gather(shares, limit, |text, range, limit| {
        find_back(query, text, range, limit)
    });
    found.reverse();
    found
}
