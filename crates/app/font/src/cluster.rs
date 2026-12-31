use hc_internal::ucd::{self, GeneralCategory, GraphemeBreak};

pub(crate) const MAX_CLUSTER: usize = 32;

#[derive(Clone, Copy, Default)]
pub(crate) struct Char {
    pub(crate) ch: char,
    pub(crate) glyph: u16,
    pub(crate) ignorable: bool,
    contributes: bool,
    control: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Token {
    pub(crate) ch: char,
    pub(crate) offset: u32,
    pub(crate) len: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Pending,
    Valid,
    Invalid,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Original,
    Decomposed,
    Composed,
}

struct Normal {
    chars: [Char; MAX_CLUSTER],
    len: usize,
    map_len: u8,
    state: State,
}

impl Normal {
    fn new() -> Normal {
        Normal {
            chars: [Char::default(); MAX_CLUSTER],
            len: 0,
            map_len: 0,
            state: State::Pending,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
        self.map_len = 0;
        self.state = State::Pending;
    }

    fn setup(&mut self) {
        let counted = self.chars[..self.len].iter().filter(|c| !c.control).count() as u8;
        self.map_len = counted.max(1);
    }
}

pub(crate) struct Cluster {
    chars: [Char; MAX_CLUSTER],
    len: usize,
    map_len: u8,
    pub(crate) start: u32,
    pub(crate) end: u32,
    force: bool,
    decomposed: Normal,
    composed: Normal,
    form: Form,
    best: f32,
}

fn ignorable(c: char) -> bool {
    let code = u32::from(c);
    if code < 0x80 {
        return code < 0x20 || code == 0x7f;
    }
    matches!(
        ucd::general_category(code),
        GeneralCategory::Control | GeneralCategory::Format
    )
}

fn variation(c: char) -> bool {
    matches!(u32::from(c), 0xfe00..=0xfe0f | 0xe0100..=0xe01ef)
}

fn class(c: char) -> (GraphemeBreak, bool) {
    let code = u32::from(c);
    if code < 0x80 {
        let class = match code {
            0x0a => GraphemeBreak::Lf,
            0x0d => GraphemeBreak::Cr,
            0..0x20 | 0x7f => GraphemeBreak::Control,
            _ => GraphemeBreak::Other,
        };
        return (class, false);
    }
    match ucd::grapheme_break(code) {
        GraphemeBreak::ExtendedPictographic => (GraphemeBreak::Other, true),
        class => (class, false),
    }
}

fn assign(chars: &mut [Char], map_len: u8, f: &impl Fn(char) -> u16, best: f32) -> f32 {
    let mut glyphs = [0; MAX_CLUSTER];
    let mut mapped = 0u8;
    for (c, glyph) in chars.iter().zip(&mut glyphs) {
        *glyph = f(c.ch);
        let counted = if c.contributes {
            *glyph != 0
        } else {
            map_len == 1
        };
        mapped += u8::from(counted);
    }
    let ratio = f32::from(mapped) / f32::from(map_len);
    if ratio > best {
        for (c, glyph) in chars.iter_mut().zip(glyphs) {
            c.glyph = glyph;
        }
    }
    ratio
}

impl Cluster {
    pub(crate) fn new() -> Cluster {
        Cluster {
            chars: [Char::default(); MAX_CLUSTER],
            len: 0,
            map_len: 0,
            start: 0,
            end: 0,
            force: false,
            decomposed: Normal::new(),
            composed: Normal::new(),
            form: Form::Original,
            best: 0.0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
        self.map_len = 0;
        self.start = 0;
        self.end = 0;
        self.force = false;
        self.decomposed.clear();
        self.composed.clear();
        self.form = Form::Original;
        self.best = 0.0;
    }

    fn push(&mut self, token: &Token, control: bool) {
        let ignorable = ignorable(token.ch);
        let contributes = !ignorable || matches!(token.ch, '\u{200c}' | '\u{200d}');
        self.chars[self.len] = Char {
            ch: token.ch,
            glyph: 0,
            ignorable,
            contributes,
            control,
        };
        self.note(token);
        self.len += 1;
        self.map_len += u8::from(contributes);
    }

    fn note(&mut self, token: &Token) {
        if self.len == 0 {
            self.start = token.offset;
        }
        self.end = token.offset + token.len;
    }

    fn decompose(&mut self) -> bool {
        match self.decomposed.state {
            State::Invalid => return false,
            State::Valid => return true,
            State::Pending => {}
        }
        self.decomposed.state = State::Invalid;
        let mut end = 0;
        for c in &self.chars[..self.len] {
            let code = u32::from(c.ch);
            let parts = if code < 0x80 {
                None
            } else {
                ucd::decompose(code)
            };
            let single = [code];
            for &part in parts.as_ref().map_or(&single[..], |parts| parts.as_slice()) {
                if end == MAX_CLUSTER {
                    return false;
                }
                self.decomposed.chars[end] = Char {
                    ch: char::from_u32(part).unwrap_or(c.ch),
                    ..*c
                };
                end += 1;
            }
        }
        if end == 0 {
            return false;
        }
        self.decomposed.len = end;
        self.decomposed.state = State::Valid;
        self.decomposed.setup();
        true
    }

    fn compose(&mut self) -> bool {
        match self.composed.state {
            State::Invalid => return false,
            State::Valid => return true,
            State::Pending => {}
        }
        if !self.decompose() {
            self.composed.state = State::Invalid;
            return false;
        }
        let parts = &self.decomposed.chars[..self.decomposed.len];
        let mut last = parts[0];
        let mut count = 0;
        for c in &parts[1..] {
            if let Some(joined) =
                ucd::compose(u32::from(last.ch), u32::from(c.ch)).and_then(char::from_u32)
            {
                last.ch = joined;
            } else {
                self.composed.chars[count] = last;
                count += 1;
                last = *c;
            }
        }
        self.composed.chars[count] = last;
        self.composed.len = count + 1;
        self.composed.state = State::Valid;
        self.composed.setup();
        true
    }

    fn choose(&mut self, ratio: f32, form: Form) -> bool {
        if ratio > self.best {
            self.best = ratio;
            self.form = form;
            return ratio >= 1.0;
        }
        false
    }

    pub(crate) fn map(&mut self, f: impl Fn(char) -> u16) {
        if self.len == 0 {
            return;
        }
        if self.force && self.compose() {
            let composed = &mut self.composed;
            let ratio = assign(
                &mut composed.chars[..composed.len],
                composed.map_len,
                &f,
                self.best,
            );
            if self.choose(ratio, Form::Composed) {
                return;
            }
        }
        let ratio = assign(
            &mut self.chars[..self.len],
            self.map_len.max(1),
            &f,
            self.best,
        );
        if self.choose(ratio, Form::Original) {
            return;
        }
        if self.len > 1 && self.decompose() {
            let decomposed = &mut self.decomposed;
            let ratio = assign(
                &mut decomposed.chars[..decomposed.len],
                decomposed.map_len,
                &f,
                self.best,
            );
            if self.choose(ratio, Form::Decomposed) {
                return;
            }
            if !self.force && self.compose() {
                let composed = &mut self.composed;
                let ratio = assign(
                    &mut composed.chars[..composed.len],
                    composed.map_len,
                    &f,
                    self.best,
                );
                self.choose(ratio, Form::Composed);
            }
        }
    }

    pub(crate) fn mapped(&self) -> &[Char] {
        match self.form {
            Form::Original => &self.chars[..self.len],
            Form::Decomposed => &self.decomposed.chars[..self.decomposed.len],
            Form::Composed => &self.composed.chars[..self.composed.len],
        }
    }
}

pub(crate) struct Parser<I> {
    tokens: I,
    current: Token,
    class: GraphemeBreak,
    emoji: bool,
    done: bool,
}

impl<I: Iterator<Item = Token>> Parser<I> {
    pub(crate) fn new(mut tokens: I) -> Parser<I> {
        match tokens.next() {
            Some(current) => {
                let (class, emoji) = class(current.ch);
                Parser {
                    tokens,
                    current,
                    class,
                    emoji,
                    done: false,
                }
            }
            None => Parser {
                tokens,
                current: Token {
                    ch: '\0',
                    offset: 0,
                    len: 1,
                },
                class: GraphemeBreak::Other,
                emoji: false,
                done: true,
            },
        }
    }

    pub(crate) fn next(&mut self, cluster: &mut Cluster) -> bool {
        cluster.clear();
        if self.done {
            return false;
        }
        self.parse(cluster);
        true
    }

    fn parse(&mut self, cluster: &mut Cluster) -> Option<()> {
        while self.accept(cluster, GraphemeBreak::Prepend)? {}
        if self.emoji {
            while self.emoji {
                self.take(cluster, false)?;
                if !self.emoji_extension(cluster)? {
                    break;
                }
            }
        } else {
            match self.class {
                GraphemeBreak::Control | GraphemeBreak::Lf => self.take(cluster, true)?,
                GraphemeBreak::Cr => {
                    self.take(cluster, true)?;
                    if self.class == GraphemeBreak::Lf {
                        self.take(cluster, true)?;
                    }
                }
                GraphemeBreak::L => {
                    self.take(cluster, false)?;
                    if matches!(
                        self.class,
                        GraphemeBreak::L
                            | GraphemeBreak::V
                            | GraphemeBreak::Lv
                            | GraphemeBreak::Lvt
                    ) {
                        self.take(cluster, false)?;
                    }
                }
                GraphemeBreak::Lv | GraphemeBreak::V => {
                    self.take(cluster, false)?;
                    if matches!(self.class, GraphemeBreak::V | GraphemeBreak::T) {
                        self.take(cluster, false)?;
                    }
                }
                GraphemeBreak::Lvt | GraphemeBreak::T => {
                    self.take(cluster, false)?;
                    self.accept(cluster, GraphemeBreak::T)?;
                }
                GraphemeBreak::RegionalIndicator => {
                    self.accept(cluster, GraphemeBreak::RegionalIndicator)?;
                }
                GraphemeBreak::Extend | GraphemeBreak::SpacingMark | GraphemeBreak::Zwj => {}
                _ => self.take(cluster, false)?,
            }
        }
        while self.extension(cluster)? {}
        Some(())
    }

    fn emoji_extension(&mut self, cluster: &mut Cluster) -> Option<bool> {
        loop {
            match self.class {
                GraphemeBreak::Extend => {
                    if matches!(self.current.ch, '\u{fe0e}' | '\u{fe0f}') {
                        cluster.note(&self.current);
                        self.advance(cluster)?;
                    } else {
                        self.take(cluster, false)?;
                    }
                }
                GraphemeBreak::Zwj => {
                    self.take(cluster, false)?;
                    return Some(true);
                }
                _ => return Some(false),
            }
        }
    }

    fn extension(&mut self, cluster: &mut Cluster) -> Option<bool> {
        match self.class {
            GraphemeBreak::Extend => {
                if self.current.ch != '\u{200c}' && !variation(self.current.ch) {
                    cluster.force = true;
                }
            }
            GraphemeBreak::SpacingMark => cluster.force = true,
            GraphemeBreak::Zwj => {}
            _ => return Some(false),
        }
        self.take(cluster, false)?;
        Some(true)
    }

    fn accept(&mut self, cluster: &mut Cluster, class: GraphemeBreak) -> Option<bool> {
        if self.class != class {
            return Some(false);
        }
        self.take(cluster, false)?;
        Some(true)
    }

    fn take(&mut self, cluster: &mut Cluster, control: bool) -> Option<()> {
        cluster.push(&self.current, control);
        self.advance(cluster)
    }

    fn advance(&mut self, cluster: &Cluster) -> Option<()> {
        if cluster.len == MAX_CLUSTER {
            return None;
        }
        let Some(token) = self.tokens.next() else {
            self.done = true;
            return None;
        };
        (self.class, self.emoji) = class(token.ch);
        self.current = token;
        Some(())
    }
}
