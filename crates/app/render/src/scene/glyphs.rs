use dartel_font::{Metrics, Raster};
use dartel_term::{Attrs, PLACEHOLDER};

use super::drawn::drawing;
use super::emoji::linking;
use super::{Glyph, JOINER, Patch, Pattern, SELECTOR, Scene, Seen};
use crate::gpu::{ATLAS_SIZE, Gpu};

pub(super) fn pattern_of(attrs: Attrs) -> Option<Pattern> {
    if attrs.contains(Attrs::CURLY_UNDERLINE) {
        Some(Pattern::Curly)
    } else if attrs.contains(Attrs::DOTTED_UNDERLINE) {
        Some(Pattern::Dotted)
    } else if attrs.contains(Attrs::DASHED_UNDERLINE) {
        Some(Pattern::Dashed)
    } else {
        None
    }
}

fn band(pattern: Pattern, metrics: Metrics) -> (i32, u32, u32) {
    let thickness = metrics.stroke.min(metrics.height);
    let size = match pattern {
        Pattern::Curly => (3 * thickness).max(metrics.width / 4).min(metrics.height),
        Pattern::Dotted | Pattern::Dashed => thickness,
    };
    (
        metrics.underline.min((metrics.height - size) as i32).max(0),
        size,
        thickness,
    )
}

fn coverage(pattern: Pattern, x: u32, y: u32, size: [u32; 2], thickness: u32) -> u8 {
    let [width, height] = size;
    match pattern {
        Pattern::Curly => {
            let (span, stroke) = (width as f32, thickness as f32);
            let swing = (height as f32 - stroke).max(0.0) / 2.0;
            let phase = std::f32::consts::TAU * (x as f32 + 0.5) / span;
            let center = stroke / 2.0 + swing * (1.0 - phase.cos());
            let slope = swing * phase.sin() * std::f32::consts::TAU / span;
            let distance = (y as f32 + 0.5 - center).abs() / slope.hypot(1.0);
            ((stroke / 2.0 + 0.5 - distance).clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8
        }
        Pattern::Dotted => {
            let segments = 2 * (width / (2 * thickness)).max(1);
            if (x * segments / width).is_multiple_of(2) {
                u8::MAX
            } else {
                0
            }
        }
        Pattern::Dashed => {
            let gap = width / 3;
            if (gap / 2..width - (gap - gap / 2)).contains(&x) {
                u8::MAX
            } else {
                0
            }
        }
    }
}

fn disc(diameter: u32) -> Vec<u8> {
    let radius = diameter as f32 / 2.0;
    (0..diameter)
        .flat_map(|y| {
            (0..diameter).map(move |x| {
                let distance = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
                ((radius + 0.5 - distance).clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8
            })
        })
        .collect()
}

fn rounded(side: u32, radius: f32) -> Vec<u8> {
    let inner = side as f32 / 2.0 - radius;
    (0..side)
        .flat_map(|y| {
            (0..side).map(move |x| {
                let reach = |at: u32| (at as f32 + 0.5 - side as f32 / 2.0).abs() - inner;
                let (u, v) = (reach(x), reach(y));
                let distance = u.max(0.0).hypot(v.max(0.0)) + u.max(v).min(0.0) - radius;
                ((0.5 - distance).clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8
            })
        })
        .collect()
}

pub(super) fn matched(size: u32, stroke: u32) -> u32 {
    size.saturating_sub((size ^ stroke) & 1)
}

pub(super) fn weight(metrics: Metrics) -> u32 {
    ((metrics.height + 8) / 16).max(metrics.stroke).max(1)
}

fn cross(side: u32, thickness: f32) -> Vec<u8> {
    let (length, half) = (side as f32, thickness / 2.0);
    let reach = (length - 2.0 * half).max(0.0);
    (0..side)
        .flat_map(|y| {
            (0..side).map(move |x| {
                let (u, v) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
                let distance = [(u, v), (u, reach - v)]
                    .map(|(u, v)| {
                        let along = f32::midpoint(u, v).clamp(0.0, reach);
                        (u - along).hypot(v - along)
                    })
                    .into_iter()
                    .fold(f32::INFINITY, f32::min);
                ((half + 0.5 - distance).clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8
            })
        })
        .collect()
}

fn mask(pattern: Pattern, size: [u32; 2], thickness: u32) -> Vec<u8> {
    (0..size[1])
        .flat_map(|y| (0..size[0]).map(move |x| coverage(pattern, x, y, size, thickness)))
        .collect()
}

fn rgba(alpha: Vec<u8>) -> Vec<u8> {
    alpha.into_iter().flat_map(|alpha| [alpha; 4]).collect()
}

impl Scene {
    pub(super) fn forget_glyphs(&mut self) {
        self.ascii = [[None; 128]; 4];
        self.glyphs.clear();
        self.shaped.clear();
        self.seen = Seen::default();
        self.patterns = [None; 3];
        self.dot = None;
        self.cross = None;
        self.pad = None;
        self.pen = [0; 2];
        self.shelf = 0;
        self.patches.clear();
        self.colored.clear();
        self.rows.clear();
        self.stale = true;
    }

    pub fn flush(&mut self, gpu: &Gpu) {
        for patch in self.patches.drain(..) {
            gpu.upload(patch.origin, patch.size, &patch.pixels);
        }
    }

    pub(super) fn glyph(&mut self, c: char, face: usize) -> Option<Glyph> {
        if let Some(cached) = self.ascii[face]
            .get(c as usize)
            .map_or_else(|| self.glyphs.get(&(c, face)).copied(), |slot| *slot)
        {
            return Some(cached);
        }
        let glyph = self.rasterize(c, face)?;
        match self.ascii[face].get_mut(c as usize) {
            Some(slot) => *slot = Some(glyph),
            None => {
                self.glyphs.insert((c, face), glyph);
            }
        }
        Some(glyph)
    }

    pub(super) fn cached(&self, c: char, face: usize) -> Option<Glyph> {
        self.ascii[face]
            .get(c as usize)
            .map_or_else(|| self.glyphs.get(&(c, face)).copied(), |slot| *slot)
    }

    pub(super) fn shaped_glyph(&mut self, id: u16, face: usize) -> Option<Glyph> {
        if let Some(cached) = self.shaped.get(&(id, face)) {
            return Some(*cached);
        }
        let raster = self.fonts.rasterize_glyph(id, face);
        let glyph = self.store(raster)?;
        self.shaped.insert((id, face), glyph);
        Some(glyph)
    }

    #[cold]
    fn rasterize(&mut self, c: char, face: usize) -> Option<Glyph> {
        self.seen.joiner |= c == JOINER || c == SELECTOR;
        self.seen.linker |= linking(c);
        let metrics = self.fonts.metrics();
        let size = [metrics.width, metrics.height];
        if let Some(alpha) = drawing(c, size, metrics.stroke) {
            if !size.iter().all(|side| (1..=ATLAS_SIZE).contains(side)) {
                return Some(Glyph::default());
            }
            return Some(Glyph {
                origin: self.place(size, rgba(alpha))?,
                size: [size[0] as u16, size[1] as u16],
                top: metrics.ascent as i16,
                advance: size[0] as i16,
                ..Glyph::default()
            });
        }
        let raster = (c != PLACEHOLDER)
            .then(|| self.fonts.rasterize(c, face))
            .flatten();
        self.store(raster)
    }

    fn store(&mut self, raster: Option<Raster>) -> Option<Glyph> {
        let Some(raster) = raster.filter(|raster| {
            (1..=ATLAS_SIZE).contains(&raster.width) && (1..=ATLAS_SIZE).contains(&raster.height)
        }) else {
            return Some(Glyph::default());
        };
        let origin = self.place([raster.width, raster.height], raster.pixels)?;
        if raster.colored {
            self.colored.insert(origin);
        }
        Some(Glyph {
            origin,
            size: [raster.width as u16, raster.height as u16],
            left: raster.left as i16,
            top: raster.top as i16,
            advance: raster.advance.round() as i16,
            colored: raster.colored,
        })
    }

    fn place(&mut self, size: [u32; 2], pixels: Vec<u8>) -> Option<[u16; 2]> {
        if self.pen[0] + size[0] > ATLAS_SIZE {
            self.pen = [0, self.pen[1] + self.shelf];
            self.shelf = 0;
        }
        if self.pen[1] + size[1] > ATLAS_SIZE {
            return None;
        }
        self.patches.push(Patch {
            origin: self.pen,
            size,
            pixels,
        });
        let origin = [self.pen[0] as u16, self.pen[1] as u16];
        self.pen[0] += size[0];
        self.shelf = self.shelf.max(size[1]);
        Some(origin)
    }

    pub(super) fn pattern(&mut self, pattern: Pattern) -> Option<Glyph> {
        if let Some(cached) = self.patterns[pattern as usize] {
            return Some(cached);
        }
        let metrics = self.fonts.metrics();
        let (top, height, thickness) = band(pattern, metrics);
        let size = [metrics.width, height];
        let glyph = if size.iter().all(|side| (1..=ATLAS_SIZE).contains(side)) {
            Glyph {
                origin: self.place(size, rgba(mask(pattern, size, thickness)))?,
                size: [size[0] as u16, size[1] as u16],
                top: top as i16,
                ..Glyph::default()
            }
        } else {
            Glyph::default()
        };
        self.patterns[pattern as usize] = Some(glyph);
        Some(glyph)
    }

    pub(super) fn dot(&mut self) -> Option<Glyph> {
        if let Some(cached) = self.dot {
            return Some(cached);
        }
        let diameter = (self.fonts.metrics().height * 3 / 8).clamp(3, ATLAS_SIZE);
        let glyph = Glyph {
            origin: self.place([diameter; 2], rgba(disc(diameter)))?,
            size: [diameter as u16; 2],
            ..Glyph::default()
        };
        self.dot = Some(glyph);
        Some(glyph)
    }

    pub(super) fn cross(&mut self) -> Option<Glyph> {
        if let Some(cached) = self.cross {
            return Some(cached);
        }
        let metrics = self.fonts.metrics();
        let stroke = weight(metrics);
        let side = matched(metrics.height / 2, stroke).clamp(3, ATLAS_SIZE);
        let glyph = Glyph {
            origin: self.place([side; 2], rgba(cross(side, (stroke as f32).max(1.5))))?,
            size: [side as u16; 2],
            ..Glyph::default()
        };
        self.cross = Some(glyph);
        Some(glyph)
    }

    pub(super) fn pad(&mut self) -> Option<Glyph> {
        if let Some(cached) = self.pad {
            return Some(cached);
        }
        let metrics = self.fonts.metrics();
        let side = matched(metrics.height * 15 / 16, weight(metrics)).clamp(3, ATLAS_SIZE);
        let glyph = Glyph {
            origin: self.place([side; 2], rgba(rounded(side, side as f32 / 4.0)))?,
            size: [side as u16; 2],
            ..Glyph::default()
        };
        self.pad = Some(glyph);
        Some(glyph)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::column;
    use super::{Metrics, Pattern, band, cross, disc, mask, matched, rounded, weight};

    fn metrics(width: u32, height: u32, underline: i32, stroke: u32) -> Metrics {
        Metrics {
            width,
            height,
            ascent: underline - 2,
            underline,
            strikeout: underline / 2,
            stroke,
        }
    }

    #[test]
    fn curly_band_stays_inside_a_short_cell() {
        let (top, size, _) = band(Pattern::Curly, metrics(6, 7, 7, 1));
        assert!(top >= 0 && top as u32 + size <= 7);
    }

    #[test]
    fn curly_band_starts_at_the_underline_when_it_fits() {
        assert_eq!(band(Pattern::Curly, metrics(10, 20, 15, 1)), (15, 3, 1));
    }

    #[test]
    fn dotted_band_is_one_stroke_tall() {
        assert_eq!(band(Pattern::Dotted, metrics(10, 20, 15, 2)), (15, 2, 2));
    }

    #[test]
    fn curly_mask_matches_at_both_cell_edges() {
        let pixels = mask(Pattern::Curly, [10, 4], 1);
        assert_eq!(column(&pixels, 10, 0), column(&pixels, 10, 9));
    }

    #[test]
    fn curly_mask_reaches_the_bottom_in_the_middle_of_the_cell() {
        let pixels = mask(Pattern::Curly, [10, 4], 1);
        assert!(pixels[3 * 10 + 4] > 0 && pixels[4] == 0);
    }

    #[test]
    fn dotted_mask_alternates_across_the_cell_boundary() {
        let pixels = mask(Pattern::Dotted, [10, 1], 1);
        assert_eq!(pixels, [255, 0, 255, 0, 255, 0, 255, 0, 255, 0]);
    }

    #[test]
    fn dashed_mask_leaves_a_gap_on_both_edges() {
        let pixels = mask(Pattern::Dashed, [9, 1], 1);
        assert_eq!(pixels, [0, 255, 255, 255, 255, 255, 255, 0, 0]);
    }

    #[test]
    fn disc_is_opaque_at_the_center() {
        let pixels = disc(9);
        assert_eq!(pixels[4 * 9 + 4], 255);
    }

    #[test]
    fn disc_is_empty_at_the_corners() {
        let pixels = disc(9);
        assert_eq!(
            [pixels[0], pixels[8], pixels[8 * 9], pixels[8 * 9 + 8]],
            [0, 0, 0, 0]
        );
    }

    #[test]
    fn disc_is_symmetric_across_both_axes() {
        let pixels = disc(8);
        let at = |x: usize, y: usize| pixels[y * 8 + x];
        assert!(
            (0..8).all(|y| (0..8).all(|x| at(x, y) == at(7 - x, y) && at(x, y) == at(x, 7 - y)))
        );
    }

    #[test]
    fn disc_fades_at_its_edge() {
        let pixels = disc(9);
        assert!(pixels[2 * 9] > 0 && pixels[2 * 9] < 255);
    }

    #[test]
    fn cross_is_opaque_on_both_diagonals() {
        let pixels = cross(9, 1.0);
        assert!((0..9).all(|i| pixels[i * 9 + i] == 255 && pixels[i * 9 + 8 - i] == 255));
    }

    #[test]
    fn cross_is_empty_at_the_middle_of_each_edge() {
        let pixels = cross(9, 1.0);
        assert_eq!(
            [
                pixels[4],
                pixels[4 * 9],
                pixels[4 * 9 + 8],
                pixels[8 * 9 + 4]
            ],
            [0, 0, 0, 0]
        );
    }

    #[test]
    fn cross_is_symmetric_across_both_axes() {
        let pixels = cross(10, 3.0);
        let at = |x: usize, y: usize| pixels[y * 10 + x];
        assert!(
            (0..10).all(|y| (0..10).all(|x| at(x, y) == at(9 - x, y) && at(x, y) == at(x, 9 - y)))
        );
    }

    #[test]
    fn cross_of_a_thicker_stroke_covers_more() {
        let coverage = |pixels: Vec<u8>| pixels.iter().map(|&alpha| u32::from(alpha)).sum::<u32>();
        assert!(coverage(cross(16, 1.5)) > coverage(cross(16, 1.0)));
    }

    #[test]
    fn rounded_square_is_opaque_along_the_middle_of_each_edge() {
        let pixels = rounded(15, 4.0);
        assert_eq!(
            [
                pixels[7],
                pixels[7 * 15],
                pixels[7 * 15 + 14],
                pixels[14 * 15 + 7]
            ],
            [255, 255, 255, 255]
        );
    }

    #[test]
    fn rounded_square_is_empty_at_the_corners() {
        let pixels = rounded(15, 4.0);
        assert_eq!(
            [pixels[0], pixels[14], pixels[14 * 15], pixels[14 * 15 + 14]],
            [0, 0, 0, 0]
        );
    }

    #[test]
    fn rounded_square_is_symmetric_across_both_axes() {
        let pixels = rounded(16, 4.0);
        let at = |x: usize, y: usize| pixels[y * 16 + x];
        assert!(
            (0..16)
                .all(|y| (0..16).all(|x| at(x, y) == at(15 - x, y) && at(x, y) == at(x, 15 - y)))
        );
    }

    #[test]
    fn rounded_square_fades_on_its_corner_curve() {
        let pixels = rounded(15, 4.0);
        assert!(pixels[15 + 1] > 0 && pixels[15 + 1] < 255);
    }

    #[test]
    fn control_weight_grows_with_the_cell_height() {
        assert_eq!(
            (
                weight(metrics(8, 16, 13, 1)),
                weight(metrics(15, 30, 24, 1))
            ),
            (1, 2)
        );
    }

    #[test]
    fn control_weight_is_at_least_the_stroke_of_the_font() {
        assert_eq!(weight(metrics(8, 16, 13, 3)), 3);
    }

    #[test]
    fn size_takes_the_parity_of_the_stroke() {
        assert_eq!(
            (matched(8, 1), matched(9, 1), matched(8, 2), matched(9, 2)),
            (7, 9, 8, 8)
        );
    }
}
