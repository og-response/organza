//! The blocks as nodes, and the update of those that changed.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{Color, El, FONT_BOLD, FONT_SEMIBOLD, NodeId, Slot, Span, Ui, div, rich_text, span, text};
use organza_widgets::{CodeColors, Theme, highlight};

use crate::model::{Align, Block, Item, Look, Runs, Source};

/// A font of one width that the system comes with.
#[cfg(target_os = "macos")]
const MONO: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONO: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONO: &str = "DejaVu Sans Mono";

type LinkHandler = Rc<dyn Fn(&mut Ui, &str)>;
/// The addresses of a text's spans, by span. The handler of the text reads them.
type Links = Rc<RefCell<Vec<Option<Rc<str>>>>>;

/// The colours, fonts and sizes that Markdown is drawn with.
#[derive(Clone)]
pub struct MarkdownStyle {
    /// Text.
    pub text: Color,
    /// Quotes, list marks and the language of a code block.
    pub muted: Color,
    /// Links.
    pub link: Color,
    /// The fill behind code.
    pub code_bg: Color,
    /// The borders of code blocks and tables, rules, and the bar of a quote.
    pub border: Color,
    /// The fill of the copy button under the pointer.
    pub hover: Color,
    /// The colours of the parts of code.
    pub code: CodeColors,
    /// The font of code: Menlo on macOS, Consolas on Windows and DejaVu Sans
    /// Mono elsewhere. Set another one where that is not installed.
    pub mono: Rc<str>,
    /// The size of the text, in logical pixels. Headings are larger.
    pub size: f32,
    /// The height of a line of text, in logical pixels.
    pub line_height: f32,
    /// The label of the copy button on a code block, or None for no button.
    pub copy_label: Option<Rc<str>>,
    /// Called with the address of a link that was clicked. Without it, links do nothing.
    pub on_link: Option<LinkHandler>,
}

impl MarkdownStyle {
    /// The style that goes with `theme`.
    pub fn new(theme: &Theme) -> MarkdownStyle {
        let [r, g, b] = [theme.background.r, theme.background.g, theme.background.b];
        let dark = r + g + b < 1.5;
        MarkdownStyle {
            text: theme.text,
            muted: theme.muted,
            link: theme.focus,
            // Without borders code lies on a darker fill, which shows on the page and on a card.
            code_bg: if theme.has_borders { theme.surface } else { theme.pressed },
            border: theme.border,
            hover: theme.hover,
            code: if dark { CodeColors::dark() } else { CodeColors::light() },
            mono: MONO.into(),
            size: theme.text_size,
            line_height: (theme.text_size * 1.55).round(),
            copy_label: Some("Copy".into()),
            on_link: None,
        }
    }

    /// Calls `f` with the address of each link that is clicked. The address is
    /// as it is in the source: check it before you open it.
    pub fn on_link(mut self, f: impl Fn(&mut Ui, &str) + 'static) -> MarkdownStyle {
        self.on_link = Some(Rc::new(f));
        self
    }
}

/// `source` drawn as Markdown, for a text that does not change.
pub fn markdown(source: &str, style: &MarkdownStyle) -> El {
    MarkdownView::new(style.clone()).build(source)
}

/// A drawn top block: its model, its node, and what an update in place needs.
struct Drawn {
    block: Block,
    node: Slot,
    /// The text of a paragraph, a heading or a code block.
    text: Slot,
    links: Links,
    /// The code the copy button takes.
    code: Rc<RefCell<String>>,
}

/// Markdown whose source changes. Put [`MarkdownView::build`] in the page, and
/// give each new source to [`MarkdownView::set`].
pub struct MarkdownView {
    style: MarkdownStyle,
    root: Slot,
    source: Source,
    drawn: Vec<Drawn>,
}

impl MarkdownView {
    /// A view with nothing drawn yet.
    pub fn new(style: MarkdownStyle) -> MarkdownView {
        MarkdownView { style, root: Slot::default(), source: Source::default(), drawn: Vec::new() }
    }

    /// The element that shows `source`. Building again, after a virtual list
    /// removed the node, makes the view keep the new one.
    pub fn build(&mut self, source: &str) -> El {
        self.root = Slot::default();
        self.drawn.clear();
        let mut root = div().flex_col().w_full().min_w_0().selectable().slot(&self.root);
        root = root.gap(self.style.size * 0.75).text_size(self.style.size).line_height(self.style.line_height);
        root = root.text_color(self.style.text);
        self.source = Source::default();
        for block in self.source.set(source).1 {
            let (el, drawn) = self.draw(block);
            root = root.child(el);
            self.drawn.push(drawn);
        }
        root
    }

    /// Shows `source`. Blocks that stay the same are not touched. Does nothing
    /// when the element is not in the page.
    pub fn set(&mut self, ui: &mut Ui, source: &str) {
        let Some(root) = self.root.get().filter(|&id| ui.is_live(id)) else { return };
        let (kept, blocks) = self.source.set(source);
        let same = self.drawn[kept..].iter().zip(&blocks).take_while(|(d, b)| d.block == **b).count();
        let mut blocks = blocks.into_iter().skip(same).peekable();
        let mut at = kept + same;
        // The block that grows keeps its node, and so the selection in it.
        if let (Some(drawn), Some(block)) = (self.drawn.get_mut(at), blocks.peek())
            && self.style.change(ui, drawn, block)
        {
            blocks.next();
            at += 1;
        }
        for drawn in self.drawn.drain(at..) {
            if let Some(id) = drawn.node.get() {
                ui.remove(id);
            }
        }
        for block in blocks {
            let (el, drawn) = self.draw(block);
            ui.append(root, el);
            self.drawn.push(drawn);
        }
    }

    /// The node that holds the text, once it is in a page.
    pub fn node(&self) -> Option<NodeId> {
        self.root.get()
    }

    fn draw(&self, block: Block) -> (El, Drawn) {
        let drawn =
            Drawn { block, node: Slot::default(), text: Slot::default(), links: Links::default(), code: Rc::default() };
        (self.style.block(&drawn.block, Some(&drawn)).slot(&drawn.node), drawn)
    }
}

impl MarkdownStyle {
    /// Changes `drawn` to show `block`, if they are one kind of text. Returns whether it did.
    fn change(&self, ui: &mut Ui, drawn: &mut Drawn, block: &Block) -> bool {
        let Some(id) = drawn.text.get().filter(|&id| ui.is_live(id)) else { return false };
        match (&drawn.block, block) {
            (Block::Paragraph(_), Block::Paragraph(inlines)) => self.change_text(ui, id, drawn, inlines, false),
            (Block::Heading(a, _), Block::Heading(b, inlines)) if a == b => {
                self.change_text(ui, id, drawn, inlines, true);
            }
            (Block::Code { lang: a, .. }, Block::Code { lang: b, code }) if a == b => {
                drawn.code.replace(code.clone());
                ui.set_rich_text(id, highlight(b, code, &self.code));
            }
            _ => return false,
        }
        drawn.block = block.clone();
        true
    }

    fn change_text(&self, ui: &mut Ui, id: NodeId, drawn: &Drawn, inlines: &Runs, heading: bool) {
        drawn.links.replace(inlines.iter().map(|(_, look)| look.link.clone()).collect());
        ui.set_rich_text(id, self.spans(inlines, heading));
    }

    /// The element of `block`. A top block is `drawn`, and is updated later through it.
    fn block(&self, block: &Block, drawn: Option<&Drawn>) -> El {
        match block {
            Block::Paragraph(inlines) => self.paragraph(inlines, false, drawn),
            Block::Heading(level, inlines) => {
                let size = self.size * [1.6, 1.35, 1.15, 1., 1., 1.][usize::from(level - 1).min(5)];
                let el = self.paragraph(inlines, true, drawn).font_weight(FONT_BOLD);
                el.text_size(size).line_height((size * 1.35).round())
            }
            Block::Code { lang, code } => self.code_block(lang, code, drawn),
            Block::List { start, items } => self.list(*start, items),
            Block::Quote(blocks) => div()
                .flex()
                .gap(self.size * 0.75)
                .text_color(self.muted)
                .child(div().w(3.).flex_shrink_0().rounded(1.5).bg(self.border))
                .child(self.column(blocks)),
            Block::Table { aligns, rows } => self.table(aligns, rows),
            Block::Rule => div().h(1.).w_full().bg(self.border),
        }
    }

    fn column(&self, blocks: &[Block]) -> El {
        div().flex_col().flex_1().min_w_0().gap(self.size * 0.4).children(blocks.iter().map(|b| self.block(b, None)))
    }

    fn paragraph(&self, inlines: &Runs, heading: bool, drawn: Option<&Drawn>) -> El {
        let links = drawn.map_or_else(Links::default, |d| d.links.clone());
        links.replace(inlines.iter().map(|(_, look)| look.link.clone()).collect());
        let mut el = rich_text(self.spans(inlines, heading)).w_full();
        // A top text may get its first link later, so it always has the handler.
        if let Some(open) = self.on_link.clone()
            && (drawn.is_some() || inlines.iter().any(|(_, look)| look.link.is_some()))
        {
            el = el.on_span_click(move |ui, _, k| {
                let link = links.borrow().get(k).cloned().flatten();
                if let Some(link) = link {
                    open(ui, &link);
                }
            });
        }
        if let Some(d) = drawn { el.slot(&d.text) } else { el }
    }

    /// One span for each run, so that their indices agree.
    fn spans(&self, inlines: &Runs, heading: bool) -> Vec<Span> {
        let one = |(text, i): (&str, &Look)| {
            let mut s = span(text);
            if i.bold && !heading {
                s = s.font_weight(FONT_BOLD);
            }
            if i.italic {
                s = s.italic();
            }
            if i.strike {
                s = s.line_through();
            }
            if i.code {
                s = s.font_family(&self.mono).bg(self.code_bg);
            }
            if i.link.is_some() {
                s = s.text_color(self.link).underline();
                if self.on_link.is_some() {
                    s = s.link();
                }
            }
            s
        };
        inlines.iter().map(one).collect()
    }

    fn code_block(&self, lang: &str, code: &str, drawn: Option<&Drawn>) -> El {
        let source = drawn.map_or_else(Rc::default, |d| d.code.clone());
        source.replace(code.to_string());
        let small = self.size * 0.8;
        let mut bar = div().flex().items_center().justify_between().px(12.).pt(6.).text_size(small);
        bar = bar.text_color(self.muted).unselectable().child(text(lang));
        if let Some(label) = &self.copy_label {
            let button = div().px(6.).py(2.).rounded(4.).hover_bg(self.hover).child(text(&**label));
            bar = bar.child(button.on_click(move |ui, _| {
                let code = source.borrow().clone();
                ui.copy_text(&code);
            }));
        }
        let size = self.size * 0.87;
        // It does not shrink, so it is as wide as its longest line and breaks only where the code does.
        let mut body = rich_text(highlight(lang, code, &self.code)).font_family(&self.mono);
        body = body.text_size(size).line_height((size * 1.55).round()).flex_shrink_0();
        if let Some(d) = drawn {
            body = body.slot(&d.text);
        }
        let frame = div().flex_col().w_full().min_w_0().rounded(8.).bg(self.code_bg).border(1.);
        frame
            .border_color(self.border)
            .child(bar)
            .child(div().flex().w_full().min_w_0().overflow_x_scroll().px(12.).pt(4.).pb(10.).child(body))
    }

    fn list(&self, start: Option<u64>, items: &[Item]) -> El {
        let last = start.map_or(0, |s| s.saturating_add(items.len() as u64));
        let mark_w = if start.is_some() { self.size * (0.7 * last.to_string().len() as f32 + 0.6) } else { self.size };
        let rows = items.iter().enumerate().map(|(k, item)| {
            let mark = match (item.task, start) {
                (Some(true), _) => "☑".to_string(),
                (Some(false), _) => "☐".to_string(),
                (None, Some(s)) => format!("{}.", s.saturating_add(k as u64)),
                (None, None) => "•".to_string(),
            };
            div()
                .flex()
                .gap(self.size * 0.5)
                .child(text(mark).text_color(self.muted).whitespace_nowrap().w(mark_w).flex_shrink_0().text_right())
                .child(self.column(&item.blocks))
        });
        div().flex_col().w_full().min_w_0().gap(self.size * 0.3).children(rows)
    }

    fn table(&self, aligns: &[Align], rows: &[Vec<Runs>]) -> El {
        let cells = |k: usize, row: &[Runs]| {
            let mut line = div().flex().w_full();
            if k > 0 {
                line = line.style(|s| s.border.top = organza::style::LengthPercentage::Length(1.));
                line = line.border_color(self.border);
            }
            line.children(row.iter().enumerate().map(|(c, cell)| {
                let mut el = self.paragraph(cell, k == 0, None);
                if k == 0 {
                    el = el.font_weight(FONT_SEMIBOLD);
                }
                el = match aligns.get(c) {
                    Some(Align::Center) => el.text_center(),
                    Some(Align::Right) => el.text_right(),
                    _ => el,
                };
                div().flex_1().min_w_0().px(10.).py(6.).child(el)
            }))
        };
        let lines = rows.iter().enumerate().map(|(k, row)| cells(k, row));
        div().flex_col().w_full().min_w_0().rounded(8.).border(1.).border_color(self.border).children(lines)
    }
}
