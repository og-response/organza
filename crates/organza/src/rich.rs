//! Rich text: one text leaf whose spans set their own font, colour, background
//! and rules. The spans are joined into the text, shaped one font at a time,
//! and drawn with the styles each span sets.

use std::rc::Rc;

use crate::color::Color;
use crate::el::{El, div};
use crate::text::{
    FontId, FontSpec, LineSpan, ShapeCache, ShapedGlyph, ShapedRun, TextBackend, TextStyle, letter_spaced,
};

/// A string with its own styles, for [`rich_text`] and [`crate::Ui::set_rich_text`].
/// A span sets only what it names. Anything else comes from the text's style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    text: String,
    weight: Option<u16>,
    italic: bool,
    family: Option<Rc<str>>,
    tabular: bool,
    color: Option<Color>,
    bg: Option<Color>,
    underline: bool,
    line_through: bool,
    link: bool,
}

/// A span with no style of its own: the text's style applies to it.
pub fn span(s: impl Into<String>) -> Span {
    Span { text: s.into(), ..Span::default() }
}

impl From<&str> for Span {
    fn from(s: &str) -> Span {
        span(s)
    }
}

impl From<String> for Span {
    fn from(s: String) -> Span {
        span(s)
    }
}

impl Span {
    /// Sets the weight of the span's font on the CSS scale: 700 is bold.
    pub fn font_weight(mut self, weight: u16) -> Span {
        self.weight = Some(weight);
        self
    }

    /// Uses the italic face of the font.
    pub fn italic(mut self) -> Span {
        self.italic = true;
        self
    }

    /// Uses the font family with this name.
    pub fn font_family(mut self, family: &str) -> Span {
        self.family = Some(family.into());
        self
    }

    /// Uses tabular figures: every digit has the same advance.
    pub fn tabular_numbers(mut self) -> Span {
        self.tabular = true;
        self
    }

    /// Sets the colour of the span's glyphs.
    pub fn text_color(mut self, c: Color) -> Span {
        self.color = Some(c);
        self
    }

    /// Fills the span's glyphs with a background, one rectangle for each line.
    pub fn bg(mut self, c: Color) -> Span {
        self.bg = Some(c);
        self
    }

    /// Puts a rule under the span, in its colour.
    pub fn underline(mut self) -> Span {
        self.underline = true;
        self
    }

    /// Puts a rule through the span, in its colour.
    pub fn line_through(mut self) -> Span {
        self.line_through = true;
        self
    }

    /// Makes the span clickable: a click on it calls the text's
    /// [`crate::El::on_span_click`] handler. It changes no style of the span.
    pub fn link(mut self) -> Span {
        self.link = true;
        self
    }
}

/// A paragraph of spans, one text leaf. Its text is the spans joined in order.
/// It wraps, aligns and obeys the line limit like [`crate::text()`]. Each font's
/// run is shaped on its own, and the runs follow each other left to right, so
/// right-to-left text should not change its font in the middle of a sentence.
/// The line height and the baseline come from the element's own font.
pub fn rich_text<I, S>(spans: I) -> El
where
    I: IntoIterator<Item = S>,
    S: Into<Span>,
{
    let spans: Box<[Span]> = spans.into_iter().map(Into::into).collect();
    let mut el = div();
    el.0.text = Some(joined(&spans));
    el.0.rich = Some(spans);
    el
}

/// The text of the spans joined in order.
pub(crate) fn joined(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// A span as a text node holds it: where its bytes end, its font and the
/// styles it sets. A colour of `None` is the text's colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StyledSpan {
    /// The byte offset one past the span's last byte in the text.
    pub end: u32,
    pub font: FontId,
    pub color: Option<Color>,
    pub bg: Option<Color>,
    pub underline: bool,
    pub line_through: bool,
    pub link: bool,
}

/// Resolves `spans` against the text's style and its font. A text whose spans
/// set nothing keeps no spans at all, so it is drawn as a plain text.
pub(crate) fn resolve_spans(
    spans: &[Span],
    base: &TextStyle,
    base_font: FontId,
    backend: &mut dyn TextBackend,
) -> Box<[StyledSpan]> {
    let mut end = 0usize;
    let mut out = Vec::with_capacity(spans.len());
    for s in spans {
        end += s.text.len();
        let font = font_of(s, &base.font, base_font, backend);
        out.push(StyledSpan {
            end: end as u32,
            font,
            color: s.color,
            bg: s.bg,
            underline: s.underline,
            line_through: s.line_through,
            link: s.link,
        });
    }
    let sets_nothing = |s: &StyledSpan| {
        s.font == base_font && s.color.is_none() && s.bg.is_none() && !s.underline && !s.line_through && !s.link
    };
    if out.iter().all(sets_nothing) { Box::default() } else { out.into_boxed_slice() }
}

fn font_of(s: &Span, base: &FontSpec, base_font: FontId, backend: &mut dyn TextBackend) -> FontId {
    if s.weight.is_none() && !s.italic && s.family.is_none() && !s.tabular {
        return base_font;
    }
    let spec = FontSpec {
        family: s.family.clone().or_else(|| base.family.clone()),
        weight: s.weight.unwrap_or(base.weight),
        italic: base.italic || s.italic,
        tabular: base.tabular || s.tabular,
        ligatures: base.ligatures,
    };
    backend.font(&spec)
}

/// The text's run: plain when it has no spans, otherwise the spans composed. The
/// letter spacing of `style` is in it.
pub(crate) fn shape_text(
    font: FontId,
    style: &TextStyle,
    text: &str,
    spans: &[StyledSpan],
    backend: &mut dyn TextBackend,
    shapes: &mut ShapeCache,
    frame: u64,
) -> Rc<ShapedRun> {
    let run = if spans.is_empty() {
        shapes.shape(backend, font, style.size, text, frame)
    } else {
        compose(spans, text, font, style.size, backend, shapes, frame)
    };
    if style.letter_spacing == 0. { run } else { Rc::new(letter_spaced(&run, text, style.letter_spacing)) }
}

/// The byte ranges of neighbouring spans with one font, each with its font.
fn pieces(spans: &[StyledSpan]) -> impl Iterator<Item = (FontId, usize, usize)> + '_ {
    let mut rest = spans.iter().peekable();
    let mut from = 0usize;
    std::iter::from_fn(move || {
        // Spans that hold no text are skipped.
        let first = rest.find(|s| s.end as usize > from)?;
        let (font, start) = (first.font, from);
        from = first.end as usize;
        while let Some(s) = rest.next_if(|s| s.font == font || s.end as usize <= from) {
            from = from.max(s.end as usize);
        }
        Some((font, start, from))
    })
}

/// The run of a rich text: each piece shaped on its own, and the pieces one
/// after the other from the left. A text in the element's own font alone is
/// shaped as one plain text. The metrics are the element's font's.
fn compose(
    spans: &[StyledSpan],
    text: &str,
    base: FontId,
    size: f32,
    backend: &mut dyn TextBackend,
    shapes: &mut ShapeCache,
    frame: u64,
) -> Rc<ShapedRun> {
    let mut parts = pieces(spans);
    if let (Some((font, _, _)), None) = (parts.next(), parts.next())
        && font == base
    {
        return shapes.shape(backend, base, size, text, frame);
    }
    let mut composed = shapes.take_composed();
    let out = Rc::get_mut(&mut composed).expect("a kept composed run is held by nothing else");
    out.glyphs.clear();
    let mut width = 0f32;
    let mut metrics = None;
    for (font, from, to) in pieces(spans) {
        let run = shapes.shape(backend, font, size, &text[from..to], frame);
        out.glyphs.extend(run.glyphs.iter().map(|g| ShapedGlyph {
            x: g.x + width,
            cluster: g.cluster + from as u32,
            ..*g
        }));
        width += run.width;
        if font == base {
            metrics.get_or_insert(run.metrics);
        }
    }
    out.width = width;
    out.metrics = metrics.unwrap_or_else(|| shapes.shape(backend, base, size, "", frame).metrics);
    composed
}

/// The index of the span that holds the byte `cluster`. `spans` must not be empty.
pub(crate) fn span_at(spans: &[StyledSpan], cluster: u32) -> usize {
    spans.partition_point(|s| s.end <= cluster).min(spans.len() - 1)
}

/// Calls `f(span, from, to)` for each part of `line` that one span holds:
/// `from..to` are glyph indices. A text with no spans is one part, with no span.
pub(crate) fn for_each_part(
    run: &ShapedRun,
    line: &LineSpan,
    spans: &[StyledSpan],
    mut f: impl FnMut(Option<&StyledSpan>, usize, usize),
) {
    for_each_indexed_part(run, line, spans, |k, from, to| f(k.map(|k| &spans[k]), from, to));
}

/// [`for_each_part`] with the index of the span in `spans` in place of the span.
fn for_each_indexed_part(
    run: &ShapedRun,
    line: &LineSpan,
    spans: &[StyledSpan],
    mut f: impl FnMut(Option<usize>, usize, usize),
) {
    let (start, end) = (line.start as usize, line.end as usize);
    if spans.is_empty() {
        if start < end {
            f(None, start, end);
        }
        return;
    }
    let mut from = start;
    while from < end {
        let k = span_at(spans, run.glyphs[from].cluster);
        let mut to = from + 1;
        while to < end && span_at(spans, run.glyphs[to].cluster) == k {
            to += 1;
        }
        f(Some(k), from, to);
        from = to;
    }
}

/// Which rule a span may put on its line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    Underline,
    LineThrough,
}

/// Adds the part `a..b` in colour `c` to the rule being built. It joins the
/// pending part when that one ends where this one starts and has the same colour.
fn extend_rule(
    pending: &mut Option<(f32, f32, Color)>,
    (a, b, c): (f32, f32, Color),
    f: &mut impl FnMut(f32, f32, Color),
) {
    match *pending {
        Some((pa, pb, pc)) if pc == c && pb == a => *pending = Some((pa, b, pc)),
        Some((pa, pb, pc)) => {
            f(pa, pb, pc);
            *pending = Some((a, b, c));
        }
        None => *pending = Some((a, b, c)),
    }
}

/// Calls `f(from, to, colour)` for each rule of `line`, in logical pixels from
/// the line's left. Each span's part ends at its own last glyph. An underlined
/// or struck text also covers the ellipsis of a cut line, in its own colour.
/// Neighbouring parts with one colour make one call.
pub(crate) fn rule_pieces(
    run: &ShapedRun,
    line: &LineSpan,
    spans: &[StyledSpan],
    style: &TextStyle,
    rule: Rule,
    mut f: impl FnMut(f32, f32, Color),
) {
    let on_style = match rule {
        Rule::Underline => style.underline,
        Rule::LineThrough => style.line_through,
    };
    let x_at = |i: usize| if i < run.glyphs.len() { run.glyphs[i].x } else { run.width };
    let mut pending = None;
    for_each_part(run, line, spans, |span, from, to| {
        let on_span = span.is_some_and(|s| match rule {
            Rule::Underline => s.underline,
            Rule::LineThrough => s.line_through,
        });
        if !(on_style || on_span) {
            return;
        }
        let a = if from == line.start as usize { 0. } else { x_at(from) - line.x0 };
        let b = if spans.is_empty() { line.width } else { x_at(to) - line.x0 };
        let c = span.and_then(|s| s.color).unwrap_or(style.color);
        extend_rule(&mut pending, (a, b, c), &mut f);
    });
    let visible_end = x_at(line.end as usize) - line.x0;
    // A plain text's rule already spans the line, unless the line holds only the ellipsis.
    if on_style && (!spans.is_empty() || line.start == line.end) && line.width > visible_end {
        extend_rule(&mut pending, (visible_end, line.width, style.color), &mut f);
    }
    if let Some(part) = pending {
        f(part.0, part.1, part.2);
    }
}

/// Calls `f(from, to, colour)` for the background of the spans that hold
/// glyphs on `line`, in logical pixels from the line's left. Spans of one
/// colour that touch have one, so no seam shows between them. A background stops
/// at the last glyph, so the spaces that hang at the end of a line are not covered.
pub(crate) fn bg_pieces(run: &ShapedRun, line: &LineSpan, spans: &[StyledSpan], mut f: impl FnMut(f32, f32, Color)) {
    let mut open: Option<(f32, f32, Color)> = None;
    for_each_part(run, line, spans, |span, from, to| {
        let Some(color) = span.and_then(|s| s.bg) else { return };
        let (a, b) = part_extent(run, line, from, to);
        match &mut open {
            Some((_, end, c)) if *c == color && (a - *end).abs() < 0.01 => *end = b,
            _ => {
                if let Some((a, b, c)) = open.replace((a, b, color)) {
                    f(a, b, c);
                }
            }
        }
    });
    if let Some((a, b, c)) = open {
        f(a, b, c);
    }
}

/// Where the glyphs `from..to` of `line` start and end, in logical pixels from the line's left.
fn part_extent(run: &ShapedRun, line: &LineSpan, from: usize, to: usize) -> (f32, f32) {
    let x_at = |i: usize| if i < run.glyphs.len() { run.glyphs[i].x } else { run.width };
    let a = if from == line.start as usize { 0. } else { x_at(from) - line.x0 };
    (a, x_at(to) - line.x0)
}

/// The index of the link span that holds `x` on `line`, in logical pixels from
/// the line's left. A link covers the same pieces as its background would, so a
/// click lands where a background is drawn.
pub(crate) fn link_at(run: &ShapedRun, line: &LineSpan, spans: &[StyledSpan], x: f32) -> Option<usize> {
    let mut found = None;
    for_each_indexed_part(run, line, spans, |k, from, to| {
        if let Some(k) = k.filter(|&k| spans[k].link) {
            let (a, b) = part_extent(run, line, from, to);
            if a <= x && x < b {
                found = Some(k);
            }
        }
    });
    found
}

/// The runs `spans` shape to, as the pieces of one font each: a text with no
/// spans is one piece in `base`.
fn run_pieces(spans: &[StyledSpan], base: FontId, len: usize) -> impl Iterator<Item = (FontId, usize, usize)> + '_ {
    let plain = (spans.is_empty() && len > 0).then_some((base, 0, len));
    plain.into_iter().chain(pieces(spans))
}

/// Whether two span lists over one text of `len` bytes shape to the same run:
/// the same pieces in the same fonts. Then the run and the lines of the text
/// stay as they are, and only the paint of the spans changes.
pub(crate) fn same_run(old: &[StyledSpan], new: &[StyledSpan], base: FontId, len: usize) -> bool {
    run_pieces(old, base, len).eq(run_pieces(new, base, len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Rng;

    /// The pieces as they were found into a list before they became an iterator.
    fn pieces_in_a_list(spans: &[StyledSpan]) -> Vec<(FontId, usize, usize)> {
        let mut out: Vec<(FontId, usize, usize)> = Vec::new();
        let mut from = 0usize;
        for s in spans {
            let to = s.end as usize;
            if to > from {
                match out.last_mut() {
                    Some(last) if last.0 == s.font => last.2 = to,
                    _ => out.push((s.font, from, to)),
                }
                from = to;
            }
        }
        out
    }

    #[test]
    fn the_pieces_of_random_spans_are_those_of_the_list() {
        let mut rng = Rng(19);
        for _ in 0..2000 {
            let mut end = 0;
            let spans: Vec<StyledSpan> = (0..rng.below(7))
                .map(|_| {
                    end += rng.below(3) as u32;
                    StyledSpan {
                        end,
                        font: FontId(rng.below(3) as u32),
                        color: None,
                        bg: None,
                        underline: false,
                        line_through: false,
                        link: false,
                    }
                })
                .collect();
            assert_eq!(pieces(&spans).collect::<Vec<_>>(), pieces_in_a_list(&spans), "{spans:?}");
        }
    }
}
