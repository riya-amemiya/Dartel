use dartel_gif as gif;
use dartel_image::{Image, MAX_SIDE};
use dartel_jpeg as jpeg;
use dartel_png as png;
use dartel_vt::MAX_OSC_BYTES;
use dartel_webp as webp;
use hc_internal::base64;

use super::decode::Job;
use super::{Arguments, Gather, Length, Spot};
use crate::Term;

impl Default for Arguments {
    fn default() -> Arguments {
        Arguments {
            inline: false,
            width: Length::Auto,
            height: Length::Auto,
            keep_ratio: true,
        }
    }
}

impl Length {
    fn parse(value: &[u8]) -> Length {
        let (digits, unit): (&[u8], fn(u32) -> Length) =
            if let Some(digits) = value.strip_suffix(b"px") {
                (digits, Length::Pixels)
            } else if let Some(digits) = value.strip_suffix(b"%") {
                (digits, Length::Percent)
            } else {
                (value, Length::Cells)
            };
        std::str::from_utf8(digits)
            .ok()
            .and_then(|digits| digits.parse::<u32>().ok())
            .filter(|&count| count > 0)
            .map_or(Length::Auto, unit)
    }

    fn pixels(self, cell: u32, window: u32) -> Option<u32> {
        match self {
            Length::Auto => None,
            Length::Cells(count) => Some(count.saturating_mul(cell)),
            Length::Pixels(count) => Some(count),
            Length::Percent(count) => Some(scale(window, count, 100)),
        }
    }
}

impl Arguments {
    fn read(&mut self, text: &[u8]) {
        for pair in text.split(|&byte| byte == b';') {
            let Some(split) = pair.iter().position(|&byte| byte == b'=') else {
                continue;
            };
            let (key, value) = (&pair[..split], &pair[split + 1..]);
            match key {
                b"inline" => self.inline = value == b"1",
                b"width" => self.width = Length::parse(value),
                b"height" => self.height = Length::parse(value),
                b"preserveAspectRatio" => self.keep_ratio = value != b"0",
                _ => {}
            }
        }
    }

    fn of(head: &[u8], others: &[&[u8]]) -> Arguments {
        let mut arguments = Arguments::default();
        arguments.read(head);
        for &text in others {
            arguments.read(text);
        }
        arguments
    }

    fn size(self, [width, height]: [u32; 2], cell: [u32; 2], window: [u32; 2]) -> [u32; 2] {
        let wanted = (
            self.width.pixels(cell[0], window[0]),
            self.height.pixels(cell[1], window[1]),
        );
        let size = match wanted {
            (None, None) if width > window[0] => [window[0], scale(height, window[0], width)],
            (None, None) => [width, height],
            (Some(across), None) => [across, scale(height, across, width)],
            (None, Some(down)) => [scale(width, down, height), down],
            (Some(across), Some(down)) if !self.keep_ratio => [across, down],
            (Some(across), Some(down))
                if u64::from(across) * u64::from(height) <= u64::from(down) * u64::from(width) =>
            {
                [across, scale(height, across, width).min(down)]
            }
            (Some(across), Some(down)) => [scale(width, down, height).min(across), down],
        };
        bounded(size)
    }
}

fn scale(length: u32, to: u32, from: u32) -> u32 {
    (u64::from(length) * u64::from(to) / u64::from(from)).clamp(1, u64::from(u32::MAX)) as u32
}

fn bounded([width, height]: [u32; 2]) -> [u32; 2] {
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        [width, height]
    } else {
        [
            scale(width, MAX_SIDE, longest),
            scale(height, MAX_SIDE, longest),
        ]
    }
}

fn decoded(data: &[u8]) -> Option<Image> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => png::decode_within(data, MAX_SIDE),
        [0xFF, 0xD8, ..] => jpeg::decode(data, MAX_SIDE),
        [b'G', b'I', b'F', ..] => gif::decode(data, MAX_SIDE),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => webp::decode(data, MAX_SIDE),
        _ => None,
    }
}

pub(super) fn render(
    arguments: Arguments,
    text: &[u8],
    cell: [u16; 2],
    window: [u32; 2],
) -> Option<([u32; 2], Vec<u8>)> {
    let image = base64::decode(text).ok().and_then(|data| decoded(&data))?;
    let size @ [width, height] =
        arguments.size([image.width, image.height], cell.map(u32::from), window);
    Some((
        size,
        image.premultiplied([0, 0, image.width, image.height], width, height),
    ))
}

fn file<'a>(head: &'a [u8], others: &[&'a [u8]]) -> Option<(Arguments, &'a [u8])> {
    let pieces = std::iter::once(head).chain(others.iter().copied());
    let last = others.len();
    let mut arguments = Arguments::default();
    for (index, piece) in pieces.enumerate() {
        let Some(colon) = piece.iter().position(|&byte| byte == b':') else {
            arguments.read(piece);
            continue;
        };
        arguments.read(&piece[..colon]);
        return (index == last).then(|| (arguments, &piece[colon + 1..]));
    }
    None
}

impl Term {
    pub(crate) fn iterm_command(&mut self, params: &[&[u8]]) {
        let Some((&first, others)) = params.split_first() else {
            return;
        };
        if let Some(head) = first.strip_prefix(b"File=") {
            if let Some((arguments, text)) = file(head, others).filter(|(held, _)| held.inline) {
                self.inline_image(arguments, text.to_vec());
            }
        } else if let Some(head) = first.strip_prefix(b"MultipartFile=") {
            self.multipart_begin(Arguments::of(head, others));
        } else if let Some(text) = first.strip_prefix(b"FilePart=") {
            self.multipart_feed(text, others.is_empty());
        } else if first == b"FileEnd" {
            self.multipart_end();
        }
    }

    fn multipart_begin(&mut self, arguments: Arguments) {
        self.graphics.pending = arguments
            .inline
            .then(|| (Gather::Multipart(arguments), Vec::new()));
    }

    fn multipart_feed(&mut self, text: &[u8], whole: bool) {
        let Some((Gather::Multipart(_), held)) = &mut self.graphics.pending else {
            return;
        };
        if whole && held.len() + text.len() <= MAX_OSC_BYTES {
            held.extend_from_slice(text);
        } else {
            self.graphics.pending = None;
        }
    }

    fn multipart_end(&mut self) {
        if let Some((Gather::Multipart(arguments), text)) = self
            .graphics
            .pending
            .take_if(|(gather, _)| matches!(gather, Gather::Multipart(_)))
        {
            self.inline_image(arguments, text);
        }
    }

    fn inline_image(&mut self, arguments: Arguments, text: Vec<u8>) {
        let cell = self.graphics.cell().map(u32::from);
        let window = [self.cols() as u32 * cell[0], self.lines() as u32 * cell[1]];
        self.defer(Job::Inline {
            arguments,
            text,
            window,
        });
    }

    pub(super) fn lay_inline(
        &mut self,
        [width, height]: [u32; 2],
        pixels: Vec<u8>,
        cell: [u16; 2],
    ) {
        let [cell_w, cell_h] = cell.map(u32::from);
        let picture = self.picture(width, height, pixels);
        self.lay(
            &Spot {
                picture,
                left: 0,
                top: 0,
                rows: height.div_ceil(cell_h),
                image: 0,
                placement: 0,
                fragile: true,
                depth: 0,
                cell,
            },
            true,
        );
        self.step_past(width.div_ceil(cell_w));
    }
}
