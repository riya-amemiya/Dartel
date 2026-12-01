use super::{Block, Frame};
use crate::predict::{DC, HE, TM, VE};
use crate::tables::MODES;

const TREE: [i8; 18] = [
    0, 1, -1, 2, -2, 3, 4, 6, -3, 5, -4, -5, -6, 7, -7, 8, -8, -9,
];

impl Frame<'_> {
    pub(super) fn block(&mut self, top: &mut [u8], left: &mut [u8; 4]) -> Block {
        let bits = &mut self.first;
        let segment = match self.tree {
            Some(tree) if bits.bit(tree[0]) => 2 + usize::from(bits.bit(tree[2])),
            Some(tree) => usize::from(bits.bit(tree[1])),
            None => 0,
        };
        let skip = self.skip.is_some_and(|probability| bits.bit(probability));
        let small = !bits.bit(145);
        let mut modes = [DC; 16];
        if small {
            for (row, left) in left.iter_mut().enumerate() {
                let mut mode = *left;
                for (column, above) in top.iter_mut().enumerate() {
                    let probabilities =
                        &MODES[(usize::from(*above) * 10 + usize::from(mode)) * 9..][..9];
                    let mut node = TREE[usize::from(bits.bit(probabilities[0]))];
                    while node > 0 {
                        node = TREE[2 * node as usize
                            + usize::from(bits.bit(probabilities[node as usize]))];
                    }
                    mode = (-node) as u8;
                    *above = mode;
                    modes[row * 4 + column] = mode;
                }
                *left = mode;
            }
        } else {
            let mode = if bits.bit(156) {
                if bits.bit(128) { TM } else { HE }
            } else if bits.bit(163) {
                VE
            } else {
                DC
            };
            top.fill(mode);
            left.fill(mode);
            modes[0] = mode;
        }
        let chroma = if !bits.bit(142) {
            DC
        } else if !bits.bit(114) {
            VE
        } else if bits.bit(183) {
            TM
        } else {
            HE
        };
        Block {
            segment,
            skip,
            small,
            modes,
            chroma,
        }
    }
}
