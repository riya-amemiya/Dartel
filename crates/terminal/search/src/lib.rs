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

#[must_use]
pub fn find_all(query: &Query, haystack: &[u8], limit: usize) -> Vec<Match> {
    find_from(query, haystack, 0, limit)
}

#[must_use]
pub fn find_from(query: &Query, haystack: &[u8], from: usize, limit: usize) -> Vec<Match> {
    let from = from.min(haystack.len());
    let rest = haystack.len() - from;
    if worker_count() < 2 || rest < PARALLEL_THRESHOLD {
        return find_in(query, haystack, from..haystack.len(), limit);
    }
    std::thread::scope(|scope| {
        split_chunks(&haystack[from..], b'\n', rest.div_ceil(worker_count()))
            .into_iter()
            .map(|(start, end)| {
                scope.spawn(move || find_in(query, haystack, from + start..from + end, limit))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .take(limit)
            .collect()
    })
}

#[must_use]
pub fn find_before(
    query: &Query,
    haystack: &[u8],
    range: Range<usize>,
    limit: usize,
) -> Vec<Match> {
    let from = range.start;
    let mut found = if worker_count() < 2 || range.len() < PARALLEL_THRESHOLD {
        find_back(query, haystack, range, limit)
    } else {
        std::thread::scope(|scope| {
            split_chunks(
                &haystack[range.clone()],
                b'\n',
                range.len().div_ceil(worker_count()),
            )
            .into_iter()
            .rev()
            .map(|(start, end)| {
                scope.spawn(move || find_back(query, haystack, from + start..from + end, limit))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .take(limit)
            .collect()
        })
    };
    found.reverse();
    found
}
