#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Verb {
    Move,
    Line,
    Quad,
    Cubic,
    Close,
}

#[derive(Default)]
pub(crate) struct Path {
    pub(crate) verbs: Vec<Verb>,
    pub(crate) points: Vec<[f32; 2]>,
}

impl Path {
    pub(crate) fn clear(&mut self) {
        self.verbs.clear();
        self.points.clear();
    }

    pub(crate) fn move_to(&mut self, point: [f32; 2]) {
        self.end();
        self.points.push(point);
        self.verbs.push(Verb::Move);
    }

    pub(crate) fn line_to(&mut self, point: [f32; 2]) {
        self.points.push(point);
        self.verbs.push(Verb::Line);
    }

    pub(crate) fn quad_to(&mut self, control: [f32; 2], point: [f32; 2]) {
        self.points.extend([control, point]);
        self.verbs.push(Verb::Quad);
    }

    pub(crate) fn curve_to(&mut self, first: [f32; 2], second: [f32; 2], point: [f32; 2]) {
        self.points.extend([first, second, point]);
        self.verbs.push(Verb::Cubic);
    }

    pub(crate) fn close(&mut self) {
        self.verbs.push(Verb::Close);
    }

    pub(crate) fn end(&mut self) {
        if self.verbs.last().is_some_and(|&verb| verb != Verb::Close) {
            self.close();
        }
    }
}
