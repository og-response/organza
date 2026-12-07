//! Icons: SVG outlines read once, rasterized into the glyph atlas per device
//! size by the [`Ui`].

use crate::geom::{Point, Rect};
use crate::image::{Fit, fit};
use crate::path::{Map, Path, parse_number, parse_numbers, parse_points};
use crate::raster::{FillRule, Raster};
use crate::tree::Ui;

thread_local! {
    /// The rasterizer's buffers, kept between calls so that each icon does
    /// not allocate and zero two bitmap-sized buffers.
    static SCRATCH: std::cell::RefCell<Raster> = std::cell::RefCell::new(Raster::new(0, 0));
}

/// A handle to an icon added with [`Ui::add_icon`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IconId {
    pub(crate) idx: u32,
}

/// One outline of an icon. It is filled when `fill` is set and stroked when
/// `stroke` is set. Both may be set: the fill and the stroke then combine as
/// one shape drawn over the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The outline, in the icon's view box units.
    pub path: Path,
    /// The fill rule, or None when the outline is not filled.
    pub fill: Option<FillRule>,
    /// The stroke width, in view box units.
    pub stroke: Option<f32>,
}

/// A vector icon: outlines in a view box, drawn in one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    view_box: Rect,
    shapes: Vec<Shape>,
}

impl Icon {
    /// Reads an SVG document. The view box is its `viewBox`, or its `width`
    /// and `height`. Shapes are the path, circle, ellipse, rect, line,
    /// polyline and polygon elements, inside `g` and `svg`. Paints and
    /// stroke widths and fill rules are inherited down the tree. Other
    /// elements and attributes are ignored. `None` for a `transform`, path
    /// data that does not parse, or no view box.
    pub fn from_svg(svg: &str) -> Option<Icon> {
        let mut doc = Document::default();
        let mut rest = svg;
        while let Some(at) = rest.find('<') {
            rest = &rest[at..];
            if let Some(after) = rest.strip_prefix("<!--") {
                rest = &after[after.find("-->")? + 3..];
                continue;
            }
            let end = rest.find('>')?;
            let body = &rest[1..end];
            rest = &rest[end + 1..];
            if body.starts_with(['?', '!']) {
                continue;
            }
            match body.strip_prefix('/') {
                Some(name) => doc.close(name.trim()),
                None => doc.open(body)?,
            }
        }
        doc.finish()
    }

    /// The view box, in the icon's own units: its `viewBox`, or its width and height.
    pub fn view_box(&self) -> Rect {
        self.view_box
    }

    /// The outlines, in the order they are drawn.
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// The part of a `width` by `height` pixel box that the view box fills,
    /// with its aspect kept and centred (SVG's `xMidYMid meet`).
    pub fn fitted(&self, width: u32, height: u32) -> Rect {
        let bx = Rect::new(0., 0., width as f32, height as f32);
        fit(bx, (self.view_box.w, self.view_box.h), Fit::Contain).0
    }

    /// The icon's coverage in a `width` by `height` pixel box, one byte per
    /// pixel, row by row from the top. Empty when either side is zero.
    pub fn rasterize(&self, width: u32, height: u32) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let drawn = self.fitted(width, height);
        let scale = drawn.w / self.view_box.w;
        let map =
            Map { scale, offset: Point { x: drawn.x - self.view_box.x * scale, y: drawn.y - self.view_box.y * scale } };
        SCRATCH.with(|scratch| {
            let mut raster = scratch.borrow_mut();
            raster.reset(width as usize, height as usize);
            for shape in &self.shapes {
                if let Some(rule) = shape.fill {
                    raster.fill(&shape.path, map, rule);
                }
                if let Some(stroke) = shape.stroke {
                    raster.stroke(&shape.path, map, stroke);
                }
            }
            raster.mask()
        })
    }
}

impl Ui {
    /// Adds an icon and returns its id. Nodes draw it with [`crate::icon`].
    pub fn add_icon(&mut self, icon: Icon) -> IconId {
        self.icons.push(icon);
        IconId { idx: self.icons.len() as u32 - 1 }
    }

    pub(crate) fn icon_of(&self, id: IconId) -> Option<&Icon> {
        self.icons.get(id.idx as usize)
    }
}

/// What an element inherits: how its shapes are filled and stroked.
#[derive(Clone, Copy)]
struct Paint {
    fill: bool,
    rule: FillRule,
    stroke: bool,
    width: f32,
}

impl Paint {
    /// SVG's initial values: filled with the nonzero rule, not stroked.
    const INITIAL: Paint = Paint { fill: true, rule: FillRule::NonZero, stroke: false, width: 1. };

    /// This paint with the presentation attributes of one element applied.
    /// Paint colours are ignored: a `none` turns a paint off, anything else turns it on.
    fn with(mut self, attrs: &[(&str, &str)]) -> Paint {
        for &(name, value) in attrs {
            match name {
                "fill" => self.fill = value != "none",
                "stroke" => self.stroke = value != "none",
                "stroke-width" => self.width = parse_number(value).unwrap_or(self.width),
                "fill-rule" => match value {
                    "evenodd" => self.rule = FillRule::EvenOdd,
                    "nonzero" => self.rule = FillRule::NonZero,
                    _ => {}
                },
                _ => {}
            }
        }
        self
    }
}

/// A open element, with the paint its children inherit.
struct Frame<'a> {
    name: &'a str,
    paint: Paint,
    /// Whether it is a group whose shapes are drawn: `svg` or `g`.
    group: bool,
}

/// The elements read so far, as a stack of open ones, and the shapes found.
#[derive(Default)]
struct Document<'a> {
    stack: Vec<Frame<'a>>,
    /// How many open elements are not groups. Shapes inside them are not drawn.
    hidden: usize,
    root_seen: bool,
    view_box: Option<Rect>,
    shapes: Vec<Shape>,
}

impl<'a> Document<'a> {
    /// Reads an opening tag: its name and attributes, and whether it closes itself.
    fn open(&mut self, body: &'a str) -> Option<()> {
        let self_closing = body.ends_with('/');
        let body = body.trim_end_matches('/');
        let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
        let (name, attrs) = body.split_at(name_end);
        let attrs = attributes(attrs)?;
        if attrs.iter().any(|(k, _)| *k == "transform") {
            return None;
        }
        if !self.root_seen {
            if name != "svg" {
                return None;
            }
            self.root_seen = true;
            self.view_box = view_box(&attrs);
        }
        let inherited = self.stack.last().map_or(Paint::INITIAL, |f| f.paint);
        let paint = inherited.with(&attrs);
        if self.hidden == 0
            && is_shape(name)
            && let Some(shape) = outline(name, &attrs)?
        {
            self.shapes.push(Shape {
                path: shape,
                fill: paint.fill.then_some(paint.rule),
                stroke: (paint.stroke && paint.width > 0.).then_some(paint.width),
            });
        }
        if !self_closing {
            let group = matches!(name, "svg" | "g");
            self.hidden += usize::from(!group);
            self.stack.push(Frame { name, paint, group });
        }
        Some(())
    }

    /// Closes the innermost open element called `name`, and any left open inside it.
    fn close(&mut self, name: &str) {
        if let Some(at) = self.stack.iter().rposition(|f| f.name == name) {
            for frame in self.stack.drain(at..) {
                self.hidden -= usize::from(!frame.group);
            }
        }
    }

    fn finish(self) -> Option<Icon> {
        let view_box = self.view_box.filter(|b| self.root_seen && b.w > 0. && b.h > 0.)?;
        Some(Icon { view_box, shapes: self.shapes })
    }
}

fn is_shape(name: &str) -> bool {
    matches!(name, "path" | "circle" | "ellipse" | "rect" | "line" | "polyline" | "polygon")
}

/// The value of attribute `name`, if the element has it.
fn value<'v>(attrs: &[(&str, &'v str)], name: &str) -> Option<&'v str> {
    attrs.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

/// A numeric attribute, 0 when missing or not a number.
fn number(attrs: &[(&str, &str)], name: &str) -> f32 {
    value(attrs, name).and_then(parse_number).unwrap_or(0.)
}

/// The attributes of a tag: `name="value"` or `name='value'` pairs.
fn attributes(mut s: &str) -> Option<Vec<(&str, &str)>> {
    let mut out = Vec::new();
    loop {
        s = s.trim_start();
        if s.is_empty() {
            return Some(out);
        }
        let eq = s.find('=')?;
        let name = s[..eq].trim();
        s = s[eq + 1..].trim_start();
        let quote = *s.as_bytes().first()?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        let close = s[1..].find(quote as char)?;
        out.push((name, &s[1..1 + close]));
        s = &s[close + 2..];
    }
}

fn view_box(attrs: &[(&str, &str)]) -> Option<Rect> {
    if let Some(v) = value(attrs, "viewBox") {
        return match parse_numbers(v).as_slice() {
            &[x, y, w, h] => Some(Rect::new(x, y, w, h)),
            _ => None,
        };
    }
    let w = value(attrs, "width").and_then(parse_number)?;
    let h = value(attrs, "height").and_then(parse_number)?;
    Some(Rect::new(0., 0., w, h))
}

/// The outline of a shape element. `None` when its path data does not parse.
fn outline(name: &str, attrs: &[(&str, &str)]) -> Option<Option<Path>> {
    let point = |x: &str, y: &str| Point { x: number(attrs, x), y: number(attrs, y) };
    let path = match name {
        "path" => Path::parse(value(attrs, "d").unwrap_or(""))?,
        "circle" => {
            let r = number(attrs, "r");
            Path::ellipse(number(attrs, "cx"), number(attrs, "cy"), r, r)
        }
        "ellipse" => Path::ellipse(number(attrs, "cx"), number(attrs, "cy"), number(attrs, "rx"), number(attrs, "ry")),
        "rect" => {
            let (rx, ry) = (value(attrs, "rx").and_then(parse_number), value(attrs, "ry").and_then(parse_number));
            let (rx, ry) = (rx.or(ry).unwrap_or(0.), ry.or(rx).unwrap_or(0.));
            Path::rect(number(attrs, "x"), number(attrs, "y"), number(attrs, "width"), number(attrs, "height"), rx, ry)
        }
        "line" => Path::line(point("x1", "y1"), point("x2", "y2")),
        "polyline" | "polygon" => {
            Path::polyline(&parse_points(value(attrs, "points").unwrap_or("")), name == "polygon")
        }
        _ => return Some(None),
    };
    Some(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Rect, point};
    use crate::path::Segment;
    use crate::raster::FillRule;

    fn icon(svg: &str) -> Icon {
        Icon::from_svg(svg).unwrap_or_else(|| panic!("{svg} should read"))
    }

    fn only(svg: &str) -> Shape {
        let i = icon(svg);
        assert_eq!(i.shapes().len(), 1, "one shape in {svg}");
        i.shapes()[0].clone()
    }

    #[test]
    fn the_view_box_comes_from_the_viewbox_or_the_width_and_height() {
        assert_eq!(icon(r#"<svg viewBox="0 0 24 12"></svg>"#).view_box(), Rect::new(0., 0., 24., 12.));
        assert_eq!(icon(r#"<svg viewBox="-2 1 10 5"></svg>"#).view_box(), Rect::new(-2., 1., 10., 5.));
        assert_eq!(icon(r#"<svg width="16px" height="8"></svg>"#).view_box(), Rect::new(0., 0., 16., 8.));
        assert!(Icon::from_svg(r#"<svg></svg>"#).is_none());
        assert!(Icon::from_svg(r#"<g></g>"#).is_none(), "the root must be svg");
    }

    #[test]
    fn every_shape_element_is_read() {
        let svg = r#"<svg viewBox="0 0 24 24">
            <path d="M0 0 L4 4"/>
            <circle cx="5" cy="5" r="2"/>
            <ellipse cx="5" cy="5" rx="3" ry="2"/>
            <rect x="1" y="1" width="4" height="4" rx="1"/>
            <line x1="0" y1="0" x2="3" y2="3"/>
            <polyline points="0,0 1,1 2,0"/>
            <polygon points="0,0 1,1 2,0"/>
        </svg>"#;
        assert_eq!(icon(svg).shapes().len(), 7);
    }

    #[test]
    fn a_shape_is_filled_by_default_and_not_stroked() {
        let s = only(r#"<svg viewBox="0 0 4 4"><path d="M0 0 L4 0 L4 4 Z"/></svg>"#);
        assert_eq!(s.fill, Some(FillRule::NonZero));
        assert_eq!(s.stroke, None);
    }

    #[test]
    fn fill_none_and_stroke_set_the_paints() {
        let s = only(r#"<svg viewBox="0 0 4 4"><line fill="none" stroke="red" x1="0" y1="0" x2="4" y2="4"/></svg>"#);
        assert_eq!(s.fill, None);
        assert_eq!(s.stroke, Some(1.));
    }

    #[test]
    fn stroke_none_draws_no_stroke_and_colours_are_ignored() {
        let s = only(r#"<svg viewBox="0 0 4 4"><path stroke="none" fill="red" d="M0 0 L4 0 L4 4 Z"/></svg>"#);
        assert_eq!(s.stroke, None);
        assert_eq!(s.fill, Some(FillRule::NonZero));
    }

    #[test]
    fn stroke_width_and_fill_rule_are_read_and_default_to_one_and_nonzero() {
        let s = only(
            r#"<svg viewBox="0 0 4 4"><path stroke="black" stroke-width="2.5" fill-rule="evenodd" d="M0 0 L4 0 L4 4 Z"/></svg>"#,
        );
        assert_eq!(s.stroke, Some(2.5));
        assert_eq!(s.fill, Some(FillRule::EvenOdd));
    }

    #[test]
    fn groups_and_the_root_pass_paints_down_to_their_shapes() {
        let svg = r#"<svg viewBox="0 0 4 4" fill-rule="evenodd">
            <g fill="none" stroke="black" stroke-width="3">
                <path d="M0 0 L4 0"/>
                <g fill="black"><path d="M0 0 L4 0 L4 4 Z"/></g>
            </g>
            <path d="M0 0 L1 1 L1 0 Z"/>
        </svg>"#;
        let shapes = icon(svg).shapes().to_vec();
        assert_eq!(shapes.len(), 3);
        assert_eq!((shapes[0].fill, shapes[0].stroke), (None, Some(3.)));
        assert_eq!(
            (shapes[1].fill, shapes[1].stroke),
            (Some(FillRule::EvenOdd), Some(3.)),
            "strokes are inherited too"
        );
        assert_eq!((shapes[2].fill, shapes[2].stroke), (Some(FillRule::EvenOdd), None));
    }

    #[test]
    fn a_transform_anywhere_makes_the_icon_unreadable() {
        assert!(Icon::from_svg(r#"<svg viewBox="0 0 4 4" transform="scale(2)"></svg>"#).is_none());
        assert!(
            Icon::from_svg(r#"<svg viewBox="0 0 4 4"><g><path transform="translate(1 1)" d="M0 0 L1 1"/></g></svg>"#)
                .is_none()
        );
        assert!(Icon::from_svg(r#"<svg viewBox="0 0 4 4"><defs transform="x"/></svg>"#).is_none());
    }

    #[test]
    fn path_data_that_does_not_parse_makes_the_icon_unreadable() {
        assert!(Icon::from_svg(r#"<svg viewBox="0 0 4 4"><path d="M0 0 X1 1"/></svg>"#).is_none());
    }

    #[test]
    fn other_elements_and_attributes_are_ignored() {
        let svg = r#"<?xml version="1.0"?>
            <!-- a comment with <path> in it -->
            <svg viewBox="0 0 4 4" id="x" class="y">
                <title>Not a shape</title>
                <defs><path d="M0 0 L1 1"/></defs>
                <desc>text</desc>
                <path id="p" d="M0 0 L4 0 L4 4 Z" data-x="1"/>
            </svg>"#;
        assert_eq!(icon(svg).shapes().len(), 1);
    }

    #[test]
    fn a_polygon_is_closed_and_a_polyline_is_not() {
        let polygon = only(r#"<svg viewBox="0 0 4 4"><polygon points="0,0 4,0 4,4"/></svg>"#);
        let polyline = only(r#"<svg viewBox="0 0 4 4"><polyline points="0,0 4,0 4,4"/></svg>"#);
        assert!(polygon.path.segments.contains(&Segment::Close));
        assert!(!polyline.path.segments.contains(&Segment::Close));
        assert_eq!(polyline.path.segments[0], Segment::Move(point(0., 0.)));
    }

    #[test]
    fn a_rasterized_icon_has_its_mask_fitted_and_centred() {
        let i = icon(r#"<svg viewBox="0 0 2 1"><rect width="2" height="1"/></svg>"#);
        let mask = i.rasterize(4, 4);
        assert_eq!(mask.len(), 16);
        assert_eq!(mask[0], 0, "the top row is above the icon");
        assert_eq!(mask[4 * 2 + 1], 255, "the centre row is solid");
        assert_eq!(mask[4 * 3], 0, "the bottom row is below it");
    }

    #[test]
    fn a_ring_drawn_twice_has_a_hole_only_with_evenodd() {
        let svg = |rule: &str| {
            format!(
                r#"<svg viewBox="0 0 4 4"><path fill-rule="{rule}" d="M0 0 L4 0 L4 4 L0 4 Z M1 1 L3 1 L3 3 L1 3 Z"/></svg>"#
            )
        };
        assert_eq!(icon(&svg("evenodd")).rasterize(4, 4)[5], 0);
        assert_eq!(icon(&svg("nonzero")).rasterize(4, 4)[5], 255);
    }

    #[test]
    fn an_icon_with_no_fit_room_gives_an_empty_mask() {
        let i = icon(r#"<svg viewBox="0 0 4 4"><rect width="4" height="4"/></svg>"#);
        assert!(i.rasterize(0, 0).is_empty());
    }
}
