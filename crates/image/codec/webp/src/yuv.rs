use super::filter::Planes;

fn high(value: u8, factor: u16) -> u16 {
    u16::from(value) * (factor >> 8) + ((u16::from(value) * (factor & 0xFF)) >> 8)
}

fn clip(value: u16, offset: u16) -> u8 {
    (value.saturating_sub(offset) >> 6).min(255) as u8
}

fn upsample(out: &mut [u8], near: &[u8], far: &[u8]) {
    let width = out.len();
    let corner =
        |index: usize| ((3 * u16::from(near[index]) + u16::from(far[index]) + 2) >> 2) as u8;
    out[0] = corner(0);
    for ((pair, near), far) in out[1..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(near.windows(2))
        .zip(far.windows(2))
    {
        let [a, b, c, d] = [near[0], near[1], far[0], far[1]].map(u16::from);
        let sum = a + b + c + d + 8;
        pair[0] = u16::midpoint((sum + 2 * (b + c)) >> 3, a) as u8;
        pair[1] = u16::midpoint((sum + 2 * (a + d)) >> 3, b) as u8;
    }
    if width & 1 == 0 {
        out[width - 1] = corner((width - 1) >> 1);
    }
}

fn pixel(luma: u8, blue: u8, red: u8, alpha: u8) -> [u8; 4] {
    let base = high(luma, 19_077);
    [
        clip(base + high(red, 26_149), 14_234),
        clip(base + 8_708, high(blue, 6_419) + high(red, 13_320)),
        clip(base + high(blue, 33_050), 17_685),
        alpha,
    ]
}

pub(super) struct Output<'a> {
    pub(super) pixels: Vec<u8>,
    alpha: Option<&'a [u8]>,
    width: usize,
    height: usize,
    blue: Vec<u8>,
    red: Vec<u8>,
    done: usize,
}

impl<'a> Output<'a> {
    pub(super) fn new(width: usize, height: usize, alpha: Option<&'a [u8]>) -> Output<'a> {
        Output {
            pixels: vec![0; width * height * 4],
            alpha,
            width,
            height,
            blue: vec![0; width],
            red: vec![0; width],
            done: 0,
        }
    }

    pub(super) fn rows(&mut self, planes: &Planes, ready: usize) {
        let (width, stride) = (self.width, planes.stride);
        let half = stride / 2;
        let last = (self.height - 1) >> 1;
        for row in self.done..ready.min(self.height) {
            let near = (row >> 1) * half;
            let far = if row & 1 == 1 {
                ((row + 1) >> 1).min(last)
            } else {
                (row >> 1).saturating_sub(1)
            } * half;
            upsample(
                &mut self.blue,
                &planes.blue[near..near + half],
                &planes.blue[far..far + half],
            );
            upsample(
                &mut self.red,
                &planes.red[near..near + half],
                &planes.red[far..far + half],
            );
            let luma = &planes.luma[row * stride..row * stride + width];
            let out = self.pixels[row * width * 4..(row + 1) * width * 4]
                .as_chunks_mut::<4>()
                .0;
            if let Some(alpha) = self.alpha {
                for ((((slot, &luma), &blue), &red), &alpha) in out
                    .iter_mut()
                    .zip(luma)
                    .zip(&self.blue)
                    .zip(&self.red)
                    .zip(&alpha[row * width..])
                {
                    *slot = pixel(luma, blue, red, alpha);
                }
            } else {
                for (((slot, &luma), &blue), &red) in
                    out.iter_mut().zip(luma).zip(&self.blue).zip(&self.red)
                {
                    *slot = pixel(luma, blue, red, u8::MAX);
                }
            }
        }
        self.done = self.done.max(ready.min(self.height));
    }
}
