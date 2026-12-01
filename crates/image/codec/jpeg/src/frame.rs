use super::coefficients::Run;

pub(super) struct Part {
    pub(super) id: u8,
    pub(super) across: usize,
    pub(super) down: usize,
    pub(super) quant: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) columns: usize,
    pub(super) rows: usize,
}

pub(super) struct Frame {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) progressive: bool,
    pub(super) across: usize,
    pub(super) down: usize,
    pub(super) columns: usize,
    pub(super) rows: usize,
    pub(super) parts: Vec<Part>,
}

impl Frame {
    pub(super) fn parse(marker: u8, payload: &[u8], side: u32) -> Option<Frame> {
        let (&[8, h0, h1, w0, w1, count], rest) = payload.split_first_chunk::<6>()? else {
            return None;
        };
        let height = usize::from(u16::from_be_bytes([h0, h1]));
        let width = usize::from(u16::from_be_bytes([w0, w1]));
        let sides = 1..=side as usize;
        (sides.contains(&width)
            && sides.contains(&height)
            && matches!(count, 1 | 3 | 4)
            && rest.len() == 3 * usize::from(count))
        .then_some(())?;
        let factors = rest
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[id, sampling, quant]| {
                let (across, down) = (usize::from(sampling >> 4), usize::from(sampling & 15));
                ((1..=4).contains(&across) && (1..=4).contains(&down) && quant < 4).then_some((
                    id,
                    across,
                    down,
                    usize::from(quant),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let across = factors.iter().fold(1, |most, factor| most.max(factor.1));
        let down = factors.iter().fold(1, |most, factor| most.max(factor.2));
        let (columns, rows) = (width.div_ceil(8 * across), height.div_ceil(8 * down));
        Some(Frame {
            width,
            height,
            progressive: marker == 0xC2,
            across,
            down,
            columns,
            rows,
            parts: factors
                .into_iter()
                .map(|(id, h, v, quant)| Part {
                    id,
                    across: h,
                    down: v,
                    quant,
                    width: (width * h).div_ceil(across),
                    height: (height * v).div_ceil(down),
                    columns: columns * h,
                    rows: rows * v,
                })
                .collect(),
        })
    }

    pub(super) fn walk<'a>(
        &self,
        run: &mut Run<'a>,
        members: &[Member],
        interval: usize,
        mut visit: impl FnMut(&mut Run<'a>, usize, usize, usize) -> Option<()>,
    ) -> Option<()> {
        let parts: Vec<&Part> = members
            .iter()
            .map(|member| &self.parts[member.part])
            .collect();
        let (columns, rows) = match parts.as_slice() {
            [part] => (part.width.div_ceil(8), part.height.div_ceil(8)),
            _ => (self.columns, self.rows),
        };
        for index in 0..columns * rows {
            if index != 0 && index.checked_rem(interval) == Some(0) {
                run.restart((index / interval - 1) % 8)?;
            }
            let (x, y) = (index % columns, index / columns);
            if parts.len() == 1 {
                visit(run, 0, x, y)?;
                continue;
            }
            for (slot, part) in parts.iter().enumerate() {
                for row in 0..part.down {
                    for column in 0..part.across {
                        visit(run, slot, x * part.across + column, y * part.down + row)?;
                    }
                }
            }
        }
        Some(())
    }
}

pub(super) struct Member {
    pub(super) part: usize,
    pub(super) dc: usize,
    pub(super) ac: usize,
}
