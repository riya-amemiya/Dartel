use std::sync::{Arc, Weak};

use dartel_image::{Image, MAX_SIDE};

use super::command::append;
use super::decode::Job;
use super::{
    Command, Gather, MAX_SIXEL, MISSING_IMAGE, Picture, QUOTA, Relative, Showing, Spot, Tile,
    Virtual,
};
use crate::placeholder::{self, Seat};
use crate::{Modes, Row, Term};

impl Spot {
    pub(super) fn tile(&self, index: u32, from: u32, x: u32, width: u32) -> Tile {
        let [cell_w, cell_h] = self.cell.map(u32::from);
        let top = if index == 0 { self.top } else { 0 };
        let y = (index * cell_h).saturating_sub(self.top);
        Tile {
            picture: Arc::clone(&self.picture),
            column: (from / cell_w) as u16,
            left: (from % cell_w) as u16,
            top: top as u16,
            x,
            y,
            width,
            height: (cell_h - top).min(self.picture.height - y),
            cell: self.cell,
            depth: self.depth,
            image: self.image,
            placement: self.placement,
            fragile: self.fragile,
        }
    }
}

impl Virtual {
    fn tile(&self, seat: &Seat) -> Option<Tile> {
        let [cell_w, cell_h] = self.cell.map(u32::from);
        let (x, y) = (
            seat.column.checked_mul(cell_w)?,
            seat.line.checked_mul(cell_h)?,
        );
        (x < self.picture.width && y < self.picture.height).then(|| Tile {
            picture: Arc::clone(&self.picture),
            column: seat.at as u16,
            left: 0,
            top: 0,
            x,
            y,
            width: cell_w.min(self.picture.width - x),
            height: cell_h.min(self.picture.height - y),
            cell: self.cell,
            depth: self.depth,
            image: self.image,
            placement: self.placement,
            fragile: false,
        })
    }
}

impl Showing {
    pub(super) fn render(&self, image: &Image) -> Vec<u8> {
        let scaled = image.premultiplied(self.source, self.inner[0], self.inner[1]);
        if self.area == self.inner {
            scaled
        } else {
            framed(&scaled, self.inner, self.area)
        }
    }
}

fn fitted(
    command: &Command,
    image: &Image,
    [cell_w, cell_h]: [u32; 2],
) -> Result<(Showing, [u32; 2]), &'static str> {
    let (x, y) = (command.x.min(image.width), command.y.min(image.height));
    let span = |wanted: u32, room: u32| if wanted == 0 { room } else { wanted.min(room) };
    let (w, h) = (
        span(command.w, image.width - x),
        span(command.h, image.height - y),
    );
    if w == 0 || h == 0 {
        return Err("EINVAL:the source rectangle is outside the image");
    }
    let columns = command.columns.min(MAX_SIDE / cell_w);
    let rows = command.rows.min(MAX_SIDE / cell_h);
    let fit = |along: u32, from: u32, across: u32| {
        ((u64::from(along) * u64::from(across) / u64::from(from)) as u32).clamp(1, MAX_SIDE)
    };
    let (area, inner) = match (columns * cell_w, rows * cell_h) {
        (0, 0) => ([w, h], [w, h]),
        (across, 0) => ([across, fit(across, w, h)], [across, fit(across, w, h)]),
        (0, down) => ([fit(down, h, w), down], [fit(down, h, w), down]),
        (across, down) if u64::from(across) * u64::from(h) <= u64::from(down) * u64::from(w) => {
            ([across, down], [across, fit(across, w, h).min(down)])
        }
        (across, down) => ([across, down], [fit(down, h, w).min(across), down]),
    };
    Ok((
        Showing {
            picture: Weak::new(),
            source: [x, y, w, h],
            inner,
            area,
        },
        [columns, rows],
    ))
}

#[derive(Debug)]
pub(super) struct Prepared {
    showing: Showing,
    span: [u32; 2],
    pixels: Vec<u8>,
}

pub(super) fn prepare(
    command: &Command,
    named: bool,
    image: &Image,
    cell: [u16; 2],
) -> Result<Prepared, &'static str> {
    if command.unicode && command.parent != 0 {
        return Err("EINVAL:a virtual placement cannot be relative");
    }
    if command.unicode && !named {
        return Err("EINVAL:a virtual placement needs an image id");
    }
    let (showing, span) = fitted(command, image, cell.map(u32::from))?;
    let pixels = showing.render(image);
    Ok(Prepared {
        showing,
        span,
        pixels,
    })
}

fn framed(pixels: &[u8], inner: [u32; 2], outer: [u32; 2]) -> Vec<u8> {
    let (left, top) = (
        ((outer[0] - inner[0]) / 2) as usize,
        ((outer[1] - inner[1]) / 2) as usize,
    );
    let mut canvas = vec![0; outer[0] as usize * outer[1] as usize * 4];
    for (line, row) in pixels.chunks_exact(inner[0] as usize * 4).enumerate() {
        let start = ((top + line) * outer[0] as usize + left) * 4;
        canvas[start..start + row.len()].copy_from_slice(row);
    }
    canvas
}

impl Term {
    pub fn set_cell_size(&mut self, width: u16, height: u16) {
        if height.max(1) != self.graphics.cell[1] {
            self.slide = 0;
        }
        self.graphics.cell = [width.max(1), height.max(1)];
    }

    pub(crate) fn sixel_begin(&mut self, transparent: bool) {
        self.graphics.pending = Some((Gather::Sixel(transparent), Vec::new()));
    }

    pub(crate) fn sixel_feed(&mut self, bytes: &[u8]) {
        if let Some((Gather::Sixel(_), data)) = &mut self.graphics.pending {
            append(data, bytes, MAX_SIXEL);
        }
    }

    pub(crate) fn sixel_end(&mut self) {
        let Some((Gather::Sixel(transparent), data)) = self
            .graphics
            .pending
            .take_if(|(gather, _)| matches!(gather, Gather::Sixel(_)))
        else {
            return;
        };
        let background = self.palette.background;
        self.defer(Job::Sixel {
            data,
            background: (!transparent).then_some([background.r, background.g, background.b]),
        });
    }

    pub(super) fn lay_sixel(&mut self, image: Image, cell: [u16; 2]) {
        let picture = self.picture(image.width, image.height, image.pixels);
        let rows = picture.height.div_ceil(u32::from(cell[1]));
        self.lay(
            &Spot {
                picture,
                left: 0,
                top: 0,
                rows,
                image: 0,
                placement: 0,
                fragile: true,
                depth: 0,
                cell,
            },
            true,
        );
        self.linefeed();
    }

    #[inline]
    #[must_use]
    pub fn has_virtual_placements(&self) -> bool {
        !self.graphics.virtuals.is_empty()
    }

    #[must_use]
    pub fn placeholder_tiles(&self, line: usize) -> Vec<Tile> {
        if self.graphics.virtuals.is_empty() {
            return Vec::new();
        }
        self.seated(&self.visible_row(line))
    }

    pub(super) fn seated(&self, row: &Row) -> Vec<Tile> {
        placeholder::seats(row, |id| self.style(id))
            .filter_map(|seat| {
                self.graphics
                    .virtuals
                    .iter()
                    .rev()
                    .find(|held| {
                        held.image == seat.image
                            && (seat.placement == 0 || held.placement == seat.placement)
                    })?
                    .tile(&seat)
            })
            .collect()
    }

    pub(super) fn put(&mut self, command: &Command) {
        self.prune();
        let id = self.target(command);
        match self.graphics.current(id) {
            Some(image) => self.defer(Job::Place {
                command: *command,
                id,
                image,
            }),
            None => self.answer(command, id, Err(MISSING_IMAGE)),
        }
    }

    pub(super) fn present(
        &mut self,
        command: &Command,
        id: u32,
        cell: [u16; 2],
        prepared: Prepared,
    ) -> Result<(), &'static str> {
        let [cell_w, cell_h] = cell.map(u32::from);
        let Prepared {
            showing,
            span: [columns, rows],
            pixels,
        } = prepared;
        let area = showing.area;
        let (left, top) = (
            command.offset[0].min(cell_w - 1),
            command.offset[1].min(cell_h - 1),
        );
        let replaced = self.replaced(command, id);
        let parent = if command.parent == 0 {
            None
        } else {
            Some(self.parent(command, replaced)?)
        };
        if id != 0 && command.placement != 0 {
            self.strip(|tile| tile.image == id && tile.placement == command.placement);
            self.graphics
                .virtuals
                .retain(|held| held.image != id || held.placement != command.placement);
            self.graphics
                .relatives
                .retain(|held| held.spot.image != id || held.spot.placement != command.placement);
        }
        let picture = self.picture(area[0], area[1], pixels);
        for held in &mut self.graphics.relatives {
            if replaced == Some(held.parent) {
                held.parent = picture.serial;
            }
        }
        if id != 0 {
            let showings = self.graphics.showings.entry(id).or_default();
            showings.retain(|held| held.picture.strong_count() > 0);
            showings.push(Showing {
                picture: Arc::downgrade(&picture),
                ..showing
            });
        }
        if command.unicode {
            self.graphics.virtuals.push(Virtual {
                image: id,
                placement: command.placement,
                picture,
                depth: command.depth,
                cell,
            });
            self.damage.full = true;
            return Ok(());
        }
        let spot = Spot {
            picture,
            left,
            top,
            rows: if rows == 0 {
                (top + area[1]).div_ceil(cell_h)
            } else {
                rows
            },
            image: id,
            placement: command.placement,
            fragile: false,
            depth: command.depth,
            cell,
        };
        if let Some(parent) = parent {
            self.graphics.relatives.push(Relative {
                spot,
                parent,
                shift: command.shift,
                alternate: self.modes.contains(Modes::ALTERNATE),
            });
            return Ok(());
        }
        self.lay(&spot, !command.stay);
        if !command.stay {
            self.step_past(if columns == 0 {
                (left + area[0]).div_ceil(cell_w)
            } else {
                columns
            });
        }
        Ok(())
    }

    pub(super) fn step_past(&mut self, columns: u32) {
        let column = self.cursor.column + columns as usize;
        if column < self.cols() {
            self.move_to_column(column);
        } else {
            self.carriage_return();
            self.linefeed();
        }
    }

    pub(super) fn picture(&mut self, width: u32, height: u32, pixels: Vec<u8>) -> Arc<Picture> {
        self.graphics.serial += 1;
        let picture = Arc::new(Picture {
            serial: self.graphics.serial,
            width,
            height,
            pixels,
        });
        self.graphics.placed.push(Arc::downgrade(&picture));
        let dropped = self.graphics.trim_pictures(QUOTA);
        if !dropped.is_empty() {
            self.graphics
                .virtuals
                .retain(|held| !dropped.contains(&held.picture.serial));
            self.graphics
                .relatives
                .retain(|held| !dropped.contains(&held.spot.picture.serial));
            self.strip(|tile| dropped.contains(&tile.picture.serial));
        }
        picture
    }

    pub(super) fn lay(&mut self, spot: &Spot, advance: bool) {
        let cell_w = u32::from(spot.cell[0]);
        let (start, column) = (self.cursor.line, self.cursor.column);
        let width = spot
            .picture
            .width
            .min((self.cols() - column) as u32 * cell_w - spot.left);
        let covered = column..column + (spot.left + width).div_ceil(cell_w) as usize;
        for index in 0..spot.rows {
            let line = if advance {
                self.cursor.line
            } else {
                start + index as usize
            };
            if line >= self.lines() {
                break;
            }
            let row = self.grid.row_mut(line);
            if spot.fragile {
                row.uncover(covered.clone());
            }
            row.place(spot.tile(index, column as u32 * cell_w + spot.left, 0, width));
            if advance && index + 1 < spot.rows {
                if self.cursor.line != self.bottom && self.cursor.line + 1 >= self.lines() {
                    break;
                }
                self.linefeed();
            }
        }
        self.damage.full = true;
    }
}
