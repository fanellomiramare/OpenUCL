//! A figure as a list of shapes: the window paints them and [`Figure::svg`] writes them, so
//! that a graph is the same on the screen and in a file.

use std::fmt::Write;

/// What a colour is for; its shade depends on the theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ink {
    Text,
    Weak,
    Axis,
    Grid,
    Surface,
    /// A series of the data, in the fixed order of [`SERIES`]; it starts again after the last.
    Series(usize),
}

/// The colours of the series for the light theme and the dark one, in an order that keeps
/// neighbours apart for colour-blind readers too.
pub const SERIES: [([u8; 3], [u8; 3]); 8] = [
    ([0x25, 0x7d, 0xe0], [0x33, 0x8c, 0xed]),
    ([0xf4, 0x72, 0x30], [0xe7, 0x66, 0x24]),
    ([0x00, 0xb8, 0x94], [0x00, 0xa8, 0x88]),
    ([0xf2, 0xa6, 0x00], [0xd2, 0x8e, 0x05]),
    ([0xee, 0x7f, 0xac], [0xe2, 0x4d, 0x8b]),
    ([0x00, 0x8a, 0x17], [0x0a, 0xac, 0x23]),
    ([0x6a, 0x4c, 0xe2], [0x98, 0x87, 0xef]),
    ([0xec, 0x46, 0x47], [0xeb, 0x62, 0x63]),
];

impl Ink {
    pub fn rgb(self, dark: bool) -> [u8; 3] {
        let (light, night) = match self {
            Ink::Text => ([0x1c, 0x1e, 0x21], [0xec, 0xec, 0xec]),
            Ink::Weak => ([0x5c, 0x60, 0x66], [0xa2, 0xa5, 0xaa]),
            Ink::Axis => ([0xc4, 0xc8, 0xcd], [0x4a, 0x4d, 0x52]),
            Ink::Grid => ([0xe8, 0xea, 0xed], [0x2b, 0x2d, 0x30]),
            Ink::Surface => ([0xff, 0xff, 0xff], [0x19, 0x19, 0x19]),
            Ink::Series(i) => SERIES[i % SERIES.len()],
        };
        if dark { night } else { light }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Start,
    Middle,
    End,
}

pub type Point = [f64; 2];
/// A colour with its opacity.
pub type Fill = (Ink, f64);
/// A colour with the width of the line.
pub type Stroke = (Ink, f64);

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// `dash`: length of the strokes and of the gaps.
    Line {
        from: Point,
        to: Point,
        stroke: Stroke,
        dash: Option<[f64; 2]>,
    },
    Curve {
        points: Vec<Point>,
        stroke: Stroke,
    },
    Rect {
        min: Point,
        max: Point,
        radius: f64,
        fill: Fill,
        stroke: Option<Stroke>,
    },
    Circle {
        center: Point,
        radius: f64,
        fill: Fill,
        stroke: Stroke,
    },
    /// A closed convex outline.
    Polygon {
        points: Vec<Point>,
        fill: Fill,
        stroke: Stroke,
    },
    /// The area between two curves with the same x.
    Band {
        upper: Vec<Point>,
        lower: Vec<Point>,
        fill: Fill,
    },
    Text(Text),
}

/// One line of text, centred on `at` vertically.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub at: Point,
    pub text: String,
    pub size: f64,
    pub ink: Ink,
    pub align: Align,
    /// Reads from the bottom up.
    pub vertical: bool,
    /// An outline in the colour of the background, for a text over the data.
    pub halo: bool,
}

/// What the window says when the mouse is over an area.
#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub min: Point,
    pub max: Point,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Figure {
    pub width: f64,
    pub height: f64,
    pub shapes: Vec<Shape>,
    pub tips: Vec<Tip>,
}

impl Figure {
    pub fn line(&mut self, from: Point, to: Point, stroke: Stroke) {
        self.shapes.push(Shape::Line { from, to, stroke, dash: None });
    }

    pub fn dashed(&mut self, from: Point, to: Point, stroke: Stroke, dash: [f64; 2]) {
        self.shapes.push(Shape::Line { from, to, stroke, dash: Some(dash) });
    }

    pub fn text(&mut self, at: Point, text: impl Into<String>, ink: Ink, align: Align) -> &mut Text {
        let text = Text { at, text: text.into(), size: 12.0, ink, align, vertical: false, halo: false };
        self.shapes.push(Shape::Text(text));
        match self.shapes.last_mut() {
            Some(Shape::Text(text)) => text,
            _ => unreachable!("just added"),
        }
    }

    pub fn tip(&mut self, min: Point, max: Point, text: String) {
        self.tips.push(Tip { min, max, text });
    }

    /// The tip of the smallest area that holds the point.
    pub fn tip_at(&self, [x, y]: Point) -> Option<&str> {
        let inside = |t: &&Tip| (t.min[0]..=t.max[0]).contains(&x) && (t.min[1]..=t.max[1]).contains(&y);
        // Between areas of the same size, the one whose centre is closer.
        let rank = |t: &Tip| {
            let area = (t.max[0] - t.min[0]) * (t.max[1] - t.min[1]);
            let away = (t.min[0] + t.max[0] - 2.0 * x).hypot(t.min[1] + t.max[1] - 2.0 * y);
            (area.round(), away)
        };
        let closer = |a: &&Tip, b: &&Tip| {
            let ((area_a, away_a), (area_b, away_b)) = (rank(a), rank(b));
            area_a.total_cmp(&area_b).then(away_a.total_cmp(&away_b))
        };
        self.tips.iter().filter(inside).min_by(closer).map(|t| t.text.as_str())
    }

    /// The figure as an SVG file, on the background of the theme.
    pub fn svg(&self, dark: bool) -> String {
        let (w, h) = (n(self.width), n(self.height));
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" \
             font-family=\"'Segoe UI', Ubuntu, 'Helvetica Neue', Arial, sans-serif\">\n\
             <rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>\n",
            hex(Ink::Surface, dark)
        );
        for shape in &self.shapes {
            write_shape(&mut out, shape, dark);
            out.push('\n');
        }
        out + "</svg>\n"
    }
}

fn hex(ink: Ink, dark: bool) -> String {
    let [r, g, b] = ink.rgb(dark);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A coordinate with at most two decimals.
fn n(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn write_shape(out: &mut String, shape: &Shape, dark: bool) {
    let stroke =
        |(ink, width): Stroke| format!("stroke=\"{}\" stroke-width=\"{}\"", hex(ink, dark), n(width));
    let fill = |(ink, opacity): Fill| {
        let opacity = if opacity < 1.0 { format!(" fill-opacity=\"{}\"", n(opacity)) } else { String::new() };
        format!("fill=\"{}\"{opacity}", hex(ink, dark))
    };
    let path = |points: &mut dyn Iterator<Item = &Point>| {
        points.map(|[x, y]| format!("{} {}", n(*x), n(*y))).collect::<Vec<_>>().join("L")
    };
    let written = match shape {
        Shape::Line { from, to, stroke: s, dash } => {
            let dash =
                dash.map_or(String::new(), |[on, off]| format!(" stroke-dasharray=\"{} {}\"", n(on), n(off)));
            let [[x1, y1], [x2, y2]] = [from, to].map(|p| p.map(n));
            write!(out, "<line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" {}{dash}/>", stroke(*s))
        }
        Shape::Curve { points, stroke: s } => {
            let line = path(&mut points.iter());
            write!(out, "<path d=\"M{line}\" fill=\"none\" stroke-linejoin=\"round\" {}/>", stroke(*s))
        }
        Shape::Rect { min, max, radius, fill: f, stroke: s } => {
            let [x, y, w, h] = [min[0], min[1], max[0] - min[0], max[1] - min[1]].map(n);
            let line = s.map_or(String::new(), |s| format!(" {}", stroke(s)));
            let (radius, f) = (n(*radius), fill(*f));
            write!(out, "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"{radius}\" {f}{line}/>")
        }
        Shape::Circle { center, radius, fill: f, stroke: s } => {
            let [x, y] = center.map(n);
            write!(out, "<circle cx=\"{x}\" cy=\"{y}\" r=\"{}\" {} {}/>", n(*radius), fill(*f), stroke(*s))
        }
        Shape::Polygon { points, fill: f, stroke: s } => {
            let line = path(&mut points.iter());
            write!(out, "<path d=\"M{line}z\" {} {}/>", fill(*f), stroke(*s))
        }
        Shape::Band { upper, lower, fill: f } => {
            let line = path(&mut upper.iter().chain(lower.iter().rev()));
            write!(out, "<path d=\"M{line}z\" {}/>", fill(*f))
        }
        Shape::Text(t) => {
            let [x, y] = t.at.map(n);
            let place = match t.vertical {
                true => format!("transform=\"translate({x} {y}) rotate(-90)\""),
                false => format!("x=\"{x}\" y=\"{y}\""),
            };
            let anchor = match t.align {
                Align::Start => "",
                Align::Middle => " text-anchor=\"middle\"",
                Align::End => " text-anchor=\"end\"",
            };
            let halo = match t.halo {
                true => format!(
                    " stroke=\"{}\" stroke-width=\"3\" paint-order=\"stroke\"",
                    hex(Ink::Surface, dark)
                ),
                false => String::new(),
            };
            let (size, color) = (n(t.size), hex(t.ink, dark));
            let text = t.text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            write!(
                out,
                "<text {place} dy=\".35em\" font-size=\"{size}\" fill=\"{color}\"{anchor}{halo}>{text}</text>"
            )
        }
    };
    written.expect("writing to a string");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_holds_every_shape_and_escapes_the_names() {
        let mut figure = Figure { width: 100.0, height: 50.0, ..Default::default() };
        figure.dashed([0.0, 1.0], [10.0, 1.255], (Ink::Series(8), 1.5), [6.0, 4.0]);
        figure.text([5.0, 5.0], "Zn <0.5 & Cu", Ink::Text, Align::End).halo = true;
        let svg = figure.svg(false);
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"50\""));
        assert!(svg.contains("stroke=\"#257de0\" stroke-width=\"1.5\" stroke-dasharray=\"6 4\""), "{svg}");
        assert!(svg.contains(">Zn &lt;0.5 &amp; Cu</text>"), "{svg}");
        assert!(figure.svg(true).contains("fill=\"#191919\""));
    }

    #[test]
    fn the_smallest_area_under_the_mouse_speaks() {
        let mut figure = Figure::default();
        figure.tip([0.0, 0.0], [100.0, 100.0], "box".into());
        figure.tip([10.0, 10.0], [20.0, 20.0], "left".into());
        figure.tip([16.0, 10.0], [26.0, 20.0], "right".into());
        assert_eq!(figure.tip_at([17.0, 15.0]), Some("left"));
        assert_eq!(figure.tip_at([19.0, 15.0]), Some("right"));
        assert_eq!(figure.tip_at([50.0, 50.0]), Some("box"));
        assert_eq!(figure.tip_at([150.0, 50.0]), None);
    }
}
