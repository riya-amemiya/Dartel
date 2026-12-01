use super::filter::Planes;

fn high(value: u8, factor: i32) -> i32 {
    (i32::from(value) * factor) >> 8
}

fn clip(value: i32) -> u8 {
    (value >> 6).clamp(0, 255) as u8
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

pub(super) fn rgba(planes: &Planes, width: usize, height: usize, alpha: Option<&[u8]>) -> Vec<u8> {
    let stride = planes.stride;
    let half = stride / 2;
    let last = (height - 1) >> 1;
    let mut blue = vec![0; width];
    let mut red = vec![0; width];
    let mut pixels = vec![u8::MAX; width * height * 4];
    for (row, out) in pixels.chunks_exact_mut(width * 4).enumerate() {
        let near = (row >> 1) * half;
        let far = if row & 1 == 1 {
            ((row + 1) >> 1).min(last)
        } else {
            (row >> 1).saturating_sub(1)
        } * half;
        upsample(
            &mut blue,
            &planes.blue[near..near + half],
            &planes.blue[far..far + half],
        );
        upsample(
            &mut red,
            &planes.red[near..near + half],
            &planes.red[far..far + half],
        );
        for (((pixel, &luma), &blue), &red) in out
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&planes.luma[row * stride..row * stride + width])
            .zip(&blue)
            .zip(&red)
        {
            let base = high(luma, 19_077);
            pixel[0] = clip(base + high(red, 26_149) - 14_234);
            pixel[1] = clip(base - high(blue, 6_419) - high(red, 13_320) + 8_708);
            pixel[2] = clip(base + high(blue, 33_050) - 17_685);
        }
        if let Some(alpha) = alpha {
            for (pixel, &value) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&alpha[row * width..])
            {
                pixel[3] = value;
            }
        }
    }
    pixels
}
