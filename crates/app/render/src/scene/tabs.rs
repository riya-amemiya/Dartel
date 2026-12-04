use dartel_font::REGULAR;
use dartel_term::{Palette, Progress, ProgressState};
use unicode_width::UnicodeWidthChar;

use super::paint::{blend, centering, solid, textured, tint};
use super::{Overlay, Scene, TabState};

const TRACK_ALPHA: u8 = 48;
const INDETERMINATE_ALPHA: u8 = 128;

fn filled(width: i32, value: u8) -> i32 {
    width * i32::from(value) / 100
}

fn edge(index: usize, count: usize, width: u32) -> i32 {
    (index as u64 * u64::from(width)).div_ceil(count.max(1) as u64) as i32
}

#[must_use]
pub fn tab_at(x: f64, count: usize, width: u32) -> Option<usize> {
    Some(x.max(0.0) as usize * count / width.max(1) as usize).filter(|&index| index < count)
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

    pub(super) fn compose_tabs(&mut self, palette: &Palette, overlay: &Overlay<'_>) {
        let metrics = self.fonts.metrics();
        let (width, stroke) = (metrics.width as i32, metrics.stroke as i32);
        let header = self.header();
        let count = overlay.tabs.len();
        let strip = tint(palette.background, palette.foreground);
        self.quads
            .push(solid(0, 0, overlay.width as i32, header, strip, u8::MAX));
        for (index, title) in overlay.tabs.iter().enumerate() {
            let left = edge(index, count, overlay.width);
            let span = edge(index + 1, count, overlay.width) - left;
            let ink = if index == overlay.active {
                self.quads
                    .push(solid(left, 0, span, header, palette.background, u8::MAX));
                palette.foreground
            } else {
                blend(palette.foreground, strip)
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
            let mark = match overlay.states.get(index) {
                Some(TabState::Running) => Some(palette.indexed(4)),
                Some(TabState::Attention) => Some(palette.indexed(3)),
                Some(TabState::Idle) | None => None,
            };
            if let Some(color) = mark
                && let Some(dot) = self.dot()
            {
                let size = i32::from(dot.size[0]);
                self.quads.push(textured(
                    left + span - width - size / 2,
                    (header - size) / 2,
                    dot,
                    color,
                ));
            }
            let mut pen = left + width;
            for c in title.chars() {
                let advance = c.width().unwrap_or(0) as i32 * width;
                if pen + advance > left + span - 2 * width {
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
    }

    pub(super) fn compose_progress(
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
    use super::{edge, filled, tab_at};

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
}
