use dartel_image::Image;

fn image(width: u32, height: u32, pixels: &[u8]) -> Image {
    Image {
        width,
        height,
        pixels: pixels.to_vec(),
    }
}

#[test]
fn opaque_pixels_keep_their_color_at_the_same_size() {
    let source = image(2, 1, &[10, 20, 30, 255, 40, 50, 60, 255]);
    assert_eq!(
        source.premultiplied([0, 0, 2, 1], 2, 1),
        [10, 20, 30, 255, 40, 50, 60, 255]
    );
}

#[test]
fn translucent_color_is_multiplied_by_its_alpha() {
    let source = image(1, 1, &[255, 0, 0, 128]);
    assert_eq!(source.premultiplied([0, 0, 1, 1], 1, 1), [128, 0, 0, 128]);
}

#[test]
fn shrinking_averages_the_covered_pixels() {
    let source = image(
        2,
        2,
        &[
            255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ],
    );
    assert_eq!(
        source.premultiplied([0, 0, 2, 2], 1, 1),
        [128, 128, 128, 255]
    );
}

#[test]
fn transparent_pixels_add_no_color_to_an_average() {
    let source = image(2, 1, &[255, 0, 0, 255, 0, 255, 0, 0]);
    assert_eq!(source.premultiplied([0, 0, 2, 1], 1, 1), [128, 0, 0, 128]);
}

#[test]
fn enlarging_repeats_the_nearest_pixel() {
    let source = image(2, 1, &[10, 20, 30, 255, 40, 50, 60, 255]);
    assert_eq!(
        source.premultiplied([0, 0, 2, 1], 4, 2),
        [
            10, 20, 30, 255, 10, 20, 30, 255, 40, 50, 60, 255, 40, 50, 60, 255, 10, 20, 30, 255,
            10, 20, 30, 255, 40, 50, 60, 255, 40, 50, 60, 255,
        ]
    );
}

#[test]
fn source_rectangle_selects_part_of_the_image() {
    let source = image(
        2,
        2,
        &[1, 1, 1, 255, 2, 2, 2, 255, 3, 3, 3, 255, 4, 4, 4, 255],
    );
    assert_eq!(source.premultiplied([1, 1, 1, 1], 1, 1), [4, 4, 4, 255]);
}

#[test]
fn scaled_image_has_the_requested_size() {
    let scaled = image(4, 2, &[9; 32]).scaled(2, 1);
    assert_eq!((scaled.width, scaled.height), (2, 1));
}

#[test]
fn scaling_averages_the_covered_pixels() {
    let source = image(
        2,
        2,
        &[
            255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ],
    );
    assert_eq!(source.scaled(1, 1).pixels, [128, 128, 128, 255]);
}

#[test]
fn scaled_translucent_color_is_not_multiplied_by_its_alpha() {
    let source = image(1, 1, &[255, 0, 0, 128]);
    assert_eq!(source.scaled(1, 1).pixels, [255, 0, 0, 128]);
}

#[test]
fn transparent_pixels_add_no_color_to_a_scaled_average() {
    let source = image(2, 1, &[255, 0, 0, 255, 0, 255, 0, 0]);
    assert_eq!(source.scaled(1, 1).pixels, [255, 0, 0, 128]);
}

#[test]
fn pixels_without_any_alpha_scale_to_transparent_black() {
    let source = image(2, 1, &[9, 9, 9, 0, 5, 5, 5, 0]);
    assert_eq!(source.scaled(1, 1).pixels, [0, 0, 0, 0]);
}

fn numbered(side: u32) -> Image {
    let pixels = (0..side)
        .flat_map(|line| {
            (0..side).flat_map(move |column| {
                let ([low, high, ..], [near, far, ..]) = (line.to_le_bytes(), column.to_le_bytes());
                [low, near, high << 4 | far, 255]
            })
        })
        .collect();
    Image {
        width: side,
        height: side,
        pixels,
    }
}

fn wrong_lines(found: &[u8], expected: &[u8], width: usize) -> Vec<usize> {
    assert_eq!(found.len(), expected.len());
    found
        .chunks_exact(width * 4)
        .zip(expected.chunks_exact(width * 4))
        .enumerate()
        .filter(|(_, (found, expected))| found != expected)
        .map(|(line, _)| line)
        .collect()
}

#[test]
fn every_line_of_a_large_image_keeps_its_place() {
    let source = numbered(512);
    let found = source.premultiplied([0, 0, 512, 512], 512, 512);
    assert_eq!(wrong_lines(&found, &source.pixels, 512), [0; 0]);
}

#[test]
fn a_large_enlarged_image_repeats_each_line_and_column() {
    let source = numbered(256);
    let expected: Vec<u8> = source
        .pixels
        .as_chunks::<{ 256 * 4 }>()
        .0
        .iter()
        .flat_map(|line| [line, line])
        .flat_map(|line| line.as_chunks::<4>().0)
        .flat_map(|&pixel| [pixel, pixel])
        .flatten()
        .collect();
    let found = source.scaled(512, 512).pixels;
    assert_eq!(wrong_lines(&found, &expected, 512), [0; 0]);
}
