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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Pane(u32),
    Split {
        side: Side,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrangement {
    pub panes: Vec<(u32, Rect)>,
    pub borders: Vec<(Side, Rect)>,
}

impl Rect {
    #[must_use]
    pub fn fits(self, side: Side) -> bool {
        match side {
            Side::Right => self.cols >= 5,
            Side::Below => self.lines >= 3,
        }
    }

    fn halves(self, side: Side) -> (Rect, Rect, Rect) {
        match side {
            Side::Right => {
                let cols = self.cols.saturating_sub(1) / 2;
                (
                    Rect { cols, ..self },
                    Rect {
                        x: self.x.saturating_add(cols),
                        cols: self.cols.min(1),
                        ..self
                    },
                    Rect {
                        x: self.x.saturating_add(cols).saturating_add(1),
                        cols: self.cols.saturating_sub(cols).saturating_sub(1),
                        ..self
                    },
                )
            }
            Side::Below => {
                let lines = self.lines.saturating_sub(1) / 2;
                (
                    Rect { lines, ..self },
                    Rect {
                        y: self.y.saturating_add(lines),
                        lines: self.lines.min(1),
                        ..self
                    },
                    Rect {
                        y: self.y.saturating_add(lines).saturating_add(1),
                        lines: self.lines.saturating_sub(lines).saturating_sub(1),
                        ..self
                    },
                )
            }
        }
    }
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

    #[must_use]
    pub fn arrange(&self, area: Rect) -> Arrangement {
        let mut arrangement = Arrangement::default();
        self.place(area, &mut arrangement);
        arrangement
    }

    fn place(&self, area: Rect, arrangement: &mut Arrangement) {
        match self {
            Layout::Pane(pane) => arrangement.panes.push((*pane, area)),
            Layout::Split {
                side,
                first,
                second,
            } => {
                let (one, border, two) = area.halves(*side);
                first.place(one, arrangement);
                arrangement.borders.push((*side, border));
                second.place(two, arrangement);
            }
        }
    }
}

fn overlap(start: u16, length: u16, other: u16, other_length: u16) -> bool {
    u32::from(start) < u32::from(other) + u32::from(other_length)
        && u32::from(other) < u32::from(start) + u32::from(length)
}

fn after(start: u16, length: u16) -> u32 {
    u32::from(start) + u32::from(length) + 1
}

fn beside(from: Rect, to: Rect, direction: Direction) -> bool {
    match direction {
        Direction::Right => {
            u32::from(to.x) == after(from.x, from.cols)
                && overlap(from.y, from.lines, to.y, to.lines)
        }
        Direction::Left => {
            after(to.x, to.cols) == u32::from(from.x)
                && overlap(from.y, from.lines, to.y, to.lines)
        }
        Direction::Down => {
            u32::from(to.y) == after(from.y, from.lines)
                && overlap(from.x, from.cols, to.x, to.cols)
        }
        Direction::Up => {
            after(to.y, to.lines) == u32::from(from.y)
                && overlap(from.x, from.cols, to.x, to.cols)
        }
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
            .filter(|(id, rect)| *id != pane && beside(from, *rect, direction))
            .min_by_key(|(_, rect)| match direction {
                Direction::Left | Direction::Right => rect.y.abs_diff(from.y),
                Direction::Up | Direction::Down => rect.x.abs_diff(from.x),
            })
            .map(|(id, _)| *id)
    }
}
