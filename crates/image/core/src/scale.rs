use std::ops::Range;
use std::sync::{Mutex, PoisonError};

use hc_internal::par;

use super::Image;

const SHARE: usize = 1 << 16;

fn span(index: u32, from: u32, to: u32) -> Range<usize> {
    let start = (u64::from(index) * u64::from(from) / u64::from(to)) as usize;
    let end = (u64::from(index + 1) * u64::from(from) / u64::from(to)) as usize;
    start..end.max(start + 1)
}

impl Image {
    fn resampled(
        &self,
        [left, top, across, down]: [u32; 4],
        width: u32,
        height: u32,
        finish: impl Fn([u64; 4], u64) -> [u8; 4] + Sync,
    ) -> Vec<u8> {
        let columns: Vec<Range<usize>> =
            (0..width).map(|index| span(index, across, width)).collect();
        let size = width as usize * height as usize;
        let mut pixels = vec![0; size * 4];
        let lines =
            Mutex::new((0..height).zip(pixels.chunks_exact_mut((width as usize * 4).max(1))));
        let next = || lines.lock().unwrap_or_else(PoisonError::into_inner).next();
        par::run((across as usize * down as usize + size) / SHARE, || {
            let (columns, source, wide) = (&columns[..], &self.pixels[..], self.width as usize);
            while let Some((line, cells)) = next() {
                let rows = span(line, down, height);
                for (column, cell) in columns.iter().zip(cells.as_chunks_mut::<4>().0) {
                    let mut sum = [0_u64; 4];
                    for row in rows.clone() {
                        let base = ((top as usize + row) * wide + left as usize) * 4;
                        for pixel in source[base + column.start * 4..base + column.end * 4]
                            .as_chunks::<4>()
                            .0
                        {
                            let alpha = u64::from(pixel[3]);
                            sum[0] += u64::from(pixel[0]) * alpha;
                            sum[1] += u64::from(pixel[1]) * alpha;
                            sum[2] += u64::from(pixel[2]) * alpha;
                            sum[3] += alpha;
                        }
                    }
                    *cell = finish(sum, (rows.len() * column.len()) as u64);
                }
            }
        });
        pixels
    }

    #[must_use]
    pub fn premultiplied(&self, source: [u32; 4], width: u32, height: u32) -> Vec<u8> {
        self.resampled(source, width, height, |sum, count| {
            [
                ((sum[0] + 255 * count / 2) / (255 * count)) as u8,
                ((sum[1] + 255 * count / 2) / (255 * count)) as u8,
                ((sum[2] + 255 * count / 2) / (255 * count)) as u8,
                ((sum[3] + count / 2) / count) as u8,
            ]
        })
    }

    #[must_use]
    pub fn scaled(&self, width: u32, height: u32) -> Image {
        Image {
            width,
            height,
            pixels: self.resampled(
                [0, 0, self.width, self.height],
                width,
                height,
                |sum, count| {
                    let alpha = sum[3].max(1);
                    [
                        ((sum[0] + alpha / 2) / alpha) as u8,
                        ((sum[1] + alpha / 2) / alpha) as u8,
                        ((sum[2] + alpha / 2) / alpha) as u8,
                        ((sum[3] + count / 2) / count) as u8,
                    ]
                },
            ),
        }
    }
}
