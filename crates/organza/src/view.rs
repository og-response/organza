//! A part of a page that follows from a state. A [`View`] holds the state and a
//! function that describes the part from it. After a change of the state the
//! part is described again, and what is different from the description before it
//! is changed on the live nodes, with the setters an app would call by hand.
//!
//! The new description is compared with the old one and not with the nodes, so
//! what a widget or the app did to a node by itself stays: the text typed into
//! an input, a list's rows, an open menu.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::hash::{BuildHasher, BuildHasherDefault, Hash};
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

use crate::access::Access;
use crate::el::{El, Parts, Refine, Slot, TextRefine, div};
use crate::hash::{FastHasher, FastMap, FastSet};
use crate::rich::{Span, joined, resolve_spans};
use crate::style::Style;
use crate::text::TextStyle;
use crate::text_input::InputSpec;
use crate::timing::Animation;
use crate::tree::{Handlers, Marks, NONE, NodeId, Paint, StatePaint, Ui, marked};

/// What a view draws its part of the page with.
type Draw<S> = dyn Fn(&S, &View<S>) -> El;

/// A part of a page that follows from a state.
///
/// `draw` describes the part from the state. [`View::update`], and the handlers
/// that [`View::on`], [`View::on_value`] and [`View::on_text`] make, change the
/// state. Before the next frame or event `draw` runs again, once for all the
/// changes since the last one, and only the nodes whose description changed are
/// changed.
///
/// A clone is the same view. It belongs to the page of one window.
///
/// ```
/// use organza::text::FakeText;
/// use organza::{Ui, View, div, size, text};
///
/// let counter = View::new(0, |count, view| {
///     div()
///         .child(text(format!("clicks: {count}")))
///         .child(div().size(20.).on_click(view.on(|count| *count += 1)))
/// });
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 100.), 1., counter.el());
///
/// counter.update(&mut ui, |count| *count += 1);
/// ui.prepare();
/// assert_eq!(counter.read(|count| *count), 1);
/// ```
pub struct View<S: 'static>(Rc<Held<S>>);

/// A [`View`] that is there for as long as something else holds it.
#[doc(hidden)]
pub struct WeakView<S: 'static>(std::rc::Weak<Held<S>>);

impl<S: 'static> WeakView<S> {
    pub fn upgrade(&self) -> Option<View<S>> {
        self.0.upgrade().map(View)
    }
}

struct Held<S: 'static> {
    state: RefCell<S>,
    draw: RefCell<Rc<Draw<S>>>,
    /// How often `draw` ran. See [`DrawRun`].
    runs: Rc<Cell<u64>>,
    places: RefCell<Vec<Rc<Place>>>,
}

/// One place in a page where a view is mounted.
pub(crate) struct Place {
    /// The page. A view that is asked about in another one is not there.
    ui: Rc<()>,
    /// The slots of the element that [`View::el`] gave.
    slots: RefCell<Vec<Slot>>,
    kept: RefCell<Kept>,
}

impl Place {
    fn id(&self) -> NodeId {
        self.kept.borrow().id()
    }
}

/// One run of the `draw` of a [`View`]. A widget with a handle notes in which one it was made: what each run makes anew is
/// told so from what the app keeps.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct DrawRun {
    /// The count of the runs of the view. While this points to it, no other view has its own at the same address.
    view: Weak<Cell<u64>>,
    number: u64,
}

impl DrawRun {
    /// Whether this is a later run of the same view, and that view is still there to draw.
    pub fn is_after(&self, before: &DrawRun) -> bool {
        self.view.ptr_eq(&before.view) && self.number > before.number && self.view.strong_count() > 0
    }
}

thread_local! {
    static RUN: RefCell<Option<DrawRun>> = const { RefCell::new(None) };
}

/// The run that goes on now: the inner one while a view draws another.
#[doc(hidden)]
pub fn draw_run() -> Option<DrawRun> {
    RUN.with_borrow(Clone::clone)
}

/// Lasts as long as a view draws, also when that panics. It holds the run around this one.
struct Drawing(Option<DrawRun>);

impl Drawing {
    fn begin(runs: &Rc<Cell<u64>>) -> Drawing {
        runs.set(runs.get() + 1);
        Drawing(RUN.replace(Some(DrawRun { view: Rc::downgrade(runs), number: runs.get() })))
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        RUN.set(self.0.take());
    }
}

/// `draw`, which is known to run while it does. This is a part of what the view holds and not of the call: code that was
/// loaded into the running app has a copy of `RUN` of its own, and that is the one that it asks.
fn told<S: 'static>(draw: impl Fn(&S, &View<S>) -> El + 'static) -> Rc<Draw<S>> {
    Rc::new(move |state, view| {
        let _drawing = Drawing::begin(&view.0.runs);
        draw(state, view)
    })
}

/// A view without the type of its state. The page reaches the code that compares descriptions through this alone, so a
/// program without a view does not hold it.
pub(crate) trait Drawn {
    fn draw(self: Rc<Self>) -> El;
    fn places(&self) -> &RefCell<Vec<Rc<Place>>>;
    /// Mounts what the view draws. See [`Ui::mount_view`].
    fn mount(self: Rc<Self>, ui: &mut Ui, slots: Vec<Slot>, parent: u32, layer: u32, inherited: &Rc<TextStyle>) -> u32;
    /// Draws the view again in all its places in the page of `ui`.
    fn redraw(self: Rc<Self>, ui: &mut Ui);
}

impl<S: 'static> Drawn for Held<S> {
    fn draw(self: Rc<Self>) -> El {
        let view = View(self.clone());
        // Taken out first, as it may be replaced while it runs.
        let draw = self.draw.borrow().clone();
        draw(&self.state.borrow(), &view)
    }

    fn places(&self) -> &RefCell<Vec<Rc<Place>>> {
        &self.places
    }

    fn mount(self: Rc<Self>, ui: &mut Ui, slots: Vec<Slot>, parent: u32, layer: u32, inherited: &Rc<TextStyle>) -> u32 {
        ui.mount_drawn(self, slots, parent, layer, inherited)
    }

    fn redraw(self: Rc<Self>, ui: &mut Ui) {
        ui.redraw_view(self);
    }
}

fn is_same(a: &Rc<dyn Drawn>, b: &Rc<dyn Drawn>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}

/// What few elements have, so it is apart: most of it is only in or for a view.
#[derive(Default)]
pub(crate) struct Own {
    /// The view the element stands for.
    view: Option<Rc<dyn Drawn>>,
    locals: Vec<Rc<dyn Remembered>>,
    /// Whether what is in the element is the widget's own. See [`El::keep_children`].
    keeps_children: bool,
    /// How the app draws the letters of the text. See [`El::letter_effect`].
    pub(crate) letters: Option<crate::scene::LetterPaint>,
    /// The animation of the widget. See [`El::animate_own`].
    pub(crate) animation: Option<Box<Animation>>,
}

impl<S: 'static> View<S> {
    /// A view of `state`, described by `draw`. The view is passed to `draw` so
    /// that the elements get their handlers from it.
    pub fn new(state: S, draw: impl Fn(&S, &View<S>) -> El + 'static) -> View<S> {
        View(Rc::new(Held {
            state: RefCell::new(state),
            draw: RefCell::new(told(draw)),
            runs: Rc::default(),
            places: RefCell::default(),
        }))
    }

    /// Keeps the view for as long as it is in the page, or the page is open. Otherwise the handlers alone keep it, and a
    /// page without any could not get another `draw`.
    #[doc(hidden)]
    pub fn stay(&self, ui: &mut Ui) {
        ui.views.staying.push(self.0.clone());
    }

    /// The view, without keeping its state alive.
    #[doc(hidden)]
    pub fn downgrade(&self) -> WeakView<S> {
        WeakView(Rc::downgrade(&self.0))
    }

    /// Has `draw` describe the view from now on, and draws it again at the next frame. The state stays, and so does each
    /// node whose kind and place are the same in both descriptions, with its focus and its scroll position.
    pub fn set_draw(&self, ui: &mut Ui, draw: impl Fn(&S, &View<S>) -> El + 'static) {
        self.0.draw.replace(told(draw));
        ui.queue_view(self.0.clone());
    }

    /// The element that puts the view into a page. It takes only a
    /// [`El::slot`] and a [`El::key`]: give the size, the paint and the handlers
    /// to the element that the view draws.
    pub fn el(&self) -> El {
        let mut el = div();
        el.0.own = Some(Box::new(Own { view: Some(self.0.clone()), ..Default::default() }));
        el
    }

    /// Reads the state.
    pub fn read<R>(&self, f: impl FnOnce(&S) -> R) -> R {
        f(&self.0.state.borrow())
    }

    /// Changes the state, and has the view drawn again at the next frame.
    pub fn update<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut S) -> R) -> R {
        let out = f(&mut self.0.state.borrow_mut());
        ui.queue_view(self.0.clone());
        out
    }

    /// A handler that changes the state, for [`El::on_click`] and for each
    /// callback of a widget whose value does not matter.
    pub fn on<A, F: FnMut(&mut S) + 'static>(&self, mut f: F) -> impl FnMut(&mut Ui, A) + use<S, A, F> {
        let view = self.clone();
        move |ui, _| view.update(ui, |s| f(s))
    }

    /// A handler that changes the state with the value it gets: whether a
    /// checkbox is on, or how far a slider is.
    pub fn on_value<A, F: FnMut(&mut S, A) + 'static>(&self, mut f: F) -> impl FnMut(&mut Ui, A) + use<S, A, F> {
        let view = self.clone();
        move |ui, value| view.update(ui, |s| f(s, value))
    }

    /// A handler that changes the state with the text of the input it is on,
    /// for [`El::on_change`] and [`El::on_submit`].
    pub fn on_text<F: FnMut(&mut S, &str) + 'static>(&self, mut f: F) -> impl FnMut(&mut Ui, NodeId) + use<S, F> {
        let view = self.clone();
        move |ui, id| {
            let text = ui.input_text(id).unwrap_or_default().to_owned();
            view.update(ui, |s| f(s, &text));
        }
    }
}

impl<S: 'static> Clone for View<S> {
    fn clone(&self) -> View<S> {
        View(self.0.clone())
    }
}

impl<S: 'static> From<&View<S>> for El {
    fn from(view: &View<S>) -> El {
        view.el()
    }
}

impl<S: std::fmt::Debug + 'static> std::fmt::Debug for View<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("View").field(&self.0.state.borrow()).finish()
    }
}

/// What a widget remembers by itself, such as which month a calendar shows.
///
/// The handlers of the widget share it. When a [`View`] draws the widget again,
/// the new widget goes on with what the old one remembered, as long as it is
/// made with the same initial value. Give it to an element of the widget with
/// [`El::local`]. Outside a view it is a shared cell. For a widget with more
/// state than a value or two see [`Local::of`].
///
/// ```
/// use organza::{Local, div};
///
/// let open = Local::new(false);
/// let title = div().local(&open).on_click({
///     let open = open.clone();
///     move |_, _| open.set(!open.get())
/// });
/// # let _ = title;
/// ```
pub struct Local<T>(Rc<Memory<T>>);

struct Memory<T> {
    initial: T,
    /// The value now. The memories of a widget and of those drawn in its place share it.
    now: RefCell<Rc<RefCell<T>>>,
    /// Whether a widget with the first memory can go on as one with the second.
    fits: fn(&Memory<T>, &Memory<T>) -> bool,
    /// Has the second memory go on with what the first one remembers.
    go_on: fn(&mut Ui, &Memory<T>, &Memory<T>),
    leave: fn(&mut Ui, &Memory<T>),
}

/// The state of a widget that outlives a [`View`]'s redraw. See [`Local::of`].
pub trait Lasting: 'static {
    /// Whether the widget can go on as `next`, the one drawn in its place. When
    /// it cannot, its node is removed and that of `next` is made. It always can,
    /// if you do not say otherwise.
    fn fits(&self, next: &Self) -> bool {
        let _ = next;
        true
    }

    /// Goes on as `next`. The nodes are as `next` describes them already, where
    /// that differs from the last description, and the slots of both hold them.
    /// Take what the app gave to `next`, such as its callback, and show again
    /// what the user has changed since.
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>);

    /// The element is drawn again without this widget, as a button that has no
    /// tooltip any more. Close what the widget has opened. When the node itself
    /// goes, this is not called: its overlays close with it.
    fn leave(&self, ui: &mut Ui) {
        let _ = ui;
    }
}

/// A [`Local`] without its type.
trait Remembered {
    fn fits(&self, next: &dyn Remembered) -> bool;
    /// Has `next` go on with what this one remembers.
    fn go_on(&self, ui: &mut Ui, next: &dyn Remembered);
    fn leave(&self, ui: &mut Ui);
    fn as_any(&self) -> &dyn Any;
}

impl<T: 'static> Remembered for Memory<T> {
    fn fits(&self, next: &dyn Remembered) -> bool {
        next.as_any().downcast_ref().is_none_or(|next| (self.fits)(self, next))
    }

    fn go_on(&self, ui: &mut Ui, next: &dyn Remembered) {
        if let Some(next) = next.as_any().downcast_ref::<Memory<T>>().filter(|next| !std::ptr::eq(self, *next)) {
            (self.go_on)(ui, self, next);
        }
    }

    fn leave(&self, ui: &mut Ui) {
        (self.leave)(ui, self);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl<T: Clone> Memory<T> {
    fn get(&self) -> T {
        self.now.borrow().borrow().clone()
    }

    fn share_with(&self, next: &Memory<T>) {
        next.now.replace(self.now.borrow().clone());
    }
}

impl<T: Clone + 'static> Local<T> {
    /// A memory that starts at `initial`.
    pub fn new(initial: T) -> Local<T>
    where
        T: PartialEq,
    {
        Local::with(
            initial,
            |_, _| true,
            |_, old, next| {
                if old.initial == next.initial {
                    old.share_with(next);
                }
            },
            |_, _| {},
        )
    }

    fn with(
        initial: T,
        fits: fn(&Memory<T>, &Memory<T>) -> bool,
        go_on: fn(&mut Ui, &Memory<T>, &Memory<T>),
        leave: fn(&mut Ui, &Memory<T>),
    ) -> Local<T> {
        let now = RefCell::new(Rc::new(RefCell::new(initial.clone())));
        Local(Rc::new(Memory { initial, now, fits, go_on, leave }))
    }

    /// What it remembers now.
    pub fn get(&self) -> T {
        self.0.get()
    }

    /// Remembers `value` from now on.
    pub fn set(&self, value: T) {
        self.0.now.borrow().replace(value);
    }
}

impl<W: Lasting> Local<Rc<W>> {
    /// The memory of a widget that keeps all its state in one struct. The
    /// handlers get the state from it when they run, and not before: that of
    /// the first drawing goes on, and [`Lasting::go_on`] gives it what the
    /// later ones say.
    pub fn of(state: &Rc<W>) -> Local<Rc<W>> {
        Local::with(
            state.clone(),
            |old, next| old.get().fits(&next.initial),
            |ui, old, next| {
                let state = old.get();
                if !Rc::ptr_eq(&state, &next.initial) {
                    state.go_on(ui, &next.initial);
                    old.share_with(next);
                }
            },
            |ui, old| old.get().leave(ui),
        )
    }
}

impl<T> Clone for Local<T> {
    fn clone(&self) -> Local<T> {
        Local(self.0.clone())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Local<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Local").field(&self.0.now.borrow().borrow()).finish()
    }
}

impl El {
    /// Names the element among its siblings, for a [`View`]: the element with
    /// the same key in the next description is the same node, wherever it is
    /// among them. Give one to each row of a list whose rows come, go or move.
    /// Elements without a key are matched in their order.
    pub fn key(mut self, key: impl Hash) -> Self {
        let hash = BuildHasherDefault::<FastHasher>::default().hash_one(key);
        self.0.key = NonZeroU64::new(hash | 1);
        self
    }

    /// Lets the element drawn in the place of this one go on with what `local`
    /// remembers. See [`Local`]. Give it to the outermost element of a widget:
    /// the widget goes on once everything in that element is drawn.
    pub fn local<T: 'static>(mut self, local: &Local<T>) -> Self {
        self.0.own.get_or_insert_default().locals.push(local.0.clone());
        self
    }

    /// Leaves what is in the element to its widget: when a [`View`] draws it
    /// again, the nodes in it stay as they are. For a widget that adds, removes
    /// and changes them itself.
    pub fn keep_children(mut self) -> Self {
        self.0.own.get_or_insert_default().keeps_children = true;
        self
    }

    fn view(&self) -> Option<&Rc<dyn Drawn>> {
        self.0.own.as_ref()?.view.as_ref()
    }

    /// Whether [`View::el`] made the element.
    pub(crate) fn is_view(&self) -> bool {
        self.view().is_some()
    }
}

impl Parts {
    fn keeps_children(&self) -> bool {
        self.own.as_ref().is_some_and(|own| own.keeps_children)
    }

    fn has_own_animation(&self) -> bool {
        self.own.as_ref().is_some_and(|own| own.animation.is_some())
    }

    fn has_letters(&self) -> bool {
        self.own.as_ref().is_some_and(|own| own.letters.is_some())
    }
}

type Memories<'a> = Vec<&'a Rc<dyn Remembered>>;
type Pairs<'a> = Vec<(&'a Rc<dyn Remembered>, &'a Rc<dyn Remembered>)>;

/// The memories of `old` and of `new` in pairs: each of `new` goes on from the next one of its type. And those of `old`
/// that are left.
fn handed_on<'a>(old: &'a Parts, new: &'a Parts) -> (Pairs<'a>, Memories<'a>) {
    let locals = |parts: &'a Parts| parts.own.iter().flat_map(|own| &own.locals);
    let mut left: Memories = locals(old).collect();
    let pair = |next: &'a Rc<dyn Remembered>| {
        let same = |old: &&Rc<dyn Remembered>| old.as_any().type_id() == next.as_any().type_id();
        left.iter().position(same).map(|i| (left.remove(i), next))
    };
    (locals(new).filter_map(pair).collect(), left)
}

/// The views of a page.
#[derive(Default)]
pub(crate) struct Views {
    /// Tells this page from the pages of other windows.
    ui: Rc<()>,
    /// The views whose state changed since they were drawn.
    queue: Vec<Rc<dyn Drawn>>,
    /// How often the state of a view was changed.
    changes: u64,
    /// Whether views are drawn just now. What a widget does meanwhile draws no other one.
    drawing: bool,
    /// The views of [`View::stay`].
    staying: Vec<Rc<dyn Drawn>>,
}

impl Views {
    pub fn is_queued(&self) -> bool {
        !self.queue.is_empty()
    }
}

/// A node of a view and what it was last described as.
struct Kept {
    id: NodeId,
    key: Option<NonZeroU64>,
    /// The view that draws the node, when it is the first node of a view inside this one.
    view: Option<Rc<dyn Drawn>>,
    /// Where that view is.
    place: Option<Rc<Place>>,
    /// The description, without what the node took of it: see [`copy_of`].
    parts: Box<Parts>,
    children: Vec<Kept>,
}

impl Kept {
    /// The description of `el`, before it is mounted. [`Ui::note_ids`] adds the nodes.
    fn of(el: &El) -> Kept {
        Kept {
            id: NodeId { idx: NONE, generation: 0 },
            key: el.0.key,
            view: el.view().cloned(),
            place: None,
            parts: Box::new(copy_of(&el.0)),
            children: el.0.children.iter().map(Kept::of).collect(),
        }
    }

    /// The node. That of a view in this one is what that view last drew.
    fn id(&self) -> NodeId {
        self.place.as_ref().map_or(self.id, |place| place.id())
    }

    /// Whether the node can become what `el` describes. What decides how a node is drawn or what it is made of cannot
    /// change on a live one.
    fn can_be(&self, el: &El) -> bool {
        match (&self.view, el.view()) {
            (Some(view), Some(drawn)) => return is_same(view, drawn),
            (None, None) => {}
            _ => return false,
        }
        let (old, new) = (&*self.parts, &*el.0);
        let kind = |input: &Option<Box<InputSpec>>| input.as_ref().map(|i| (i.has_lines(), i.password));
        let glass = |handlers: &Option<Box<Handlers>>| handlers.as_ref().and_then(|h| h.glass);
        old.text.is_some() == new.text.is_some()
            && old.icon.is_some() == new.icon.is_some()
            && old.painter.is_some() == new.painter.is_some()
            && old.has_letters() == new.has_letters()
            && old.layer == new.layer
            && kind(&old.input) == kind(&new.input)
            && glass(&old.handlers) == glass(&new.handlers)
            && old.keeps_children() == new.keeps_children()
            && old.has_own_animation() == new.has_own_animation()
            && {
                let (pairs, left) = handed_on(old, new);
                let locals = new.own.as_ref().map_or(0, |own| own.locals.len());
                // The animation of a widget starts with its node, so another widget needs a node of its own.
                let same = left.is_empty() && pairs.len() == locals;
                pairs.iter().all(|(old, next)| old.fits(&***next)) && (same || !new.has_own_animation())
            }
    }

    /// Whether the node looks like the one that `el` describes, to find out which of the elements without a key are new.
    fn looks_like(&self, el: &El) -> bool {
        self.view.is_some()
            || (self.parts.text == el.0.text
                && self.children.len() == el.0.children.len()
                && self.parts.style == el.0.style)
    }
}

/// What a description says that is compared with the next one.
fn copy_of(parts: &Parts) -> Parts {
    Parts {
        style: parts.style.clone(),
        grid: parts.grid.clone(),
        paint: parts.paint.clone(),
        hover: parts.hover.clone(),
        active: parts.active.clone(),
        transition: parts.transition.clone(),
        enter_from: None,
        animation: parts.animation.as_deref().map(mark_of),
        text: parts.text.clone(),
        rich: parts.rich.clone(),
        text_style: parts.text_style.clone(),
        children: Vec::new(),
        layer: parts.layer,
        handlers: parts.handlers.as_deref().and_then(said_by),
        focusable: parts.focusable,
        tab_index: parts.tab_index,
        z_index: parts.z_index,
        ignores_pointer: parts.ignores_pointer,
        focus: parts.focus.clone(),
        slots: Vec::new(),
        painter: parts.painter.as_ref().map(|_| no_painter()),
        icon: parts.icon,
        input: parts.input.as_deref().map(|input| {
            Box::new(InputSpec {
                initial: input.initial.clone(),
                placeholder: input.placeholder.clone(),
                multiline: input.multiline,
                password: input.password,
                enter_submits: input.enter_submits,
                on_change: None,
                on_submit: None,
                on_edit: None,
                keys_first: input.keys_first,
                caret: input.caret,
            })
        }),
        access: parts.access.clone(),
        key: None,
        own: parts.own.as_ref().map(|own| {
            Box::new(Own {
                view: None,
                locals: own.locals.clone(),
                keeps_children: own.keeps_children,
                letters: own.letters.as_ref().map(|_| no_letters()),
                animation: own.animation.as_deref().map(mark_of),
            })
        }),
    }
}

/// A painter stands for "it had one". The real one may hold the view, which then would hold itself.
fn no_painter() -> crate::canvas::Painter {
    Rc::new(|_| {})
}

/// As [`no_painter`], for the effect of a text.
fn no_letters() -> crate::scene::LetterPaint {
    Rc::new(|_| {})
}

/// When and how an animation runs, without its call.
fn mark_of(animation: &Animation) -> Box<Animation> {
    Box::new(Animation { looping: animation.looping, ..Animation::new(animation.timing, |_, _, _| {}) })
}

/// What `handlers` say that is not a handler and that a setter or a selection depends on.
fn said_by(handlers: &Handlers) -> Option<Box<Handlers>> {
    let Handlers { disabled, invalid, marks, glass, selection_color, .. } = *handlers;
    (disabled || invalid || marks != Marks::default() || glass.is_some() || selection_color.is_some())
        .then(|| Box::new(Handlers { disabled, invalid, marks, glass, selection_color, ..Default::default() }))
}

/// Gives each of the fields of `$live` that `$old` and `$new` have different the value of `$new`. It names every field,
/// so that one added to the type is not forgotten here.
macro_rules! change_fields {
    ($type:ident, $old:expr, $new:expr, $live:expr, $($field:ident),* $(,)?) => {{
        let $type { $($field),* } = $new;
        $(if $old.$field != *$field {
            $live.$field = $field.clone();
        })*
    }};
}

fn change_style(old: &Style, new: &Style, live: &mut Style) {
    change_fields! {
        Style, old, new, live,
        display, item_is_table, item_is_replaced, item_is_compressible_replaced, box_sizing, direction, overflow,
        scrollbar_width, contain, position, inset, size, min_size, max_size, aspect_ratio, margin, padding, border,
        align_items, align_self, justify_items, justify_self, align_content, justify_content, gap, text_align,
        flex_direction, flex_wrap, flex_basis, flex_grow, flex_shrink,
    }
}

fn change_paint(old: &Paint, new: &Paint, live: &mut Paint) {
    change_fields! {
        Paint, old, new, live,
        bg, border_color, radius, shadows, ring, gradient, image, shader, text_color, text_gradient,
        backdrop_blur,
        opacity, transform, pose,
    }
}

fn change_access(old: &Access, new: &Access, live: &mut Access) {
    change_fields! {
        Access, old, new, live,
        role, label, value, help, hidden, disabled, selected, index, expanded,
    }
}

/// Gives each part of the text style `live` that is as in `old`, so that it was inherited, the value of `new`.
fn change_inherited(old: &TextStyle, new: &TextStyle, live: &mut TextStyle) {
    macro_rules! inherit {
        ($($(.$part:ident)+),* $(,)?) => {
            $(if old$(.$part)+ != new$(.$part)+ && live$(.$part)+ == old$(.$part)+ {
                live$(.$part)+ = new$(.$part)+.clone();
            })*
        };
    }
    inherit! {
        .font.family, .font.weight, .font.italic, .font.tabular, .font.ligatures, .size, .line_height, .letter_spacing,
        .color, .wrap, .max_lines, .ellipsis, .align, .underline, .line_through,
    }
}

impl Ui {
    /// Has `view` drawn again at the next frame.
    fn queue_view(&mut self, view: Rc<dyn Drawn>) {
        if !self.views.queue.iter().any(|queued| is_same(queued, &view)) {
            self.views.queue.push(view);
        }
        self.views.changes += 1;
        self.wants_frame = true;
    }

    /// Runs `f`, and returns whether that changed the state of a [`View`]. A
    /// widget that shows what the user did calls the app's handler in it: when
    /// the state changed, the next description is the app's answer, also when
    /// it says the same as the last one.
    pub fn changes_view(&mut self, f: impl FnOnce(&mut Ui)) -> bool {
        let before = self.views.changes;
        f(self);
        self.views.changes != before
    }

    /// Brings the page up to date with the states of its views, before what comes from the user: a handler of the last
    /// description may be about a row that is gone.
    pub(crate) fn catch_up(&mut self) {
        if !self.views.queue.is_empty() {
            self.layout();
        }
    }

    /// Draws the views whose state changed.
    pub(crate) fn redraw_views(&mut self) {
        if self.views.drawing || self.views.queue.is_empty() {
            return;
        }
        self.views.drawing = true;
        for view in std::mem::take(&mut self.views.queue) {
            view.redraw(self);
        }
        self.views.drawing = false;
        let mut staying = std::mem::take(&mut self.views.staying);
        staying.retain(|view| {
            let places = view.places().borrow();
            places.is_empty() || places.iter().any(|place| self.is_live(place.id()))
        });
        self.views.staying = staying;
    }

    fn redraw_view(&mut self, view: Rc<dyn Drawn>) {
        let places = view.places().borrow().clone();
        for place in places {
            if !Rc::ptr_eq(&place.ui, &self.views.ui) || !self.is_live(place.id()) {
                continue;
            }
            let mut el = view.clone().draw();
            el.0.slots.extend(place.slots.borrow().iter().cloned());
            self.redraw_node(&mut place.kept.borrow_mut(), el, false);
        }
        self.forget_places(&view);
    }

    /// Drops the places of `view` in this page whose nodes were removed.
    fn forget_places(&self, view: &Rc<dyn Drawn>) {
        view.places().borrow_mut().retain(|p| !Rc::ptr_eq(&p.ui, &self.views.ui) || self.is_live(p.id()));
    }

    /// Mounts what a view draws in the place of `el`, which stands for the view.
    pub(crate) fn mount_view(&mut self, el: El, parent: u32, layer: u32, inherited: &Rc<TextStyle>) -> u32 {
        debug_assert!(
            el.0.children.is_empty() && el.0.handlers.is_none() && el.0.style == div().0.style,
            "the element of a view takes only a slot and a key: change the element that the view draws"
        );
        let view = el.0.own.and_then(|own| own.view).expect("the element of a view");
        view.mount(self, el.0.slots, parent, layer, inherited)
    }

    fn mount_drawn(
        &mut self,
        view: Rc<dyn Drawn>,
        slots: Vec<Slot>,
        parent: u32,
        layer: u32,
        inherited: &Rc<TextStyle>,
    ) -> u32 {
        let mut drawn = view.clone().draw();
        drawn.0.slots.extend(slots.iter().cloned());
        let mut kept = Kept::of(&drawn);
        let n = self.mount(drawn, parent, layer, inherited);
        self.note_ids(&mut kept, n);
        self.forget_places(&view);
        let place = Place { ui: self.views.ui.clone(), slots: RefCell::new(slots), kept: RefCell::new(kept) };
        view.places().borrow_mut().push(Rc::new(place));
        n
    }

    /// Mounts `el` as a child of `parent` whose list of children does not have it yet.
    fn mount_kept(&mut self, el: El, parent: u32) -> Kept {
        let mut kept = Kept::of(&el);
        let node = &self.nodes[parent as usize];
        let (layer, inherited) = (node.draw_layer(), node.ts.clone());
        let n = self.mount(el, parent, layer, &inherited);
        self.note_ids(&mut kept, n);
        kept
    }

    /// Notes the nodes that `kept`, just mounted as `n`, and what is in it became.
    fn note_ids(&self, kept: &mut Kept, n: u32) {
        let node = &self.nodes[n as usize];
        kept.id = self.id(n);
        if let Some(view) = &kept.view {
            kept.place = view.places().borrow().iter().rfind(|place| place.id() == kept.id).cloned();
            return;
        }
        // With the size that an image or an icon gave it.
        kept.parts.style = node.style.clone();
        kept.parts.paint = node.paint.clone();
        if kept.parts.keeps_children() {
            kept.children.clear();
        }
        let field = usize::from(node.rare.input.is_some());
        for (child, &c) in kept.children.iter_mut().zip(&node.children[field..]) {
            self.note_ids(child, c);
        }
    }

    /// Makes the live node of `kept`, and what is in it, what `el` describes. `restyled` says that the text style it
    /// inherits is another one than when it was described before.
    fn redraw_node(&mut self, kept: &mut Kept, mut el: El, restyled: bool) {
        if !kept.can_be(&el) {
            return self.replace_node(kept, el);
        }
        let id = kept.id();
        let Some(n) = self.resolve(id) else { return };
        kept.key = el.0.key;
        let slots = std::mem::take(&mut el.0.slots);
        for slot in &slots {
            slot.set(id, self.window_id());
        }
        if let Some(place) = &kept.place {
            // The view inside draws itself when its state changes.
            if restyled {
                self.restyle_kept(&place.kept.borrow());
            }
            place.slots.replace(slots);
            return;
        }
        let children = std::mem::take(&mut el.0.children);
        let style_before = self.change_node(n, &kept.parts, &mut el.0, restyled);
        let old = std::mem::replace(&mut kept.parts, el.0);
        if let Some(before) = &style_before {
            self.restyle_others(n, kept, before);
        }
        if !kept.parts.keeps_children() {
            self.redraw_children(n, &mut kept.children, children, style_before.is_some());
        }
        let (pairs, left) = handed_on(&old, &kept.parts);
        pairs.iter().for_each(|(old, next)| old.go_on(self, &***next));
        left.iter().for_each(|old| old.leave(self));
    }

    /// Puts what `el` describes in the place of the node of `kept`.
    fn replace_node(&mut self, kept: &mut Kept, el: El) {
        let Some(n) = self.resolve(kept.id()) else { return };
        let parent = self.nodes[n as usize].parent;
        let index = self.nodes[parent as usize].children.iter().position(|&c| c == n).expect("a child of its parent");
        self.free_node(kept.id());
        *kept = self.mount_kept(el, parent);
        self.link(parent, index, kept.id().idx);
        self.close_orphans();
    }

    /// Changes `n` where `new` is not as `old`, and leaves in `new` what the next description is compared with. Returns
    /// the text style that the children inherited before, when they inherit another one now.
    fn change_node(&mut self, n: u32, old: &Parts, new: &mut Parts, restyled: bool) -> Option<Rc<TextStyle>> {
        let id = self.id(n);
        self.change_handlers(n, old.handlers.as_deref(), new);
        if new.transition != old.transition {
            self.nodes[n as usize].rare.transition = new.transition.clone();
            if new.transition.is_none() && self.nodes[n as usize].rare.anim.take().is_some() {
                self.animating.retain(|&x| x != n);
                self.queue_paint_change(n, true);
            }
        }
        let restyle = restyled || new.text_style != old.text_style;
        let style_before = if restyle { self.restyle_node(n, new) } else { None };
        let mut style = std::mem::take(&mut new.style);
        self.size_to_content(&new.paint, new.icon, &mut style);
        new.style = style;
        if new.style != old.style {
            self.set_style(id, |live| change_style(&old.style, &new.style, live));
        } else {
            // One value for both descriptions and, as a rule, for the node.
            new.style = old.style.clone();
        }
        if new.paint != old.paint {
            self.set_paint(id, |live| change_paint(&old.paint, &new.paint, live));
        } else {
            new.paint = old.paint.clone();
        }
        if (&new.hover, &new.active, &new.focus) != (&old.hover, &old.active, &old.focus) {
            self.set_states(n, new.hover.clone(), new.active.clone(), new.focus.clone());
        }
        if new.text != old.text || new.rich != old.rich {
            self.respell(n, new.text.as_deref().unwrap_or_default(), new.rich.as_deref());
        }
        if let Some(icon) = new.icon.filter(|_| new.icon != old.icon) {
            self.set_icon(id, icon);
        }
        if let Some(painter) = new.painter.replace(no_painter()) {
            self.nodes[n as usize].rare.painter = Some(painter);
            self.queue_paint(n);
        } else {
            new.painter = None;
        }
        if let Some(letters) = new.own.as_mut().and_then(|own| own.letters.as_mut()) {
            self.nodes[n as usize].rare.letters = Some(std::mem::replace(letters, no_letters()));
            self.queue_paint(n);
        }
        if new.grid != old.grid {
            self.nodes[n as usize].rare.grid = new.grid.clone();
            self.lay_out_anew(n);
        }
        if new.access != old.access {
            let empty = Access::default();
            let (old, new) = (old.access.as_deref().unwrap_or(&empty), new.access.as_deref().unwrap_or(&empty));
            self.set_access(id, |live| change_access(old, new, live));
        }
        self.change_input(n, old.input.as_deref(), new.input.as_deref_mut());
        let node = &mut self.nodes[n as usize];
        if old.tab_index != new.tab_index {
            node.tab_index = new.tab_index;
        }
        node.focusable = new.focusable || node.rare.input.is_some();
        if old.z_index != new.z_index {
            self.set_z(n, new.z_index);
        }
        let node = &mut self.nodes[n as usize];
        if old.ignores_pointer != new.ignores_pointer {
            node.ignores_pointer = new.ignores_pointer;
            self.hit_stale(n);
        }
        if !self.nodes[n as usize].focusable && self.focused == n {
            self.blur();
        }
        self.change_animation(id, old.animation.as_deref(), new.animation.take().map(|a| *a), &mut new.animation);
        new.enter_from = None;
        style_before
    }

    /// Gives `n` the handlers of `new`, and keeps what the page noted in the old ones.
    fn change_handlers(&mut self, n: u32, old: Option<&Handlers>, new: &mut Parts) {
        let id = self.id(n);
        // What is under a still pointer may have another cursor or hear of the pointer now.
        self.hover_stale = true;
        let said = new.handlers.as_deref().and_then(said_by);
        let mut next = std::mem::replace(&mut new.handlers, said);
        let said = new.handlers.as_deref();
        let disabled = |handlers: Option<&Handlers>| handlers.is_some_and(|h| h.disabled);
        let invalid = |handlers: Option<&Handlers>| handlers.is_some_and(|h| h.invalid);
        let marks = |handlers: Option<&Handlers>| handlers.map(|h| h.marks).unwrap_or_default();
        self.nodes[n as usize].marked = marked(next.as_deref());
        let rare = &mut self.nodes[n as usize].rare;
        let mut live = rare.get_mut().and_then(|r| r.handlers.take());
        // The setters change these, after the rest.
        let (was_disabled, was_invalid) = (disabled(live.as_deref()), invalid(live.as_deref()));
        if was_disabled || was_invalid || next.is_some() {
            let next = next.get_or_insert_default();
            (next.disabled, next.invalid) = (was_disabled, was_invalid);
        }
        if let (Some(live), Some(next)) = (live.as_deref_mut(), next.as_deref_mut())
            && let (Some(live), Some(next)) = (&mut live.on_metrics, &mut next.on_metrics)
        {
            next.last = live.last.take();
        }
        let hears = next.as_ref().is_some_and(|h| h.on_metrics.is_some());
        if next.is_some() {
            rare.handlers = next;
        }
        if hears != self.metric_nodes.contains(&id) {
            if hears {
                self.metric_nodes.push(id);
                self.wants_frame = true;
            } else {
                self.metric_nodes.retain(|&x| x != id);
            }
        }
        if disabled(old) != disabled(said) {
            self.set_disabled(id, disabled(said));
        }
        if invalid(old) != invalid(said) {
            self.set_invalid(id, invalid(said));
        }
        if marks(old) != marks(said) {
            self.queue_paint_change(n, true);
        }
        let fill = |handlers: Option<&Handlers>| handlers.and_then(|h| h.selection_color);
        if fill(old) != fill(said) {
            self.repaint_selection();
        }
    }

    /// Gives an input its handlers, and the text of its description when that is another one than before.
    fn change_input(&mut self, n: u32, old: Option<&InputSpec>, new: Option<&mut InputSpec>) {
        let (Some(old), Some(new)) = (old, new) else { return };
        let id = self.id(n);
        let Some(input) = self.nodes[n as usize].rare.input.as_deref_mut() else { return };
        input.on_change = new.on_change.take();
        input.on_submit = new.on_submit.take();
        input.enter_submits = new.enter_submits;
        input.on_edit = new.on_edit.take();
        input.keys_first = new.keys_first;
        input.caret = new.caret;
        // While a text is composed the app's answer waits for the end of that.
        let answers = input.edit.marked.is_none() && std::mem::take(&mut input.heard);
        if new.placeholder != old.placeholder {
            input.placeholder = new.placeholder.clone();
            let field = self.nodes[n as usize].children[0];
            self.queue_paint(field);
        }
        if answers || new.initial != old.initial {
            self.answer_input(id, &new.initial);
        }
    }

    /// Starts or ends the animation of the description, or lets the one that runs go on with the new call.
    fn change_animation(
        &mut self,
        id: NodeId,
        old: Option<&Animation>,
        new: Option<Animation>,
        mark: &mut Option<Box<Animation>>,
    ) {
        *mark = new.as_ref().map(mark_of);
        match (old, new) {
            (Some(old), Some(new)) if (old.timing, old.looping) == (new.timing, new.looping) => {
                if let Some(running) = self.timed.iter_mut().find(|t| t.node == id && !t.own && t.call.is_some()) {
                    running.call = Some(new.call);
                }
            }
            (_, Some(new)) => self.start_timed(id, new),
            (Some(_), None) => self.stop_animation(id),
            (None, None) => {}
        }
    }

    /// Changes how the node looks in its states.
    fn set_states(
        &mut self,
        n: u32,
        hover: Option<Box<Refine>>,
        active: Option<Box<Refine>>,
        focus: Option<Box<Refine>>,
    ) {
        let from = self.transition_from(n);
        let node = &mut self.nodes[n as usize];
        let state = |refine: Option<Box<Refine>>| refine.map(|r| StatePaint::new(*r, &node.paint));
        (node.rare.hover, node.rare.active, node.rare.focus) = (state(hover), state(active), state(focus));
        self.promote(n);
        self.transition_to(n, from);
        self.queue_paint(n);
        self.note_text_color(n);
    }

    /// Lays out the node and its parent again, and draws it again.
    fn lay_out_anew(&mut self, n: u32) {
        let (layer, parent) = (self.nodes[n as usize].layer, self.nodes[n as usize].parent);
        self.mark_layout(n);
        self.mark_layout(parent);
        self.touch(n);
        self.mark_partial(layer);
    }

    /// Gives a text node another text or other spans.
    fn respell(&mut self, n: u32, text: &str, spans: Option<&[Span]>) {
        let Some(t) = self.nodes[n as usize].text.as_deref() else { return };
        let (style, font) = (t.style.clone(), t.font);
        let spans = spans.map_or_else(Box::default, |spans| resolve_spans(spans, &style, font, &mut *self.text));
        self.set_text_node(n, text, spans);
    }

    /// Works out the text style of `n` from what it inherits now and what `parts` sets. Returns the one it had, when that
    /// was another one.
    fn restyle_node(&mut self, n: u32, parts: &Parts) -> Option<Rc<TextStyle>> {
        let above = &self.nodes[self.nodes[n as usize].parent as usize];
        let own_color = parts.text_style.as_ref().is_some_and(|t| t.color.is_some());
        let tinted = !own_color && (above.tints || above.tinted);
        let style = match &parts.text_style {
            Some(refine) => Rc::new(refine.apply(&above.ts)),
            None => above.ts.clone(),
        };
        let node = &mut self.nodes[n as usize];
        if *node.ts == *style && (node.own_text_color, node.tinted) == (own_color, tinted) {
            return None;
        }
        (node.own_text_color, node.tinted) = (own_color, tinted);
        let before = std::mem::replace(&mut node.ts, style.clone());
        if node.rare.icon.is_some() {
            self.queue_paint(n);
        }
        self.set_type(n, style, parts.rich.as_deref());
        self.restyle_field(n);
        Some(before)
    }

    /// Gives the field of the input `n` the text style of the input. Does nothing for another node.
    fn restyle_field(&mut self, n: u32) {
        let node = &self.nodes[n as usize];
        let Some(input) = &node.rare.input else { return };
        // As `input_parts` makes the field.
        let refine = TextRefine { wrap: (!input.multiline).then_some(false), max_lines: Some(0), ..Default::default() };
        let (field, style, tinted) = (node.children[0], Rc::new(refine.apply(&node.ts)), node.tints || node.tinted);
        let field_node = &mut self.nodes[field as usize];
        (field_node.ts, field_node.tinted) = (style.clone(), tinted);
        self.set_type(field, style, None);
    }

    /// Sets the text of the input `id`, and its caret, as in the input `look`. What it holds, selects and composes stays. For
    /// a widget that keeps its input while the look around it changes. Does nothing for a node that is not an input.
    #[doc(hidden)]
    pub fn restyle_input(&mut self, id: NodeId, look: El) {
        let (Some(n), Some(spec)) = (self.resolve(id), &look.0.input) else { return };
        let Some(input) = self.nodes[n as usize].rare.input.as_deref_mut() else { return };
        input.caret = spec.caret;
        self.restyle_node(n, &look.0);
        let field = self.nodes[n as usize].children[0];
        self.queue_paint(field);
    }

    /// Sets the text of `n`, if it is a text node, in `style`. `spans` are those of its description, if it has one.
    fn set_type(&mut self, n: u32, style: Rc<TextStyle>, spans: Option<&[Span]>) {
        let font = self.text.font(&style.font);
        let Some(t) = self.nodes[n as usize].text.as_deref_mut() else { return };
        let repainted = TextStyle {
            color: style.color,
            underline: style.underline,
            line_through: style.line_through,
            ..(*t.style).clone()
        };
        let same_shape = repainted == *style;
        t.style = style.clone();
        if same_shape {
            self.queue_paint(n);
            return;
        }
        let font_before = std::mem::replace(&mut t.font, font);
        match spans.filter(|spans| joined(spans) == t.text) {
            Some(spans) => t.spans = resolve_spans(spans, &style, font, &mut *self.text),
            // The app set this text by itself. A span with the font of the text follows it.
            None => t.spans.iter_mut().filter(|s| s.font == font_before).for_each(|s| s.font = font),
        }
        t.lines_width = f32::NAN;
        t.lines.clear();
        let one_line = t.one_line();
        if let Some(run) = t.run.take() {
            self.shapes.keep_composed(run);
        }
        self.nodes[n as usize].one_line = one_line;
        self.lay_out_anew(n);
        self.selection_text_changed(n);
    }

    /// Works out the text styles in `kept` again, after a change of the one that its node inherits.
    fn restyle_kept(&mut self, kept: &Kept) {
        if let Some(place) = &kept.place {
            return self.restyle_kept(&place.kept.borrow());
        }
        let Some(n) = self.resolve(kept.id) else { return };
        if let Some(before) = self.restyle_node(n, &kept.parts) {
            self.restyle_others(n, kept, &before);
            kept.children.iter().for_each(|child| self.restyle_kept(child));
        }
    }

    /// Gives the text style of `n` to the children that `kept` does not describe: those that the app or a widget added.
    /// `before` is the style that `n` had.
    fn restyle_others(&mut self, n: u32, kept: &Kept, before: &TextStyle) {
        let node = &self.nodes[n as usize];
        if node.rare.input.is_some() || node.children.len() == kept.children.len() {
            return;
        }
        let described: FastSet<u32> = kept.children.iter().map(|child| child.id().idx).collect();
        let others: Vec<u32> = node.children.iter().copied().filter(|c| !described.contains(c)).collect();
        let now = node.ts.clone();
        others.into_iter().for_each(|c| self.restyle_undescribed(c, before, &now));
    }

    /// Changes what `n`, which no description is known of, and the nodes in it have of the style `before` to that of `now`.
    fn restyle_undescribed(&mut self, n: u32, before: &TextStyle, now: &TextStyle) {
        let above = &self.nodes[self.nodes[n as usize].parent as usize];
        let tinted = above.tints || above.tinted;
        let node = &mut self.nodes[n as usize];
        node.tinted = tinted && !node.own_text_color;
        change_inherited(before, now, Rc::make_mut(&mut node.ts));
        if node.rare.icon.is_some() {
            self.queue_paint(n);
        }
        if let Some(t) = &self.nodes[n as usize].text {
            let mut style = (*t.style).clone();
            change_inherited(before, now, &mut style);
            self.set_type(n, Rc::new(style), None);
        }
        self.restyle_field(n);
        let field = usize::from(self.nodes[n as usize].rare.input.is_some());
        for k in field..self.nodes[n as usize].children.len() {
            let c = self.nodes[n as usize].children[k];
            self.restyle_undescribed(c, before, now);
        }
    }

    /// Makes the described children of `n`, which `kept` are, what `els` describe.
    fn redraw_children(&mut self, n: u32, kept: &mut Vec<Kept>, els: Vec<El>, restyled: bool) {
        let goes_on = |(child, el): (&Kept, &El)| child.key == el.0.key && self.goes_on_as(child, el);
        if kept.len() == els.len() && kept.iter().zip(&els).all(goes_on) {
            return kept.iter_mut().zip(els).for_each(|(child, el)| self.redraw_node(child, el, restyled));
        }
        let matches = self.match_children(kept, &els);
        let mut before: Vec<Option<Kept>> = std::mem::take(kept).into_iter().map(Some).collect();
        let layer = self.nodes[n as usize].draw_layer();
        let nodes: FastSet<u32> =
            before.iter().flatten().map(|child| child.id()).filter_map(|id| self.resolve(id)).collect();
        // What the app added itself stays: before the described children when it was before them all, and else after them.
        let live = std::mem::take(&mut self.nodes[n as usize].children);
        let first = live.iter().position(|c| nodes.contains(c)).unwrap_or(live.len());
        let mut children: Vec<u32> = live[..first].to_vec();
        let after: Vec<u32> = live[first..].iter().copied().filter(|c| !nodes.contains(c)).collect();

        let mut staying = vec![false; before.len()];
        matches.iter().flatten().for_each(|&i| staying[i] = true);
        let mut gone: FastSet<u32> = FastSet::default();
        for (child, _) in before.iter_mut().zip(staying).filter(|(_, stays)| !stays) {
            gone.extend(child.take().and_then(|child| self.resolve(child.id())));
        }
        self.nodes[n as usize].children = live.iter().copied().filter(|c| !gone.contains(c)).collect();
        gone.iter().for_each(|&c| self.free_subtree(c));

        let mut changed = !gone.is_empty();
        let mut last = 0;
        for (el, from) in els.into_iter().zip(matches) {
            let child = match from.and_then(|i| before[i].take().map(|child| (i, child))) {
                Some((i, mut child)) => {
                    self.redraw_node(&mut child, el, restyled);
                    let c = child.id().idx;
                    if i < last {
                        // It comes after one that it was before. Its instances are elsewhere in the layer now.
                        self.nodes[c as usize].inst_epoch = 0;
                        self.touch(c);
                        changed = true;
                    }
                    last = last.max(i);
                    child
                }
                None => {
                    let child = self.mount_kept(el, n);
                    self.touch(child.id().idx);
                    changed = true;
                    child
                }
            };
            children.push(child.id().idx);
            kept.push(child);
        }
        children.extend(after);
        self.nodes[n as usize].children = children;
        if changed {
            self.hit_stale(n);
            self.mark_layout(n);
            self.touch_in(n, layer);
            self.mark_partial(layer);
            self.selection_grew(n);
        }
        if !gone.is_empty() {
            self.drop_source_gone();
            self.close_orphans();
        }
    }

    /// Whether the node of `child` is live and can become what `el` describes.
    fn goes_on_as(&self, child: &Kept, el: &El) -> bool {
        child.can_be(el) && self.is_live(child.id())
    }

    /// For each of `els` the child of the last description that goes on as it. Those with a key go by the key. The others
    /// go in their order: what is alike at the start and at the end stays, and the rest follows as far as it can.
    fn match_children(&self, before: &[Kept], els: &[El]) -> Vec<Option<usize>> {
        let mut matches = vec![None; els.len()];
        let mut by_key: FastMap<NonZeroU64, usize> = FastMap::default();
        for (i, child) in before.iter().enumerate() {
            if let Some(key) = child.key {
                by_key.entry(key).or_insert(i);
            }
        }
        for (el, found) in els.iter().zip(&mut matches) {
            let child = el.0.key.and_then(|key| by_key.remove(&key));
            *found = child.filter(|&i| self.goes_on_as(&before[i], el));
        }
        let old: Vec<usize> = (0..before.len()).filter(|&i| before[i].key.is_none()).collect();
        let new: Vec<usize> = (0..els.len()).filter(|&i| els[i].0.key.is_none()).collect();
        let fits = |i: usize, j: usize| self.goes_on_as(&before[old[i]], &els[new[j]]);
        let alike = |i: usize, j: usize| fits(i, j) && before[old[i]].looks_like(&els[new[j]]);
        let shorter = old.len().min(new.len());
        let (mut start, mut end) = (0, 0);
        if old.len() != new.len() {
            while start < shorter && alike(start, start) {
                start += 1;
            }
            while end < shorter - start && alike(old.len() - 1 - end, new.len() - 1 - end) {
                end += 1;
            }
        }
        (0..start).for_each(|k| matches[new[k]] = Some(old[k]));
        (1..=end).for_each(|k| matches[new[new.len() - k]] = Some(old[old.len() - k]));
        let mut next = start;
        for j in start..new.len() - end {
            if let Some(i) = (next..old.len() - end).find(|&i| fits(i, j)) {
                matches[new[j]] = Some(old[i]);
                next = i + 1;
            }
        }
        matches
    }
}
