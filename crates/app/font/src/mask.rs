use super::outline::Verb;

const BITS: i32 = 8;
const ONE: i32 = 1 << BITS;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Clone, Copy, Default)]
struct Fixed {
    x: i32,
    y: i32,
}

fn trunc(value: i32) -> i32 {
    value >> BITS
}

fn fract(value: i32) -> i32 {
    value & (ONE - 1)
}

fn udiv(a: i32, b: i32) -> i32 {
    (i64::from(a)
        .cast_unsigned()
        .wrapping_mul(i64::from(b).cast_unsigned())
        >> (32 - BITS)) as i32
}

fn coverage(value: i32) -> u8 {
    let value = value >> (BITS * 2 + 1 - 8);
    let value = if value < 0 { !value } else { value };
    value.min(255) as u8
}

pub(crate) fn bounds(points: &[[f32; 2]]) -> [[f32; 2]; 2] {
    if points.is_empty() {
        return [[0.0; 2]; 2];
    }
    let mut low = [f32::MAX; 2];
    let mut high = [f32::MIN; 2];
    for point in points {
        for axis in 0..2 {
            if point[axis] < low[axis] {
                low[axis] = point[axis];
            }
            if point[axis] > high[axis] {
                high[axis] = point[axis];
            }
        }
    }
    [low, high]
}

fn split_quad(arc: &mut [Fixed]) {
    arc[4].x = arc[2].x;
    let a = arc[0].x + arc[1].x;
    let b = arc[1].x + arc[2].x;
    arc[3].x = b >> 1;
    arc[2].x = (a + b) >> 2;
    arc[1].x = a >> 1;
    arc[4].y = arc[2].y;
    let a = arc[0].y + arc[1].y;
    let b = arc[1].y + arc[2].y;
    arc[3].y = b >> 1;
    arc[2].y = (a + b) >> 2;
    arc[1].y = a >> 1;
}

fn split_cubic(arc: &mut [Fixed]) {
    arc[6].x = arc[3].x;
    let a = arc[0].x + arc[1].x;
    let b = arc[1].x + arc[2].x;
    let c = arc[2].x + arc[3].x;
    arc[5].x = c >> 1;
    let c = c + b;
    arc[4].x = c >> 2;
    arc[1].x = a >> 1;
    let a = a + b;
    arc[2].x = a >> 2;
    arc[3].x = (a + c) >> 3;
    arc[6].y = arc[3].y;
    let a = arc[0].y + arc[1].y;
    let b = arc[1].y + arc[2].y;
    let c = arc[2].y + arc[3].y;
    arc[5].y = c >> 1;
    let c = c + b;
    arc[4].y = c >> 2;
    arc[1].y = a >> 1;
    let a = a + b;
    arc[2].y = a >> 2;
    arc[3].y = (a + c) >> 3;
}

fn flat(arc: &[Fixed]) -> bool {
    let limit = ONE / 2;
    (2 * arc[0].x - 3 * arc[1].x + arc[3].x).abs() <= limit
        && (2 * arc[0].y - 3 * arc[1].y + arc[3].y).abs() <= limit
        && (arc[0].x - 3 * arc[2].x + 2 * arc[3].x).abs() <= limit
        && (arc[0].y - 3 * arc[2].y + 2 * arc[3].y).abs() <= limit
}

#[derive(Default)]
pub(crate) struct Mask {
    cells: Vec<[i32; 2]>,
    pitch: usize,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    px: i32,
    py: i32,
    area: i32,
    cover: i32,
    invalid: bool,
}

impl Mask {
    pub(crate) fn render(
        &mut self,
        verbs: &[Verb],
        points: &[[f32; 2]],
        out: &mut Vec<u8>,
    ) -> Placement {
        let [low, high] = bounds(points);
        let low = low.map(f32::floor);
        let high = high.map(f32::ceil);
        let width = (high[0] - low[0]) as u32;
        let height = (high[1] - low[1]) as u32;
        let shift = low.map(|value| -value);
        self.fill(verbs, points, shift, [width, height], out);
        Placement {
            left: low[0] as i32,
            top: (low[1] + height as f32) as i32,
            width,
            height,
        }
    }

    fn fill(
        &mut self,
        verbs: &[Verb],
        points: &[[f32; 2]],
        shift: [f32; 2],
        [width, height]: [u32; 2],
        out: &mut Vec<u8>,
    ) {
        self.width = width as i32;
        self.height = height as i32;
        self.pitch = width as usize + 1;
        self.cells.clear();
        self.cells.resize(self.pitch * height as usize, [0; 2]);
        self.x = 0;
        self.y = 0;
        self.px = 0;
        self.py = 0;
        self.area = 0;
        self.cover = 0;
        self.invalid = true;
        let mut points = points.iter().map(|point| Fixed {
            x: ((point[0] + shift[0]) * 256.0) as i32,
            y: ((point[1] + shift[1]) * 256.0) as i32,
        });
        let mut start = Fixed::default();
        let mut closed = true;
        for verb in verbs {
            match verb {
                Verb::Move => {
                    let Some(to) = points.next() else { break };
                    if !closed {
                        self.line(start);
                    }
                    self.cell(trunc(to.x), trunc(to.y));
                    self.px = to.x;
                    self.py = to.y;
                    start = to;
                    closed = false;
                }
                Verb::Line => {
                    let Some(to) = points.next() else { break };
                    closed = false;
                    self.line(to);
                }
                Verb::Quad => {
                    let (Some(control), Some(to)) = (points.next(), points.next()) else {
                        break;
                    };
                    closed = false;
                    self.quad(control, to);
                }
                Verb::Cubic => {
                    let (Some(first), Some(second), Some(to)) =
                        (points.next(), points.next(), points.next())
                    else {
                        break;
                    };
                    closed = false;
                    self.cubic(first, second, to);
                }
                Verb::Close => {
                    self.line(start);
                    closed = true;
                }
            }
        }
        if !closed {
            self.line(start);
        }
        if !self.invalid {
            self.store();
        }
        self.sweep(width as usize, height as usize, out);
    }

    fn sweep(&self, width: usize, height: usize, out: &mut Vec<u8>) {
        out.clear();
        out.resize(width * height, 0);
        if width == 0 {
            return;
        }
        for (y, row) in self.cells.chunks_exact(self.pitch).enumerate() {
            let target = &mut out[(height - 1 - y) * width..][..width];
            let mut cover = row[0][1].wrapping_mul(ONE * 2);
            for (pixel, cell) in target.iter_mut().zip(&row[1..]) {
                cover = cover.wrapping_add(cell[1].wrapping_mul(ONE * 2));
                *pixel = coverage(cover.wrapping_sub(cell[0]));
            }
        }
    }

    fn store(&mut self) {
        let index = self.y as usize * self.pitch + (self.x + 1) as usize;
        let cell = &mut self.cells[index];
        cell[0] = cell[0].wrapping_add(self.area);
        cell[1] = cell[1].wrapping_add(self.cover);
    }

    fn cell(&mut self, x: i32, y: i32) {
        if !self.invalid && (self.area != 0 || self.cover != 0) {
            self.store();
        }
        self.area = 0;
        self.cover = 0;
        self.x = x.max(-1);
        self.y = y;
        self.invalid = y >= self.height || y < 0 || x >= self.width;
    }

    fn line(&mut self, to: Fixed) {
        let mut ey1 = trunc(self.py);
        let ey2 = trunc(to.y);
        if (ey1 >= self.height && ey2 >= self.height) || (ey1 < 0 && ey2 < 0) {
            self.px = to.x;
            self.py = to.y;
            return;
        }
        let mut ex1 = trunc(self.px);
        let ex2 = trunc(to.x);
        let mut fx1 = fract(self.px);
        let mut fy1 = fract(self.py);
        let dx = to.x - self.px;
        let dy = to.y - self.py;
        if dy == 0 && (ex1 != ex2 || ey1 != ey2) {
            self.cell(ex2, ey2);
            self.px = to.x;
            self.py = to.y;
            return;
        }
        if dx == 0 && ey1 != ey2 {
            let (fy2, next, step) = if dy > 0 { (ONE, 0, 1) } else { (0, ONE, -1) };
            loop {
                self.cover += fy2 - fy1;
                self.area += (fy2 - fy1) * fx1 * 2;
                fy1 = next;
                ey1 += step;
                self.cell(ex1, ey1);
                if ey1 == ey2 {
                    break;
                }
            }
        } else if ex1 != ex2 || ey1 != ey2 {
            let mut prod = dx * fy1 - dy * fx1;
            let across = if ex1 == ex2 { 0 } else { 0x00FF_FFFF / dx };
            let down = if ey1 == ey2 { 0 } else { 0x00FF_FFFF / dy };
            loop {
                let (fx2, fy2, next, step) = if prod <= 0 && prod - dx * ONE > 0 {
                    let fy2 = udiv(-prod, -across);
                    prod -= dy * ONE;
                    (0, fy2, [ONE, fy2], [-1, 0])
                } else if prod - dx * ONE <= 0 && prod - dx * ONE + dy * ONE > 0 {
                    prod -= dx * ONE;
                    let fx2 = udiv(-prod, down);
                    (fx2, ONE, [fx2, 0], [0, 1])
                } else if prod - dx * ONE + dy * ONE <= 0 && prod + dy * ONE >= 0 {
                    prod += dy * ONE;
                    let fy2 = udiv(prod, across);
                    (ONE, fy2, [0, fy2], [1, 0])
                } else {
                    let fx2 = udiv(prod, -down);
                    prod += dx * ONE;
                    (fx2, 0, [fx2, ONE], [0, -1])
                };
                self.cover += fy2 - fy1;
                self.area += (fy2 - fy1) * (fx1 + fx2);
                [fx1, fy1] = next;
                ex1 += step[0];
                ey1 += step[1];
                self.cell(ex1, ey1);
                if ex1 == ex2 && ey1 == ey2 {
                    break;
                }
            }
        }
        let fx2 = fract(to.x);
        let fy2 = fract(to.y);
        self.cover += fy2 - fy1;
        self.area += (fy2 - fy1) * (fx1 + fx2);
        self.px = to.x;
        self.py = to.y;
    }

    fn outside(&self, ys: impl Iterator<Item = i32> + Clone) -> bool {
        ys.clone().all(|y| trunc(y) >= self.height) || ys.into_iter().all(|y| trunc(y) < 0)
    }

    fn quad(&mut self, control: Fixed, to: Fixed) {
        let mut arc = [Fixed::default(); 16 * 2 + 1];
        arc[0] = to;
        arc[1] = control;
        arc[2] = Fixed {
            x: self.px,
            y: self.py,
        };
        if self.outside(arc[..3].iter().map(|point| point.y)) {
            self.px = to.x;
            self.py = to.y;
            return;
        }
        let dx = (arc[2].x + arc[0].x - 2 * arc[1].x).abs();
        let dy = (arc[2].y + arc[0].y - 2 * arc[1].y).abs();
        let mut deviation = dx.max(dy);
        let mut draw: i32 = 1;
        while deviation > ONE / 4 {
            deviation >>= 2;
            draw <<= 1;
        }
        let mut at = 0;
        loop {
            let mut split = draw & -draw;
            loop {
                split >>= 1;
                if split == 0 {
                    break;
                }
                split_quad(&mut arc[at..]);
                at += 2;
            }
            self.line(arc[at]);
            draw -= 1;
            if draw == 0 {
                break;
            }
            at -= 2;
        }
    }

    fn cubic(&mut self, first: Fixed, second: Fixed, to: Fixed) {
        let mut arc = [Fixed::default(); 16 * 8 + 1];
        arc[0] = to;
        arc[1] = second;
        arc[2] = first;
        arc[3] = Fixed {
            x: self.px,
            y: self.py,
        };
        if self.outside(arc[..4].iter().map(|point| point.y)) {
            self.px = to.x;
            self.py = to.y;
            return;
        }
        let mut at = 0;
        loop {
            if !flat(&arc[at..]) {
                if arc.len() - at >= 7 {
                    split_cubic(&mut arc[at..]);
                    at += 3;
                    continue;
                }
                self.line(to);
                return;
            }
            self.line(arc[at]);
            if at == 0 {
                return;
            }
            at -= 3;
        }
    }
}
