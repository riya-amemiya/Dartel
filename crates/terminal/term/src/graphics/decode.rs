use std::sync::Arc;

use dartel_image::Image;
use dartel_sixel as sixel;
use hc_internal::base64;

use super::place::Prepared;
use super::{Arguments, Command, frames, inline, place, transmit};
use crate::Term;

#[derive(Clone, Debug)]
pub(super) enum Payload {
    Text(Vec<u8>),
    Bytes(Option<Vec<u8>>),
}

impl Payload {
    fn bytes(self) -> Option<Vec<u8>> {
        match self {
            Payload::Text(text) => base64::decode(&text).ok(),
            Payload::Bytes(bytes) => bytes,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Job {
    Transmit {
        command: Command,
        payload: Payload,
    },
    Place {
        command: Command,
        id: u32,
        image: Arc<Image>,
    },
    Frame {
        command: Command,
        id: u32,
        payload: Payload,
        root: Arc<Image>,
        count: usize,
        canvas: Option<Arc<Image>>,
    },
    Sixel {
        data: Vec<u8>,
        background: Option<[u8; 3]>,
    },
    Inline {
        arguments: Arguments,
        text: Vec<u8>,
        window: [u32; 2],
    },
}

#[derive(Clone, Debug)]
pub struct Decode {
    job: Job,
    cell: [u16; 2],
}

#[derive(Debug)]
enum Done {
    Transmit {
        command: Command,
        image: Result<Arc<Image>, &'static str>,
        placed: Option<Result<Prepared, &'static str>>,
    },
    Place {
        command: Command,
        id: u32,
        placed: Result<Prepared, &'static str>,
    },
    Frame {
        command: Command,
        id: u32,
        root: Arc<Image>,
        frame: Result<Image, &'static str>,
    },
    Sixel(Option<Image>),
    Inline(Option<([u32; 2], Vec<u8>)>),
}

#[derive(Debug)]
pub struct Decoded {
    done: Done,
    cell: [u16; 2],
}

impl Decode {
    #[must_use]
    pub fn run(self) -> Decoded {
        let cell = self.cell;
        let done = match self.job {
            Job::Transmit { command, payload } => {
                let image = transmit::load(&command, payload.bytes()).map(Arc::new);
                let placed = match &image {
                    Ok(image) if command.action == b'T' => Some(place::prepare(
                        &command,
                        command.id != 0 || command.number != 0,
                        image,
                        cell,
                    )),
                    _ => None,
                };
                Done::Transmit {
                    command,
                    image,
                    placed,
                }
            }
            Job::Place { command, id, image } => Done::Place {
                command,
                id,
                placed: place::prepare(&command, id != 0, &image, cell),
            },
            Job::Frame {
                command,
                id,
                payload,
                root,
                count,
                canvas,
            } => Done::Frame {
                frame: frames::painted(&command, payload.bytes(), &root, count, canvas.as_deref()),
                command,
                id,
                root,
            },
            Job::Sixel { data, background } => Done::Sixel(sixel::decode(&data, background)),
            Job::Inline {
                arguments,
                text,
                window,
            } => Done::Inline(inline::render(arguments, &text, cell, window)),
        };
        Decoded { done, cell }
    }
}

impl Term {
    pub fn take_decode(&mut self) -> Option<Decode> {
        self.graphics.decode.take()
    }

    pub fn complete(&mut self, decoded: Decoded) {
        let cell = decoded.cell;
        match decoded.done {
            Done::Transmit {
                command,
                image,
                placed,
            } => self.keep_image(&command, image, placed, cell),
            Done::Place {
                command,
                id,
                placed,
            } => {
                let result = placed.and_then(|prepared| self.present(&command, id, cell, prepared));
                self.answer(&command, id, result);
            }
            Done::Frame {
                command,
                id,
                root,
                frame,
            } => {
                let result = frame.and_then(|image| self.keep_frame(&command, id, &root, image));
                self.answer(&command, id, result);
            }
            Done::Sixel(image) => {
                if let Some(image) = image {
                    self.lay_sixel(image, cell);
                }
            }
            Done::Inline(shown) => {
                if let Some((size, pixels)) = shown {
                    self.lay_inline(size, pixels, cell);
                }
            }
        }
    }

    pub(crate) fn decoding(&self) -> bool {
        self.graphics.decode.is_some()
    }

    pub(super) fn defer(&mut self, job: Job) {
        self.graphics.decode = Some(Decode {
            job,
            cell: self.graphics.cell,
        });
    }
}
