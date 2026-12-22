use dartel_font::REGULAR;
use dartel_term::{Palette, Progress, ProgressState, Rgb};

use super::glyphs::{matched, weight};
use super::paint::{blend, centering, solid, textured, tint};
use super::{Glyph, Overlay, Part, Scene, TabState};

const TRACK_ALPHA: u8 = 48;
const INDETERMINATE_ALPHA: u8 = 128;

fn filled(width: i32, value: u8) -> i32 {
    width * i32::from(value) / 100
}

fn edge(index: usize, count: usize, width: u32) -> i32 {
    (index as u64 * u64::from(width)).div_ceil(count.max(1) as u64) as i32
}

fn tab_at(x: f64, count: usize, width: u32) -> Option<usize> {
    Some(x.max(0.0) as usize * count / width.max(1) as usize).filter(|&index| index < count)
}

fn reach(close: u32, span: i32) -> i32 {
    (close as i32).min(span / 2)
}

fn part_at(x: f64, count: usize, width: u32, [button, close]: [u32; 2]) -> Option<Part> {
    let room = width - button;
    let Some(index) = tab_at(x, count, room) else {
        return (x < f64::from(width)).then_some(Part::New);
    };
    let right = edge(index + 1, count, room);
    Some(
        if x >= f64::from(right - reach(close, right - edge(index, count, room))) {
            Part::Close(index)
        } else {
            Part::Tab(index)
        },
    )
}

fn plus(center: [i32; 2], length: i32, stroke: i32) -> [[i32; 4]; 2] {
    let [x, y] = center;
    [
        [x - length / 2, y - stroke / 2, length, stroke],
        [x - stroke / 2, y - length / 2, stroke, length],
    ]
}

impl Scene {
    pub fn show_tabs(&mut self, visible: bool) {
        self.stale |= self.bar != visible;
        self.bar = visible;
    }

    #[must_use]
    pub fn over_tabs(&self, y: f64) -> bool {
        self.bar && (y as i32) < self.header()
    }

    fn controls(&self, width: u32) -> [u32; 2] {
        let side = self.header() as u32;
        [side.min(width / 2), side]
    }

    #[must_use]
    pub fn part_at(&self, x: f64, count: usize, width: u32) -> Option<Part> {
        part_at(x, count, width, self.controls(width))
    }

    fn compose_sign(&mut self, glyph: Option<Glyph>, center: [i32; 2], color: Rgb) {
        if let Some(glyph) = glyph {
            self.quads.push(textured(
                center[0] - i32::from(glyph.size[0]) / 2,
                center[1] - i32::from(glyph.size[1]) / 2,
                glyph,
                color,
            ));
        }
    }

    fn compose_new(&mut self, palette: &Palette, overlay: &Overlay<'_>, button: u32) {
        let metrics = self.fonts.metrics();
        let center = [(overlay.width - button / 2) as i32, self.header() / 2];
        let strip = tint(palette.background, palette.foreground);
        let ink = if overlay.hover == Some(Part::New) {
            let pad = self.pad();
            self.compose_sign(pad, center, tint(strip, palette.foreground));
            palette.foreground
        } else {
            blend(palette.foreground, strip)
        };
        let stroke = weight(metrics);
        let length = matched(metrics.height / 2, stroke) as i32;
        for [left, top, width, height] in plus(center, length, stroke as i32) {
            self.quads
                .push(solid(left, top, width, height, ink, u8::MAX));
        }
    }

    pub(super) fn compose_tabs(&mut self, palette: &Palette, overlay: &Overlay<'_>) {
        let metrics = self.fonts.metrics();
        let (width, stroke) = (metrics.width as i32, metrics.stroke as i32);
        let header = self.header();
        let count = overlay.tabs.len();
        let [button, close] = self.controls(overlay.width);
        let room = overlay.width - button;
        let strip = tint(palette.background, palette.foreground);
        self.quads
            .push(solid(0, 0, overlay.width as i32, header, strip, u8::MAX));
        for (index, title) in overlay.tabs.iter().enumerate() {
            let left = edge(index, count, room);
            let span = edge(index + 1, count, room) - left;
            let (ink, paper) = if index == overlay.active {
                self.quads
                    .push(solid(left, 0, span, header, palette.background, u8::MAX));
                (palette.foreground, palette.background)
            } else {
                (blend(palette.foreground, strip), strip)
            };
            self.quads.push(solid(
                left + span - stroke,
                0,
                stroke,
                header,
                palette.background,
                u8::MAX,
            ));
            if let Some(Some(progress)) = overlay.progress.get(index) {
                self.compose_progress(palette, *progress, left, header - 2 * stroke, span - stroke);
            }
            if overlay.typed.get(index) == Some(&true) {
                self.compose_typed(palette, left, span - stroke);
            }
            let reach = reach(close, span);
            let center = [left + span - reach / 2, header / 2];
            match overlay.hover {
                Some(Part::Close(hovered)) if hovered == index => {
                    let pad = self.pad();
                    self.compose_sign(pad, center, tint(paper, palette.foreground));
                    let cross = self.cross();
                    self.compose_sign(cross, center, palette.foreground);
                }
                Some(Part::Tab(hovered)) if hovered == index => {
                    let cross = self.cross();
                    self.compose_sign(cross, center, ink);
                }
                _ => {
                    let mark = match overlay.states.get(index) {
                        Some(TabState::Running) => Some(palette.indexed(4)),
                        Some(TabState::Attention) => Some(palette.indexed(3)),
                        Some(TabState::Exited) => Some(blend(palette.foreground, strip)),
                        Some(TabState::Failed) => Some(palette.indexed(1)),
                        Some(TabState::Idle) | None => None,
                    };
                    if let Some(color) = mark {
                        let dot = self.dot();
                        self.compose_sign(dot, center, color);
                    }
                }
            }
            let mut pen = left + width;
            for c in title.chars() {
                let advance = dartel_width::width(c).unwrap_or(0) as i32 * width;
                if pen + advance > left + span - reach {
                    break;
                }
                if advance > 0
                    && let Some(glyph) = self.glyph(c, REGULAR)
                    && glyph.size[0] > 0
                {
                    self.quads.push(textured(
                        pen + centering(advance, glyph) + i32::from(glyph.left),
                        (header - metrics.height as i32) / 2 + metrics.ascent
                            - i32::from(glyph.top),
                        glyph,
                        ink,
                    ));
                }
                pen += advance;
            }
        }
        self.compose_new(palette, overlay, button);
    }

    pub(super) fn compose_lone_tab(&mut self, palette: &Palette, overlay: &Overlay<'_>) {
        let width = overlay.width as i32;
        let typed = overlay.typed.get(overlay.active) == Some(&true);
        if typed {
            self.compose_typed(palette, 0, width);
        }
        if let Some(Some(progress)) = overlay.progress.get(overlay.active) {
            let top = i32::from(typed) * 2 * self.fonts.metrics().stroke as i32;
            self.compose_progress(palette, *progress, 0, top, width);
        }
    }

    fn compose_typed(&mut self, palette: &Palette, left: i32, width: i32) {
        self.quads.push(solid(
            left,
            0,
            width,
            2 * self.fonts.metrics().stroke as i32,
            palette.indexed(5),
            u8::MAX,
        ));
    }

    fn compose_progress(
        &mut self,
        palette: &Palette,
        progress: Progress,
        left: i32,
        top: i32,
        width: i32,
    ) {
        let thickness = 2 * self.fonts.metrics().stroke as i32;
        let (color, alpha, length) = match progress.state {
            ProgressState::Normal => (palette.indexed(4), u8::MAX, filled(width, progress.value)),
            ProgressState::Error => (palette.indexed(1), u8::MAX, filled(width, progress.value)),
            ProgressState::Paused => (palette.indexed(3), u8::MAX, filled(width, progress.value)),
            ProgressState::Indeterminate => (palette.indexed(4), INDETERMINATE_ALPHA, width),
        };
        self.quads.push(solid(
            left,
            top,
            width,
            thickness,
            palette.foreground,
            TRACK_ALPHA,
        ));
        if length > 0 {
            self.quads
                .push(solid(left, top, length, thickness, color, alpha));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Part, edge, filled, part_at, plus, tab_at};

    #[test]
    fn filled_length_is_the_share_of_the_width() {
        assert_eq!(filled(200, 50), 100);
    }

    #[test]
    fn filled_length_is_empty_at_0_and_full_at_100() {
        assert_eq!((filled(200, 0), filled(200, 100)), (0, 200));
    }

    #[test]
    fn filled_length_rounds_down() {
        assert_eq!(filled(7, 33), 2);
    }

    #[test]
    fn two_tabs_take_half_of_the_width_each() {
        assert_eq!(
            (edge(0, 2, 200), edge(1, 2, 200), edge(2, 2, 200)),
            (0, 100, 200)
        );
    }

    #[test]
    fn last_tab_ends_at_the_width_when_it_does_not_divide() {
        assert_eq!((edge(1, 3, 10), edge(2, 3, 10), edge(3, 3, 10)), (4, 7, 10));
    }

    #[test]
    fn every_pixel_belongs_to_the_tab_whose_edges_hold_it() {
        for width in 1..64 {
            for count in 1..9 {
                for x in 0..width {
                    let index = tab_at(f64::from(x), count, width).unwrap();
                    let x = x as i32;
                    assert!(edge(index, count, width) <= x && x < edge(index + 1, count, width));
                }
            }
        }
    }

    #[test]
    fn no_tab_lies_past_the_width() {
        assert_eq!(tab_at(10.0, 3, 10), None);
    }

    #[test]
    fn a_pixel_left_of_the_window_belongs_to_the_first_tab() {
        assert_eq!(tab_at(-5.0, 3, 10), Some(0));
    }

    #[test]
    fn new_tab_button_takes_the_right_end_of_the_bar() {
        assert_eq!(
            (
                part_at(176.0, 2, 200, [24, 16]),
                part_at(199.0, 2, 200, [24, 16])
            ),
            (Some(Part::New), Some(Part::New))
        );
    }

    #[test]
    fn nothing_lies_past_the_new_tab_button() {
        assert_eq!(part_at(200.0, 2, 200, [24, 16]), None);
    }

    #[test]
    fn tabs_share_the_width_left_of_the_new_tab_button() {
        assert_eq!(
            (
                part_at(0.0, 2, 200, [24, 16]),
                part_at(88.0, 2, 200, [24, 16])
            ),
            (Some(Part::Tab(0)), Some(Part::Tab(1)))
        );
    }

    #[test]
    fn close_button_takes_the_right_end_of_each_tab() {
        assert_eq!(
            (
                part_at(71.0, 2, 200, [24, 16]),
                part_at(72.0, 2, 200, [24, 16]),
                part_at(87.0, 2, 200, [24, 16]),
                part_at(159.0, 2, 200, [24, 16]),
                part_at(160.0, 2, 200, [24, 16]),
                part_at(175.0, 2, 200, [24, 16]),
            ),
            (
                Some(Part::Tab(0)),
                Some(Part::Close(0)),
                Some(Part::Close(0)),
                Some(Part::Tab(1)),
                Some(Part::Close(1)),
                Some(Part::Close(1)),
            )
        );
    }

    #[test]
    fn close_button_takes_at_most_half_of_a_narrow_tab() {
        assert_eq!(
            (
                part_at(4.0, 8, 104, [24, 16]),
                part_at(5.0, 8, 104, [24, 16])
            ),
            (Some(Part::Tab(0)), Some(Part::Close(0)))
        );
    }

    #[test]
    fn every_pixel_left_of_the_button_belongs_to_the_tab_whose_edges_hold_it() {
        for width in 2..64 {
            for count in 1..9 {
                for x in 0..width - width / 2 {
                    let part = part_at(f64::from(x), count, width, [width / 2, 4]);
                    let room = width - width / 2;
                    let x = x as i32;
                    assert!(matches!(
                        part,
                        Some(Part::Tab(index) | Part::Close(index))
                            if edge(index, count, room) <= x && x < edge(index + 1, count, room)
                    ));
                }
            }
        }
    }

    #[test]
    fn plus_arms_cross_at_their_middles() {
        assert_eq!(plus([12, 12], 9, 1), [[8, 12, 9, 1], [12, 8, 1, 9]]);
    }

    #[test]
    fn plus_arms_of_an_even_stroke_cross_at_their_middles() {
        assert_eq!(plus([24, 24], 16, 2), [[16, 23, 16, 2], [23, 16, 2, 16]]);
    }
}
