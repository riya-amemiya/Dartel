use std::ops::Range;

use hc_internal::json::{Out, ToJson, to_string};

use super::{Attrs, Cell, Color, Modes, Point, Rgb, Span, Style, Term};

const ATTRS: [(Attrs, &str); 8] = [
    (Attrs::BOLD, "bold"),
    (Attrs::DIM, "dim"),
    (Attrs::ITALIC, "italic"),
    (Attrs::ANY_UNDERLINE, "underline"),
    (Attrs::BLINK, "blink"),
    (Attrs::INVERSE, "reverse"),
    (Attrs::HIDDEN, "hidden"),
    (Attrs::STRIKETHROUGH, "strikethrough"),
];

struct Screen<'a>(&'a Term);

struct Caret<'a>(&'a Term);

struct Line<'a> {
    term: &'a Term,
    line: usize,
}

struct Run<'a> {
    term: &'a Term,
    line: usize,
    columns: Range<usize>,
    style: Style,
}

struct Shade<'a>(&'a Term, Color);

impl Term {
    #[must_use]
    pub fn screen_json(&self) -> String {
        to_string(&Screen(self))
    }
}

fn shown(term: &Term, cell: Cell) -> Style {
    let style = term.style(cell.style());
    let mut attrs = style.attrs;
    if term.modes.contains(Modes::REVERSE_VIDEO) {
        attrs.set(Attrs::INVERSE, !attrs.contains(Attrs::INVERSE));
    }
    Style {
        foreground: style.foreground,
        background: style.background,
        attrs,
        ..Style::default()
    }
}

fn text(term: &Term, line: usize, columns: &Range<usize>) -> String {
    let line = term.grid.history() + line;
    term.text(Span {
        start: Point {
            line,
            column: columns.start,
        },
        end: Point {
            line,
            column: columns.end - 1,
        },
    })
}

impl ToJson for Screen<'_> {
    fn to_json(&self, out: &mut Out<'_>) {
        let term = self.0;
        let rows: Vec<Line<'_>> = (0..term.lines())
            .filter(|&line| term.grid.row(line).occupied() > 0)
            .map(|line| Line { term, line })
            .collect();
        out.object()
            .field("lines", &term.lines())
            .field("columns", &term.cols())
            .field("alternate_screen", &term.modes.contains(Modes::ALTERNATE))
            .field("cursor", &Caret(term))
            .field("rows", &rows);
    }
}

impl ToJson for Caret<'_> {
    fn to_json(&self, out: &mut Out<'_>) {
        let term = self.0;
        out.object()
            .field("line", &(term.cursor.line + 1))
            .field("column", &(term.cursor.column + 1))
            .field("visible", &term.modes.contains(Modes::CURSOR_VISIBLE));
    }
}

impl ToJson for Line<'_> {
    fn to_json(&self, out: &mut Out<'_>) {
        let Line { term, line } = *self;
        let row = term.grid.row(line);
        let columns = 0..row.occupied();
        let runs: Vec<Run<'_>> = row.cells()[columns.clone()]
            .chunk_by(|&left, &right| shown(term, left) == shown(term, right))
            .scan(0, |start, cells| {
                let columns = *start..*start + cells.len();
                *start = columns.end;
                Some(Run {
                    term,
                    line,
                    columns,
                    style: shown(term, cells[0]),
                })
            })
            .filter(|run| run.style != Style::default())
            .collect();
        out.object()
            .field("line", &(line + 1))
            .field("text", &text(term, line, &columns))
            .field("runs", &runs);
    }
}

impl ToJson for Run<'_> {
    fn to_json(&self, out: &mut Out<'_>) {
        let mut object = out.object();
        object
            .field("column", &(self.columns.start + 1))
            .field("text", &text(self.term, self.line, &self.columns));
        for (name, color) in [
            ("foreground", self.style.foreground),
            ("background", self.style.background),
        ] {
            if color != Color::DEFAULT {
                object.field(name, &Shade(self.term, color));
            }
        }
        for (attr, name) in ATTRS {
            if self.style.attrs.contains(attr) {
                object.field(name, &true);
            }
        }
    }
}

impl ToJson for Shade<'_> {
    fn to_json(&self, out: &mut Out<'_>) {
        let Shade(term, color) = *self;
        let index = color.bits() as u8;
        if color == Color::indexed(index) {
            out.unsigned(u64::from(index));
        } else {
            let Rgb { r, g, b } = term.palette.resolve(color, Rgb::default());
            out.string(&format!("#{r:02x}{g:02x}{b:02x}"));
        }
    }
}
