use std::mem;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub lines: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub border: u16,
    pub cols: u16,
    pub lines: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    part: u16,
    whole: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Pane(u32),
    Split {
        side: Side,
        share: Share,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrangement {
    pub panes: Vec<(u32, Rect)>,
    pub borders: Vec<(Side, Rect)>,
    pub gap: u16,
}

impl Side {
    fn across(self) -> Side {
        match self {
            Side::Right => Side::Below,
            Side::Below => Side::Right,
        }
    }
}

impl Direction {
    fn side(self) -> Side {
        match self {
            Direction::Left | Direction::Right => Side::Right,
            Direction::Up | Direction::Down => Side::Below,
        }
    }
}

impl Limits {
    fn least(self, side: Side) -> u16 {
        match side {
            Side::Right => self.cols,
            Side::Below => self.lines,
        }
    }
}

impl Default for Share {
    fn default() -> Share {
        Share { part: 1, whole: 2 }
    }
}

impl Share {
    fn of(self, space: u16) -> u16 {
        (u32::from(space) * u32::from(self.part) / u32::from(self.whole)) as u16
    }
}

impl Rect {
    #[must_use]
    pub fn fits(self, side: Side, limits: Limits) -> bool {
        let least = limits.least(side);
        self.span(side).1 >= least.saturating_add(limits.border).saturating_add(least)
    }

    #[must_use]
    pub fn holds(self, x: u16, y: u16) -> bool {
        x.checked_sub(self.x).is_some_and(|x| x < self.cols)
            && y.checked_sub(self.y).is_some_and(|y| y < self.lines)
    }

    fn span(self, side: Side) -> (u16, u16) {
        match side {
            Side::Right => (self.x, self.cols),
            Side::Below => (self.y, self.lines),
        }
    }

    fn part(self, side: Side, offset: u16, length: u16) -> Rect {
        match side {
            Side::Right => Rect {
                x: self.x.saturating_add(offset),
                cols: length,
                ..self
            },
            Side::Below => Rect {
                y: self.y.saturating_add(offset),
                lines: length,
                ..self
            },
        }
    }
}

fn divide(
    side: Side,
    share: Share,
    first: &Layout,
    second: &Layout,
    area: Rect,
    limits: Limits,
) -> (Rect, Rect, Rect) {
    let length = area.span(side).1;
    let space = length.saturating_sub(limits.border);
    let least = first.need(side, limits);
    let part = space
        .checked_sub(second.need(side, limits))
        .filter(|most| *most >= least)
        .map_or(share.of(space), |most| share.of(space).clamp(least, most));
    (
        area.part(side, 0, part),
        area.part(side, part, length.min(limits.border)),
        area.part(side, part.saturating_add(limits.border), space - part),
    )
}

impl Layout {
    #[must_use]
    pub fn panes(&self) -> Vec<u32> {
        let mut panes = Vec::new();
        self.collect(&mut panes);
        panes
    }

    fn collect(&self, panes: &mut Vec<u32>) {
        match self {
            Layout::Pane(pane) => panes.push(*pane),
            Layout::Split { first, second, .. } => {
                first.collect(panes);
                second.collect(panes);
            }
        }
    }

    #[must_use]
    pub fn contains(&self, pane: u32) -> bool {
        match self {
            Layout::Pane(id) => *id == pane,
            Layout::Split { first, second, .. } => first.contains(pane) || second.contains(pane),
        }
    }

    pub fn split(&mut self, pane: u32, side: Side, new: u32) -> bool {
        match self {
            Layout::Pane(id) if *id == pane => {
                *self = Layout::Split {
                    side,
                    share: Share::default(),
                    first: Box::new(Layout::Pane(pane)),
                    second: Box::new(Layout::Pane(new)),
                };
                true
            }
            Layout::Pane(_) => false,
            Layout::Split { first, second, .. } => {
                first.split(pane, side, new) || second.split(pane, side, new)
            }
        }
    }

    pub fn remove(&mut self, pane: u32) -> bool {
        let Layout::Split { first, second, .. } = self else {
            return false;
        };
        let kept = if **first == Layout::Pane(pane) {
            mem::replace(&mut **second, Layout::Pane(pane))
        } else if **second == Layout::Pane(pane) {
            mem::replace(&mut **first, Layout::Pane(pane))
        } else {
            return first.remove(pane) || second.remove(pane);
        };
        *self = kept;
        true
    }

    pub fn swap(&mut self, one: u32, other: u32) -> bool {
        let held = self.contains(one) && self.contains(other);
        if held {
            self.exchange(one, other);
        }
        held
    }

    fn exchange(&mut self, one: u32, other: u32) {
        match self {
            Layout::Pane(id) if *id == one => *id = other,
            Layout::Pane(id) if *id == other => *id = one,
            Layout::Pane(_) => {}
            Layout::Split { first, second, .. } => {
                first.exchange(one, other);
                second.exchange(one, other);
            }
        }
    }

    pub fn equalize(&mut self, area: Rect, limits: Limits) {
        let Layout::Split {
            side,
            share,
            first,
            second,
        } = self
        else {
            return;
        };
        let (one, two) = (first.row(*side), second.row(*side));
        let even = Share {
            part: one,
            whole: one.saturating_add(two),
        };
        let whole = area.span(*side).1.saturating_sub(limits.border);
        let space = whole.saturating_sub(limits.border.saturating_mul(even.whole - 2));
        let part = even
            .of(space)
            .saturating_add(limits.border.saturating_mul(one - 1))
            .min(whole);
        *share = if whole > 0 {
            Share { part, whole }
        } else {
            even
        };
        let (before, _, after) = divide(*side, *share, first, second, area, limits);
        first.equalize(before, limits);
        second.equalize(after, limits);
    }

    fn row(&self, axis: Side) -> u16 {
        match self {
            Layout::Split {
                side,
                first,
                second,
                ..
            } if *side == axis => first.row(axis).saturating_add(second.row(axis)),
            _ => 1,
        }
    }

    #[must_use]
    pub fn arrange(&self, area: Rect, limits: Limits) -> Arrangement {
        let mut arrangement = Arrangement {
            gap: limits.border,
            ..Arrangement::default()
        };
        self.place(area, limits, &mut arrangement);
        arrangement
    }

    fn place(&self, area: Rect, limits: Limits, arrangement: &mut Arrangement) {
        match self {
            Layout::Pane(pane) => arrangement.panes.push((*pane, area)),
            Layout::Split {
                side,
                share,
                first,
                second,
            } => {
                let (one, border, two) = divide(*side, *share, first, second, area, limits);
                first.place(one, limits, arrangement);
                arrangement.borders.push((*side, border));
                second.place(two, limits, arrangement);
            }
        }
    }

    pub fn shift(&mut self, border: usize, to: u16, area: Rect, limits: Limits) -> bool {
        let Layout::Split {
            side,
            share,
            first,
            second,
        } = self
        else {
            return false;
        };
        let old = divide(*side, *share, first, second, area, limits);
        let before = first.borders();
        if border < before {
            return first.shift(border, to, old.0, limits);
        }
        if border > before {
            return second.shift(border - before - 1, to, old.2, limits);
        }
        let (start, length) = area.span(*side);
        let whole = length.saturating_sub(limits.border);
        let least = first.need(*side, limits);
        let Some(most) = whole
            .checked_sub(second.need(*side, limits))
            .filter(|most| *most >= least && whole > 0)
        else {
            return false;
        };
        let part = to.saturating_sub(start).clamp(least, most);
        if part == old.0.span(*side).1 {
            return false;
        }
        *share = Share { part, whole };
        let new = divide(*side, *share, first, second, area, limits);
        first.hold(*side, old.0, new.0, limits);
        second.hold(*side, old.2, new.2, limits);
        true
    }

    pub fn nudge(
        &mut self,
        pane: u32,
        direction: Direction,
        step: u16,
        area: Rect,
        limits: Limits,
    ) -> bool {
        let side = direction.side();
        let arrangement = self.arrange(area, limits);
        let Some(border) = arrangement.edge(pane, side) else {
            return false;
        };
        let start = arrangement.borders[border].1.span(side).0;
        let to = match direction {
            Direction::Left | Direction::Up => start.saturating_sub(step),
            Direction::Right | Direction::Down => start.saturating_add(step),
        };
        self.shift(border, to, area, limits)
    }

    fn hold(&mut self, axis: Side, old: Rect, new: Rect, limits: Limits) {
        let Layout::Split {
            side,
            share,
            first,
            second,
        } = self
        else {
            return;
        };
        let was = divide(*side, *share, first, second, old, limits);
        let (start, length) = new.span(axis);
        let whole = length.saturating_sub(limits.border);
        if *side == axis && whole > 0 {
            *share = Share {
                part: was.1.span(axis).0.saturating_sub(start).min(whole),
                whole,
            };
        }
        let now = divide(*side, *share, first, second, new, limits);
        first.hold(axis, was.0, now.0, limits);
        second.hold(axis, was.2, now.2, limits);
    }

    fn borders(&self) -> usize {
        match self {
            Layout::Pane(_) => 0,
            Layout::Split { first, second, .. } => first.borders() + 1 + second.borders(),
        }
    }

    fn need(&self, axis: Side, limits: Limits) -> u16 {
        match self {
            Layout::Pane(_) => limits.least(axis),
            Layout::Split {
                side,
                first,
                second,
                ..
            } => {
                let one = first.need(axis, limits);
                let two = second.need(axis, limits);
                if *side == axis {
                    one.saturating_add(limits.border).saturating_add(two)
                } else {
                    one.max(two)
                }
            }
        }
    }
}

fn overlap((start, length): (u16, u16), (other, other_length): (u16, u16)) -> bool {
    u32::from(start) < u32::from(other) + u32::from(other_length)
        && u32::from(other) < u32::from(start) + u32::from(length)
}

fn meets(from: Rect, to: Rect, side: Side, gap: u16) -> bool {
    let (start, length) = from.span(side);
    u32::from(start) + u32::from(length) + u32::from(gap) == u32::from(to.span(side).0)
        && overlap(from.span(side.across()), to.span(side.across()))
}

fn beside(from: Rect, to: Rect, direction: Direction, gap: u16) -> bool {
    match direction {
        Direction::Right => meets(from, to, Side::Right, gap),
        Direction::Left => meets(to, from, Side::Right, gap),
        Direction::Down => meets(from, to, Side::Below, gap),
        Direction::Up => meets(to, from, Side::Below, gap),
    }
}

impl Arrangement {
    #[must_use]
    pub fn rect(&self, pane: u32) -> Option<Rect> {
        self.panes
            .iter()
            .find(|(id, _)| *id == pane)
            .map(|(_, rect)| *rect)
    }

    #[must_use]
    pub fn neighbor(&self, pane: u32, direction: Direction) -> Option<u32> {
        let from = self.rect(pane)?;
        self.panes
            .iter()
            .filter(|(id, rect)| *id != pane && beside(from, *rect, direction, self.gap))
            .min_by_key(|(_, rect)| match direction {
                Direction::Left | Direction::Right => rect.y.abs_diff(from.y),
                Direction::Up | Direction::Down => rect.x.abs_diff(from.x),
            })
            .map(|(id, _)| *id)
    }

    #[must_use]
    pub fn pane_at(&self, x: u16, y: u16) -> Option<u32> {
        self.panes
            .iter()
            .find(|(_, rect)| rect.holds(x, y))
            .map(|(id, _)| *id)
    }

    #[must_use]
    pub fn border_at(&self, x: u16, y: u16) -> Option<usize> {
        self.borders.iter().position(|(_, rect)| rect.holds(x, y))
    }

    #[must_use]
    pub fn edge(&self, pane: u32, side: Side) -> Option<usize> {
        let from = self.rect(pane)?;
        let after = self
            .borders
            .iter()
            .position(|(own, border)| *own == side && meets(from, *border, side, 0));
        after.or_else(|| {
            self.borders
                .iter()
                .position(|(own, border)| *own == side && meets(*border, from, side, 0))
        })
    }
}
