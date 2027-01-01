//! The box in which the user writes to an assistant.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    Canvas, Color, Corners, Cursor, El, FONT_MEDIUM, Files, Fit, ImageId, Lasting, Local, Point, Rect, Role, Slot, Ui,
    View, canvas, div, img, point, rgb, text,
};

use crate::callback::Callback;
use crate::show::Lamps;
use crate::theme::DISABLED;
use crate::{Theme, Value};

/// The side of the button that sends.
const BUTTON: f32 = 34.;
/// The height of what is attached, and the side of its picture.
const CHIP: f32 = 44.;
const PICTURE: f32 = 32.;
/// The most width of the words on it.
const NAME: f32 = 160.;
/// The size of the second line, as a share of the theme's.
const SMALL: f32 = 0.8;
/// The most lines that show before the text scrolls.
const LINES: f32 = 8.;
/// The two lights that run round the box, half a round apart, and what each draws behind it: how far behind the first one
/// it is, which of the colours it has and how strong it is.
const LIGHTS: [(f32, usize, f32); 10] = [
    (0., 1, 0.9),
    (0.03, 1, 0.7),
    (0.06, 0, 0.7),
    (0.09, 0, 0.55),
    (0.12, 0, 0.35),
    (0.5, 2, 0.9),
    (0.53, 2, 0.7),
    (0.56, 1, 0.7),
    (0.59, 1, 0.5),
    (0.62, 1, 0.3),
];
/// The colours of a `voice_bead`, the first a little lighter: a thin line of it is to be seen on a dark ground.
const COLORS: [Color; 3] = [rgb(0x7c4dff), rgb(0xe0349a), rgb(0xff7a3d)];
/// How long the arrow takes to become a square, and what is attached to come.
const TURN: Duration = Duration::from_millis(180);

/// A file, a picture or another thing that goes with the words of a [`PromptBox`].
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    /// The app's number for it.
    pub key: u64,
    /// Its name.
    pub name: String,
    /// A few words under the name, such as its size.
    pub note: String,
    /// A small picture of it.
    pub picture: Option<ImageId>,
}

impl Attachment {
    /// An attachment with the app's number and its name, such as that of a file.
    pub fn new(key: u64, name: impl Into<String>) -> Attachment {
        Attachment { key, name: name.into(), note: String::new(), picture: None }
    }

    /// A few words under the name, such as "1.2 MB".
    pub fn note(mut self, words: impl Into<String>) -> Attachment {
        self.note = words.into();
        self
    }

    /// A small picture of it, before the name.
    pub fn picture(mut self, picture: ImageId) -> Attachment {
        self.picture = Some(picture);
        self
    }
}

/// What the user sent with a [`PromptBox`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prompt {
    /// The words, without the space around them.
    pub words: String,
    /// What was attached, in the order in which it came.
    pub attachments: Vec<Attachment>,
}

/// The words of a [`PromptBox`], for an app in another language.
#[derive(Clone, Debug, PartialEq)]
pub struct PromptOptions {
    /// What stands in the empty box, and what a screen reader calls it.
    pub placeholder: String,
    /// The name of the button that sends.
    pub send: String,
    /// The name of the same button while the assistant works.
    pub stop: String,
    /// The name of the button that takes something away. The name of that follows it.
    pub remove: String,
}

impl Default for PromptOptions {
    fn default() -> PromptOptions {
        PromptOptions {
            placeholder: "Ask anything".to_string(),
            send: "Send".to_string(),
            stop: "Stop".to_string(),
            remove: "Remove".to_string(),
        }
    }
}

/// What the look of the box follows from, beside its words.
#[derive(Default)]
struct Look {
    attachments: Vec<Attachment>,
    has_words: bool,
    is_busy: bool,
}

impl Look {
    fn can_send(&self) -> bool {
        self.has_words || !self.attachments.is_empty()
    }
}

/// What the app does with files that are dropped on the box.
type OnFiles = Callback<(PromptBox, Vec<PathBuf>)>;
/// Makes what the app has in the lower row.
type Tools = Rc<dyn Fn(&PromptBox) -> El>;

struct State {
    theme: Theme,
    options: PromptOptions,
    words: RefCell<String>,
    input: Slot,
    root: Slot,
    busy: Value<bool>,
    /// Whether the border shows that the box is used.
    is_used: Cell<bool>,
    tools: RefCell<Option<Tools>>,
    colors: Cell<[Color; 3]>,
    on_send: Callback<(PromptBox, Prompt)>,
    on_stop: RefCell<Option<Callback<PromptBox>>>,
    on_files: RefCell<Option<OnFiles>>,
}

/// The box to write to an assistant in. Make it with [`Theme::prompt_box`], put its [`PromptBox::el`] on the page and keep
/// it, as in the state of a view: a clone is the same box.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Attachment, Theme};
///
/// let ask = Theme::light().prompt_box("Ask anything", |ui, ask, prompt| {
///     println!("{}", prompt.words);
///     ask.set_busy(ui, true);
/// });
/// let page = div().size_full().flex_col().child(ask.el());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// ask.attach(&mut ui, Attachment::new(1, "report.pdf").note("1.2 MB"));
/// ```
#[derive(Clone)]
pub struct PromptBox {
    state: Rc<State>,
    view: View<Look>,
}

impl Theme {
    /// A box for what the user asks an assistant: a text that grows with its lines, what is attached above it, and below it
    /// a button that sends. Enter sends too, Shift-Enter starts a line, and Tab goes on to the buttons. `on_send` gets the box, the words and what was
    /// attached, and the box is empty then. While the assistant works, tell it with [`PromptBox::set_busy`]: a light runs round the
    /// border, and the button stops the work. See [`PromptBox`].
    pub fn prompt_box(
        &self,
        placeholder: &str,
        on_send: impl FnMut(&mut Ui, &PromptBox, Prompt) + 'static,
    ) -> PromptBox {
        self.prompt_box_with(PromptOptions { placeholder: placeholder.to_string(), ..Default::default() }, on_send)
    }

    /// The same with other words, for an app in another language.
    pub fn prompt_box_with(
        &self,
        options: PromptOptions,
        mut on_send: impl FnMut(&mut Ui, &PromptBox, Prompt) + 'static,
    ) -> PromptBox {
        let state = Rc::new(State {
            theme: self.clone(),
            options,
            words: RefCell::default(),
            input: Slot::default(),
            root: Slot::default(),
            busy: Value::new(false),
            is_used: Cell::new(false),
            tools: RefCell::default(),
            colors: Cell::new(COLORS),
            on_send: Callback::new(move |ui, (ask, prompt): (PromptBox, Prompt)| on_send(ui, &ask, prompt)),
            on_stop: RefCell::default(),
            on_files: RefCell::default(),
        });
        let drawn = state.clone();
        PromptBox { state, view: View::new(Look::default(), move |look, view| drawn.draw(look, view)) }
    }
}

impl PromptBox {
    /// Calls `f` with the box when the user presses the button while the assistant works. Say [`PromptBox::set_busy`]
    /// when it has stopped.
    pub fn on_stop(self, mut f: impl FnMut(&mut Ui, &PromptBox) + 'static) -> PromptBox {
        *self.state.on_stop.borrow_mut() = Some(Callback::new(move |ui, ask: PromptBox| f(ui, &ask)));
        self
    }

    /// Calls `f` with the box and the files that the user drops on it, for the app to [`PromptBox::attach`].
    pub fn on_files(self, mut f: impl FnMut(&mut Ui, &PromptBox, Vec<PathBuf>) + 'static) -> PromptBox {
        *self.state.on_files.borrow_mut() =
            Some(Callback::new(move |ui, (ask, files): (PromptBox, Vec<PathBuf>)| f(ui, &ask, files)));
        self
    }

    /// Puts what `tools` gives before the button in the lower row, such as a button that attaches a file and a choice of
    /// the model. `tools` gets the box. It is called each time the box is drawn, so keep what the user chose in a [`Value`].
    pub fn tools(self, tools: impl Fn(&PromptBox) -> El + 'static) -> PromptBox {
        *self.state.tools.borrow_mut() = Some(Rc::new(tools));
        self
    }

    /// Other colours for the light that runs round the box while the assistant works. They are those of
    /// [`Theme::voice_bead`] otherwise.
    pub fn colors(self, colors: [Color; 3]) -> PromptBox {
        self.state.colors.set(colors);
        self
    }

    /// The box for the page, as wide as its parent. It has one place there.
    pub fn el(&self) -> El {
        let (state, theme) = (&self.state, &self.state.theme);
        let shared = Local::of(state);
        let colors = state.colors.get();
        let lights = LIGHTS.map(|(behind, color, share)| (behind, colors[color].opacity(share))).to_vec();
        let lamps = Lamps { lights, on_card: 0.16, around: 0.16 };
        let el = theme
            .busy_card_lit(self.view.el(), state.busy.clone(), lamps)
            .local(&shared)
            .slot(&state.root)
            .role(Role::Group)
            .transition(Duration::from_millis(120));
        if state.on_files.borrow().is_none() {
            return el;
        }
        let (over, ask) = (shared, self.clone());
        el.on_drop_over(move |ui, _, is_over| over.get().edge(ui, is_over)).on_drop(move |ui, _, files: &Files, _| {
            let state = &ask.state;
            state.edge(ui, false);
            if let Some(on_files) = &*state.on_files.borrow() {
                on_files.call(ui, (ask.clone(), files.0.clone()));
            }
            state.write(ui);
        })
    }

    /// Shows whether the assistant works.
    pub fn set_busy(&self, ui: &mut Ui, is_busy: bool) {
        if self.is_busy() != is_busy {
            self.state.busy.set(ui, is_busy);
            self.state.edge(ui, self.state.is_used.get());
            self.view.update(ui, |look| look.is_busy = is_busy);
        }
    }

    /// Whether the assistant works, as the app said last.
    pub fn is_busy(&self) -> bool {
        self.state.busy.get()
    }

    /// Attaches something, or shows it anew when something with its key is there already.
    pub fn attach(&self, ui: &mut Ui, attachment: Attachment) {
        self.view.update(ui, |look| match look.attachments.iter_mut().find(|had| had.key == attachment.key) {
            Some(had) => *had = attachment,
            None => look.attachments.push(attachment),
        });
    }

    /// Takes away what has this key.
    pub fn detach(&self, ui: &mut Ui, key: u64) {
        self.view.update(ui, |look| look.attachments.retain(|had| had.key != key));
    }

    /// What is attached now.
    pub fn attachments(&self) -> Vec<Attachment> {
        self.view.read(|look| look.attachments.clone())
    }

    /// The words in the box now.
    pub fn words(&self) -> String {
        self.state.words.borrow().clone()
    }

    /// Puts other words into the box, such as one of a few questions that the app proposes.
    pub fn set_words(&self, ui: &mut Ui, words: &str) {
        self.state.set_words(ui, &self.view, words);
    }

    /// Gives the box the focus.
    pub fn focus(&self, ui: &mut Ui) {
        self.state.write(ui);
    }
}

impl State {
    /// The handle that the app has.
    fn handle(self: &Rc<Self>, view: &View<Look>) -> PromptBox {
        PromptBox { state: self.clone(), view: view.clone() }
    }

    /// Has the user write on.
    fn write(&self, ui: &mut Ui) {
        if let Some(input) = self.input.get() {
            ui.focus(input);
        }
    }

    /// Shows in the border whether the box is the one that is used. While the light runs there it has the border alone.
    fn edge(&self, ui: &mut Ui, is_used: bool) {
        self.is_used.set(is_used);
        if let Some(root) = self.root.get() {
            let color = if is_used && !self.busy.get() { self.theme.focus } else { self.theme.edge() };
            ui.set_paint(root, |p| p.bg = color);
        }
    }

    fn set_words(&self, ui: &mut Ui, view: &View<Look>, words: &str) {
        self.words.replace(words.to_string());
        if let Some(input) = self.input.get() {
            ui.set_input_text(input, words);
        }
        self.note_words(ui, view);
    }

    /// Draws the box again when it has words now and had none, or the other way round.
    fn note_words(&self, ui: &mut Ui, view: &View<Look>) {
        let has_words = !self.words.borrow().trim().is_empty();
        if view.read(|look| look.has_words) != has_words {
            view.update(ui, |look| look.has_words = has_words);
        }
    }

    /// Sends what is in the box, unless that is nothing or the assistant works.
    fn send(self: &Rc<Self>, ui: &mut Ui, view: &View<Look>) {
        if !view.read(|look| look.can_send() && !look.is_busy) {
            return;
        }
        let words = self.words.borrow().trim().to_string();
        let attachments = view.update(ui, |look| std::mem::take(&mut look.attachments));
        self.set_words(ui, view, "");
        self.write(ui);
        self.on_send.call(ui, (self.handle(view), Prompt { words, attachments }));
    }

    fn draw(self: &Rc<Self>, look: &Look, view: &View<Look>) -> El {
        let theme = &self.theme;
        let chips = look.attachments.iter().map(|attachment| self.chip(attachment, view));
        let chips = (!look.attachments.is_empty())
            .then(|| div().key("attached").role(Role::List).flex_row().flex_wrap().gap(8.).pb(2.).children(chips));
        let (typed, sent, edge) = (self.clone(), self.clone(), self.clone());
        let (typed_view, sent_view) = (view.clone(), view.clone());
        // The box has the fill and the border.
        let input = theme
            .text_area(&self.words.borrow())
            .key("words")
            .border(0.)
            .bg(Color::TRANSPARENT)
            .px(2.)
            .py(2.)
            .min_w_0()
            .style(|s| s.size.width = Dimension::Auto)
            .min_h(theme.line())
            .max_h(theme.line() * LINES)
            .enter_submits()
            .slot(&self.input)
            .placeholder(&self.options.placeholder)
            .access_label(&*self.options.placeholder)
            .on_change(move |ui, id| {
                typed.words.replace(ui.input_text(id).unwrap_or_default().to_string());
                typed.note_words(ui, &typed_view);
            })
            // A field of several lines has Tab for itself, and this one lets go of it: nobody indents a question.
            .on_key(|ui, _, key| {
                let is_tab = key.name == "tab" && key.modifiers() == Default::default();
                if is_tab {
                    ui.focus_next();
                }
                is_tab
            })
            .on_submit(move |ui, _| sent.send(ui, &sent_view))
            .on_focus_visible(move |ui, _, is_used| edge.edge(ui, is_used));
        let tools = self.tools.borrow().clone();
        let tools = div()
            .flex_row()
            .flex_wrap()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(8.)
            .children(tools.map(|t| t(&self.handle(view))));
        let row = div().key("row").flex_row().items_end().gap(8.).child(tools).child(self.button(look, view));
        div().flex_col().min_w_0().gap(10.).children(chips).child(input).child(row)
    }

    /// The button that sends, and that stops the assistant while it works.
    fn button(self: &Rc<Self>, look: &Look, view: &View<Look>) -> El {
        let theme = &self.theme;
        let (state, pressed, busy) = (self.clone(), view.clone(), look.is_busy);
        let sign = |shows: bool, draw: fn(&mut Canvas, Color)| {
            let ink = theme.main().1;
            canvas(move |c: &mut Canvas| draw(c, ink))
                .absolute()
                .top(0.)
                .left(0.)
                .size_full()
                .opacity(if shows { 1. } else { 0. })
                .scale(if shows { 1. } else { 0.4 })
                .transition(TURN)
        };
        div()
            .role(Role::Button)
            .access_label(if busy { &*self.options.stop } else { &*self.options.send })
            .focusable()
            .disabled(!busy && !look.can_send())
            .disabled_opacity(DISABLED * 0.7)
            .cursor(Cursor::Pointer)
            .relative()
            .flex_shrink_0()
            .size(BUTTON)
            .rounded_full()
            .bg(theme.main().0)
            .hover_bg(theme.main().0.opacity(0.85))
            .active_scale(0.92)
            .focus_ring(theme.focus, 2., 2.)
            .transition(TURN)
            .child(sign(!busy, arrow))
            .child(sign(busy, square))
            .on_click(move |ui, _| {
                if !pressed.read(|look| look.is_busy) {
                    return state.send(ui, &pressed);
                }
                if let Some(on_stop) = &*state.on_stop.borrow() {
                    on_stop.call(ui, state.handle(&pressed));
                }
            })
    }

    /// Something that is attached: its picture, its name and a button that takes it away.
    fn chip(self: &Rc<Self>, attachment: &Attachment, view: &View<Look>) -> El {
        let theme = &self.theme;
        let Attachment { key, name, note, picture } = attachment;
        let small = theme.text_size * SMALL;
        let picture = picture.map(|id| {
            let round = img(id).object_fit(Fit::Cover).size(PICTURE).rounded(theme.radius).flex_shrink_0();
            round.access_hidden()
        });
        let line = |words: &str| text(words).truncate().text_size(small);
        let words = div()
            .flex_col()
            .min_w_0()
            .style(|s| s.max_size.width = LengthPercentageAuto::Length(NAME))
            .child(line(name).font_weight(FONT_MEDIUM).text_color(theme.text))
            .children((!note.is_empty()).then(|| line(note).text_color(theme.muted)));
        let (state, view, key) = (self.clone(), view.clone(), *key);
        let ink = theme.muted;
        let cross = canvas(move |c: &mut Canvas| {
            let (near, far) = (c.size.w * 0.32, c.size.w * 0.68);
            c.line(point(near, near), point(far, far), 1.5, ink);
            c.line(point(far, near), point(near, far), 1.5, ink);
        });
        let cross = cross
            .role(Role::Button)
            .access_label(format!("{} {name}", self.options.remove))
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_shrink_0()
            .size(24.)
            .rounded_full()
            .hover_bg(theme.pressed)
            .focus_ring(theme.focus, 2., 0.)
            .on_click(move |ui, _| {
                view.update(ui, |look| look.attachments.retain(|had| had.key != key));
                state.write(ui);
            });
        div()
            .key(key)
            .role(Role::ListItem)
            .access_label(if note.is_empty() { name.clone() } else { format!("{name}, {note}") })
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap(8.)
            .h(CHIP)
            .pl(if picture.is_some() { 6. } else { 12. })
            .pr(6.)
            .rounded(theme.radius + 4.)
            .bg(theme.hover)
            .enter_from(|p| (p.opacity, p.transform.scale) = (0., 0.9))
            .scale(1.)
            .transition(TURN)
            .children(picture)
            .child(words)
            .child(cross)
    }
}

/// An arrow that points up.
fn arrow(c: &mut Canvas, ink: Color) {
    let at = |x: f32, y: f32| point(c.size.w * x, c.size.h * y);
    let (top, foot, left, right) = (at(0.5, 0.3), at(0.5, 0.71), at(0.32, 0.48), at(0.68, 0.48));
    c.line(foot, top, 2.2, ink);
    c.polyline(&[left, top, right] as &[Point], 2.2, ink);
}

fn square(c: &mut Canvas, ink: Color) {
    let side = c.size.w * 0.34;
    let edge = (c.size.w - side) / 2.;
    c.rounded_rect(Rect::new(edge, edge, side, side), Corners::all(2.5), ink);
}

impl Lasting for State {
    /// Another box has other words.
    fn fits(&self, next: &Self) -> bool {
        std::ptr::eq(self, next)
    }

    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}
