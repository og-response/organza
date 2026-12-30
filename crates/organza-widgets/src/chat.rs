//! The messages of a chat under each other, which stay at the newest one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Display, LengthPercentage, LengthPercentageAuto};
use organza::{
    Canvas, Color, Cursor, El, FONT_SEMIBOLD, ImageId, Lasting, Local, Role, Slot, Ui, canvas, div, point, text,
};

use crate::Theme;
use crate::callback::Callback;
use crate::select::chevron;

/// The side of the picture of an author.
const PICTURE: f32 = 32.;
/// The most width of a message, as a share of the chat's.
const WIDTH: f32 = 0.75;
/// The space over a message of another author than the one before, and of the same one.
const APART: f32 = 14.;
const JOINED: f32 = 3.;
/// The space around the messages.
const AROUND: f32 = 16.;
/// The size of a time and of a name, as a share of the theme's.
const SMALL: f32 = 0.8;
/// How near the newest message counts as being there, in logical pixels.
const NEAR: f32 = 24.;
/// How near the oldest message the app is asked for older ones, as a share of the height that shows.
const SOON: f32 = 0.5;
/// The side of the button that goes to the newest message, and how long the way takes.
const BUTTON: f32 = 36.;
const GLIDE: Duration = Duration::from_millis(220);

/// A message of a [`Chat`].
pub struct ChatMessage {
    /// Who wrote it. None for the user.
    author: Option<String>,
    words: String,
    time: String,
    picture: Option<ImageId>,
    parts: Vec<El>,
}

impl ChatMessage {
    fn new(author: Option<String>, words: String) -> ChatMessage {
        ChatMessage { author, words, time: String::new(), picture: None, parts: Vec::new() }
    }

    /// A message of the user, at the right. Empty words take no room, for one that is a picture alone.
    pub fn own(words: impl Into<String>) -> ChatMessage {
        ChatMessage::new(None, words.into())
    }

    /// A message of someone else, at the left, with the name of the `author`
    /// over it and their first letters beside it. Of several in a row by one
    /// author only the first has them.
    pub fn by(author: impl Into<String>, words: impl Into<String>) -> ChatMessage {
        ChatMessage::new(Some(author.into()), words.into())
    }

    /// When it was written, such as "10:32", in small letters at its end.
    pub fn time(mut self, words: impl Into<String>) -> ChatMessage {
        self.time = words.into();
        self
    }

    /// The picture of the author, in the place of the first letters.
    pub fn picture(mut self, picture: ImageId) -> ChatMessage {
        self.picture = Some(picture);
        self
    }

    /// Adds something under the words: a picture, a file, some code, or a text
    /// that the app changes while the answer comes. It may grow, and the chat
    /// stays at its end.
    pub fn child(mut self, part: impl Into<El>) -> ChatMessage {
        self.parts.push(part.into());
        self
    }
}

/// The words of a [`Chat`], for an app in another language.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatOptions {
    /// What a screen reader calls the author of the user's own messages.
    pub you: String,
    /// The name of the button that goes to the newest message.
    pub to_end: String,
}

impl Default for ChatOptions {
    fn default() -> ChatOptions {
        ChatOptions { you: "You".to_string(), to_end: "To the newest message".to_string() }
    }
}

/// A message on the page.
struct Line {
    author: Option<String>,
    row: Slot,
    /// The name and the picture, which show with the first of several messages by one author.
    name: Slot,
    picture: Slot,
}

impl Line {
    /// Draws the message as the first of its author, or as one that goes on.
    fn show_first(&self, ui: &mut Ui, is_first: bool) {
        for slot in [&self.name, &self.picture] {
            if let Some(node) = slot.get() {
                ui.set_style(node, |s| s.display = if is_first { Display::Flex } else { Display::None });
            }
        }
        if let Some(row) = self.row.get() {
            ui.set_style(row, |s| s.padding.top = LengthPercentage::Length(if is_first { APART } else { JOINED }));
        }
    }
}

struct State {
    theme: Theme,
    options: ChatOptions,
    view: Slot,
    column: Slot,
    typing: Slot,
    said: Slot,
    button: Slot,
    count: Slot,
    /// The messages that are not on the page yet, because the chat is not.
    waiting: RefCell<Vec<ChatMessage>>,
    lines: RefCell<Vec<Line>>,
    /// Who writes now, as words.
    typed: RefCell<String>,
    /// Whether the newest message shows, and goes on to when more come.
    is_at_end: Cell<bool>,
    /// The width and the height of the view, and the height of the messages, when they were laid out last.
    sizes: Cell<(f32, f32, f32)>,
    /// How many messages came since the user left the end.
    unread: Cell<usize>,
    /// The height of the messages when the app was asked for older ones.
    asked: Cell<f32>,
    on_top: RefCell<Option<Callback<()>>>,
}

/// The messages of a chat. Make it with [`Theme::chat`], put its [`Chat::el`]
/// on the page and keep it, as in the state of a view: a clone is the same chat.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{ChatMessage, Theme};
///
/// let chat = Theme::light().chat([ChatMessage::by("Ada", "Are you there?").time("10:32")]);
/// let page = div().size_full().flex_col().child(chat.el().flex_1());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// chat.push(&mut ui, ChatMessage::own("Here I am").time("10:33"));
/// chat.set_typing(&mut ui, "Ada writes …");
/// ```
#[derive(Clone)]
pub struct Chat(Rc<State>);

impl Theme {
    /// The messages of a chat, the oldest first, in a box that scrolls. It
    /// starts at the newest one and stays there while messages come and grow.
    /// Once the user scrolls up it stays where they read, and a button shows how
    /// many came since and goes to the newest. The text of the messages can be
    /// selected. The field to write in is for the app, such as a
    /// [`Theme::text_area`] with `enter_submits` under it. See [`Chat`].
    pub fn chat(&self, messages: impl IntoIterator<Item = ChatMessage>) -> Chat {
        self.chat_with(messages, ChatOptions::default())
    }

    /// The same with other words, for an app in another language.
    pub fn chat_with(&self, messages: impl IntoIterator<Item = ChatMessage>, options: ChatOptions) -> Chat {
        Chat(Rc::new(State {
            theme: self.clone(),
            options,
            view: Slot::default(),
            column: Slot::default(),
            typing: Slot::default(),
            said: Slot::default(),
            button: Slot::default(),
            count: Slot::default(),
            waiting: RefCell::new(messages.into_iter().collect()),
            lines: RefCell::default(),
            typed: RefCell::default(),
            is_at_end: Cell::new(true),
            sizes: Cell::default(),
            unread: Cell::new(0),
            asked: Cell::new(0.),
            on_top: RefCell::new(None),
        }))
    }
}

impl Chat {
    /// Calls `f` when the user comes near the oldest message, for the app to add older ones with [`Chat::add_older`].
    /// It is called again once there are more. Call it before the chat is on the page.
    pub fn on_top(self, mut f: impl FnMut(&mut Ui) + 'static) -> Chat {
        *self.0.on_top.borrow_mut() = Some(Callback::new(move |ui, ()| f(ui)));
        self
    }

    /// The chat for the page. It has one place there, and the app gives it a height. Give it an `access_label`, such
    /// as "Chat with Ada".
    pub fn el(&self) -> El {
        let (state, theme) = (&self.0, &self.0.theme);
        let shared = Local::of(state);
        let (fits, scrolls, jumps) = (shared.clone(), shared.clone(), shared.clone());
        let typed = state.typed.borrow().clone();
        let typing = text(&*typed)
            .slot(&state.typing)
            .role(Role::Status)
            .flex_shrink_0()
            .pt(APART)
            .pl(PICTURE + 8.)
            .text_size(theme.text_size * SMALL)
            .text_color(theme.muted)
            .when(typed.is_empty(), El::hidden);
        // What a screen reader says when a message comes. It takes no room and draws nothing.
        let said = text("").slot(&state.said).role(Role::Status).absolute().size(1.).overflow_hidden().opacity(0.);
        let column = div().slot(&state.column).flex_col().flex_shrink_0().selectable().keep_children();
        let view = div()
            .slot(&state.view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .child(div().flex_col().flex_shrink_0().px(AROUND).pb(AROUND).child(column).child(typing))
            .on_scroll_metrics(move |ui, _, _| fits.get().fit(ui))
            .on_scroll(move |ui, _| scrolls.get().scrolled(ui))
            .on_wheel(|ui, view, _| {
                ui.stop_animation(view);
                false
            });
        let count = text(state.count_words())
            .slot(&state.count)
            .access_hidden()
            .text_size(theme.text_size * SMALL)
            .font_weight(FONT_SEMIBOLD)
            .when(state.unread.get() == 0, El::hidden);
        let ink = theme.text;
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink)).w(12.).h(7.);
        let button = div()
            .slot(&state.button)
            .role(Role::Button)
            .access_label(&*state.options.to_end)
            .focusable()
            .cursor(Cursor::Pointer)
            .absolute()
            .right(AROUND)
            .bottom(AROUND)
            .flex_row()
            .items_center()
            .justify_center()
            .gap(6.)
            .h(BUTTON)
            .min_w(BUTTON)
            .px(10.)
            .rounded(BUTTON / 2.)
            .bg(theme.surface)
            .hover_bg(theme.hover)
            .active_bg(theme.pressed)
            .border(1.)
            .border_color(theme.border)
            .focus_ring(theme.focus, 2., 2.)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .text_color(theme.text)
            .when(state.is_at_end.get(), El::hidden)
            .child(count)
            .child(arrow)
            .on_click(move |ui, _| jumps.get().glide(ui));
        div()
            .local(&shared)
            .role(Role::Group)
            .relative()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .child(theme.thumbed(&state.view, view).flex_1().min_w_0().min_h_0())
            .child(button)
            .child(said)
    }

    /// Adds `message` at the end. After one of the user's own the chat goes to its end, wherever it was.
    pub fn push(&self, ui: &mut Ui, message: ChatMessage) {
        let state = &self.0;
        let said = message.author.as_ref().filter(|_| !message.words.is_empty());
        if let (Some(author), Some(node)) = (said, state.said.get()) {
            ui.set_text(node, &format!("{author}: {}", message.words));
        }
        let is_own = message.author.is_none();
        state.waiting.borrow_mut().push(message);
        state.flush(ui);
        if is_own {
            state.set_at_end(ui, true);
            state.follow(ui);
        } else if !state.is_at_end.get() {
            state.unread.set(state.unread.get() + 1);
            state.show_count(ui);
        }
    }

    /// Adds `messages`, the oldest first, before those that are there. What the user reads stays where it is.
    pub fn add_older(&self, ui: &mut Ui, messages: impl IntoIterator<Item = ChatMessage>) {
        let state = &self.0;
        let Some(column) = state.column.get().filter(|_| state.waiting.borrow().is_empty()) else {
            state.waiting.borrow_mut().splice(0..0, messages);
            return;
        };
        let height = |ui: &Ui| ui.layout_size(column).map_or(0., |size| size.h);
        // What came just now is not to count as older.
        ui.layout();
        let before = height(ui);
        let mut lines = Vec::new();
        for message in messages {
            let is_first = lines.last().is_none_or(|last: &Line| last.author != message.author);
            let (line, el) = state.line(message, is_first);
            ui.insert(column, lines.len(), el);
            lines.push(line);
        }
        if let (Some(last), Some(next)) = (lines.last(), state.lines.borrow().first()) {
            next.show_first(ui, last.author != next.author);
        }
        state.lines.borrow_mut().splice(0..0, lines);
        ui.layout();
        if let Some(view) = state.view.get().filter(|_| !state.is_at_end.get()) {
            let at = ui.scroll_y(view).unwrap_or(0.);
            ui.scroll_to(view, at + height(ui) - before);
        }
    }

    /// Takes all messages away, for another chat in this place.
    pub fn clear(&self, ui: &mut Ui) {
        let state = &self.0;
        state.waiting.borrow_mut().clear();
        state.lines.borrow_mut().clear();
        state.asked.set(0.);
        if let Some(column) = state.column.get() {
            ui.clear_children(column);
        }
        if let Some(said) = state.said.get() {
            ui.set_text(said, "");
        }
        state.set_at_end(ui, true);
        self.set_typing(ui, "");
    }

    /// Shows `words` under the messages, such as "Ada writes …", which a screen reader says too. Empty words show
    /// nothing.
    pub fn set_typing(&self, ui: &mut Ui, words: &str) {
        self.0.typed.replace(words.to_string());
        if let Some(typing) = self.0.typing.get() {
            ui.set_text(typing, words);
            ui.set_style(typing, |s| s.display = if words.is_empty() { Display::None } else { Display::Block });
        }
    }

    /// Goes to the newest message.
    pub fn scroll_to_end(&self, ui: &mut Ui) {
        self.0.set_at_end(ui, true);
        self.0.follow(ui);
    }

    /// How many messages there are.
    pub fn len(&self) -> usize {
        self.0.waiting.borrow().len() + self.0.lines.borrow().len()
    }

    /// Whether there are no messages, so that the app can show an [`Theme::empty_state`] there.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl State {
    /// Puts the messages that wait on the page.
    fn flush(&self, ui: &mut Ui) {
        let Some(column) = self.column.get() else { return };
        for message in self.waiting.take() {
            let is_first = self.lines.borrow().last().is_none_or(|last| last.author != message.author);
            let (line, el) = self.line(message, is_first);
            ui.append(column, el);
            self.lines.borrow_mut().push(line);
        }
    }

    /// Goes on to the newest message when something has come or grown, or the chat has another size.
    fn fit(&self, ui: &mut Ui) {
        self.flush(ui);
        let Some(m) = self.view.get().and_then(|view| ui.scroll_metrics(view)) else { return };
        let sizes = (m.view.w, m.view.h, m.content.h);
        if self.sizes.replace(sizes) != sizes && self.is_at_end.get() {
            self.follow(ui);
        }
    }

    /// Shows the end of what is laid out.
    fn follow(&self, ui: &mut Ui) {
        if let Some((view, m)) = self.view.get().and_then(|view| Some((view, ui.scroll_metrics(view)?))) {
            ui.stop_animation(view);
            ui.scroll_to(view, m.content.h);
        }
    }

    /// Goes to the newest message in a moment.
    fn glide(&self, ui: &mut Ui) {
        let Some(view) = self.view.get() else { return };
        let from = ui.scroll_y(view).unwrap_or(0.);
        ui.animate(view, GLIDE, move |ui, view, done| {
            // More may come on the way.
            let end = ui.scroll_metrics(view).map_or(0., |m| m.content.h - m.view.h);
            ui.scroll_to(view, from + (end - from) * done);
        });
    }

    fn scrolled(&self, ui: &mut Ui) {
        let Some(m) = self.view.get().and_then(|view| ui.scroll_metrics(view)) else { return };
        if self.sizes.get() == (m.view.w, m.view.h, m.content.h) {
            self.set_at_end(ui, m.content.h - m.view.h - m.offset.y <= NEAR);
        }
        let is_near = !self.is_at_end.get() && m.offset.y < m.view.h * SOON;
        if is_near && self.asked.replace(m.content.h) != m.content.h {
            let on_top = self.on_top.borrow();
            if let Some(on_top) = &*on_top {
                on_top.call(ui, ());
            }
        }
    }

    fn set_at_end(&self, ui: &mut Ui, is_at_end: bool) {
        if self.is_at_end.replace(is_at_end) == is_at_end {
            return;
        }
        if is_at_end {
            self.unread.set(0);
            self.show_count(ui);
        }
        if let Some(button) = self.button.get() {
            ui.set_style(button, |s| s.display = if is_at_end { Display::None } else { Display::Flex });
        }
    }

    /// The number of the messages that came since the user left the end.
    fn count_words(&self) -> String {
        self.unread.get().to_string()
    }

    fn show_count(&self, ui: &mut Ui) {
        if let Some(count) = self.count.get() {
            ui.set_text(count, &self.count_words());
            let is_shown = self.unread.get() > 0;
            ui.set_style(count, |s| s.display = if is_shown { Display::Block } else { Display::None });
        }
    }

    /// The nodes of a message, which is the first one of its author or goes on.
    fn line(&self, message: ChatMessage, is_first: bool) -> (Line, El) {
        let theme = &self.theme;
        let ChatMessage { author, words, time, picture, parts } = message;
        let is_own = author.is_none();
        let line = Line { author, row: Slot::default(), name: Slot::default(), picture: Slot::default() };
        let (fill, ink, soft, edge) = if is_own {
            (theme.accent, theme.on_accent, theme.on_accent.opacity(0.75), theme.accent)
        } else {
            (theme.surface, theme.text, theme.muted, theme.border)
        };
        let small = theme.text_size * SMALL;
        let who = line.author.as_deref().unwrap_or(&self.options.you);
        let label = if time.is_empty() { who.to_string() } else { format!("{who}, {time}") };
        let has_parts = !parts.is_empty();
        let words = (!words.is_empty()).then(|| text(words).min_w_0().text_size(theme.text_size).text_color(ink));
        // The row says it to a screen reader.
        let time = (!time.is_empty()).then(|| {
            let time = text(time).access_hidden().unselectable().flex_shrink_0().tabular_numbers();
            time.whitespace_nowrap().text_size(small).text_color(soft)
        });
        let bubble = div()
            .min_w_0()
            .style(|s| s.max_size.width = LengthPercentageAuto::Percent(1.))
            .px(12.)
            .py(8.)
            .rounded(theme.radius + 6.)
            .bg(fill)
            .border(1.)
            .border_color(edge)
            .text_color(ink);
        let bubble = if has_parts {
            let time = time.map(|time| div().flex_row().justify_end().child(time));
            bubble.flex_col().gap(6.).children(words).children(parts).children(time)
        } else {
            // The time stands after short words, and under those that fill the line.
            let words = words.map(|words| words.flex_grow());
            bubble.flex_row().flex_wrap().items_end().justify_end().gap_x(10.).children(words).children(time)
        };
        let name = line.author.as_deref().map(|author| {
            text(author)
                .slot(&line.name)
                .access_hidden()
                .unselectable()
                .pl(2.)
                .text_size(small)
                .font_weight(FONT_SEMIBOLD)
                .text_color(theme.muted)
                .when(!is_first, El::hidden)
        });
        let beside = line.author.as_deref().map(|author| {
            let avatar = theme.avatar(author, picture).size(PICTURE).slot(&line.picture).access_hidden();
            div().flex_shrink_0().w(PICTURE).child(avatar.when(!is_first, El::hidden))
        });
        let body = div()
            .flex_col()
            .min_w_0()
            .gap(4.)
            .style(|s| s.max_size.width = LengthPercentageAuto::Percent(WIDTH))
            .children(name)
            .child(bubble);
        let body = if is_own { body.items_end() } else { body.items_start() };
        let row = div()
            .slot(&line.row)
            .role(Role::Group)
            .access_label(label)
            .flex_row()
            .flex_shrink_0()
            .gap(8.)
            .pt(if is_first { APART } else { JOINED })
            .when(is_own, El::justify_end)
            .children(beside)
            .child(body);
        (line, row)
    }
}

impl Lasting for State {
    /// Another chat has other messages, which are its own nodes.
    fn fits(&self, next: &Self) -> bool {
        std::ptr::eq(self, next)
    }

    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}

#[cfg(test)]
mod tests {
    use organza::{Event, NodeId, View};

    use super::*;
    use crate::test_support::*;

    /// A page of 400 by 300 with `chat` on it.
    fn page(chat: &Chat) -> Ui {
        let mut ui = ui_with(chat.el().size_full());
        ui.prepare();
        ui
    }

    fn many(count: usize) -> Vec<ChatMessage> {
        (0..count).map(|i| ChatMessage::by("Ada", format!("message {i}")).time("10:32")).collect()
    }

    fn view(chat: &Chat) -> NodeId {
        chat.0.view.get().unwrap()
    }

    fn rows(ui: &Ui, chat: &Chat) -> Vec<NodeId> {
        ui.children(chat.0.column.get().unwrap())
    }

    /// How far the end of the messages is below the view.
    fn below(ui: &Ui, chat: &Chat) -> f32 {
        let m = ui.scroll_metrics(view(chat)).unwrap();
        m.content.h - m.view.h - m.offset.y
    }

    fn wheel(ui: &mut Ui, chat: &Chat, by: f32) {
        let pos = centre(ui, view(chat));
        ui.dispatch(Event::Scroll { pos, delta: point(0., by) });
        ui.prepare();
    }

    fn button(ui: &Ui) -> Option<NodeId> {
        ui.access_tree().into_iter().find(|n| n.role == Role::Button).map(|n| n.id)
    }

    #[test]
    fn it_starts_at_the_newest_message_and_stays_there_while_more_come_and_grow() {
        let chat = Theme::light().chat(many(30));
        let mut ui = page(&chat);
        assert_eq!((chat.len(), rows(&ui, &chat).len(), below(&ui, &chat), button(&ui)), (30, 30, 0., None));
        let answer = Slot::default();
        chat.push(&mut ui, ChatMessage::by("Bob", "").child(text("One").slot(&answer)));
        ui.prepare();
        assert_eq!(below(&ui, &chat), 0.);
        ui.set_text(answer.get().unwrap(), &"many words ".repeat(60));
        ui.prepare();
        assert_eq!((below(&ui, &chat), button(&ui)), (0., None));
        ui.set_viewport(organza::size(300., 200.), 1.);
        ui.prepare();
        assert_eq!((below(&ui, &chat), ui.wants_frame(), ui.next_wake()), (0., false, None));
    }

    #[test]
    fn who_reads_above_stays_there_and_a_button_counts_and_goes_to_the_end() {
        let chat = Theme::light().chat(many(30));
        let mut ui = page(&chat);
        wheel(&mut ui, &chat, -200.);
        let at = ui.scroll_y(view(&chat));
        chat.push(&mut ui, ChatMessage::by("Bob", "One"));
        chat.push(&mut ui, ChatMessage::by("Bob", "Two"));
        ui.prepare();
        assert_eq!((ui.scroll_y(view(&chat)), ui.text(chat.0.count.get().unwrap())), (at, Some("2")));
        let go = button(&ui).expect("a button to the end");
        click_on(&mut ui, go);
        settle(&mut ui);
        assert_eq!((below(&ui, &chat), button(&ui), chat.0.unread.get()), (0., None, 0));
        // By the wheel it is the same.
        wheel(&mut ui, &chat, -100.);
        assert!(button(&ui).is_some());
        wheel(&mut ui, &chat, 90.);
        assert!(button(&ui).is_none(), "near the end counts as there");
    }

    #[test]
    fn an_own_message_goes_to_the_end_from_anywhere() {
        let chat = Theme::light().chat(many(30));
        let mut ui = page(&chat);
        wheel(&mut ui, &chat, -300.);
        chat.push(&mut ui, ChatMessage::own("Here"));
        ui.prepare();
        assert_eq!((below(&ui, &chat), button(&ui)), (0., None));
    }

    #[test]
    fn only_the_first_of_several_messages_by_one_author_has_the_name() {
        let theme = Theme::light();
        let chat =
            theme.chat([ChatMessage::by("Ada", "One"), ChatMessage::by("Ada", "Two"), ChatMessage::own("Three")]);
        let mut ui = page(&chat);
        chat.push(&mut ui, ChatMessage::by("Ada", "Four"));
        chat.push(&mut ui, ChatMessage::by("Bob", "Five"));
        ui.prepare();
        let named = |ui: &Ui| {
            let lines = chat.0.lines.borrow();
            let shows = |slot: &Slot| slot.get().and_then(|name| ui.bounds(name)).is_some_and(|b| b.h > 0.);
            lines.iter().map(|line| shows(&line.name) && shows(&line.picture)).collect::<Vec<_>>()
        };
        assert_eq!(named(&ui), [true, false, false, true, true]);
        chat.add_older(&mut ui, [ChatMessage::by("Bob", "Minus one"), ChatMessage::by("Ada", "Zero")]);
        ui.prepare();
        assert_eq!(named(&ui), [true, true, false, false, false, true, true]);
    }

    #[test]
    fn own_messages_are_at_the_right_and_none_is_wider_than_three_quarters() {
        let long = "word ".repeat(80);
        let chat =
            Theme::light().chat([ChatMessage::by("Ada", &*long).time("10:32"), ChatMessage::own("Hi").time("10:33")]);
        let ui = page(&chat);
        let bubble = |row: usize| {
            let row = rows(&ui, &chat)[row];
            let body = *ui.children(row).last().unwrap();
            ui.bounds(*ui.children(body).last().unwrap()).unwrap()
        };
        let row = ui.bounds(rows(&ui, &chat)[0]).unwrap();
        assert!(bubble(0).w <= row.w * WIDTH + 0.5 && bubble(0).h > 100.);
        assert!((bubble(1).right() - row.right()).abs() < 0.5 && bubble(1).w < 120.);
    }

    #[test]
    fn older_messages_come_above_and_what_the_user_reads_stays() {
        let log = Log::default();
        let mut asked = logging(&log);
        let chat = Theme::light().chat(many(30)).on_top(move |ui| asked(ui, ()));
        let mut ui = page(&chat);
        assert!(log.borrow().is_empty());
        wheel(&mut ui, &chat, -10_000.);
        wheel(&mut ui, &chat, 20.);
        assert_eq!(log.borrow().len(), 1, "once for each height");
        let second = rows(&ui, &chat)[1];
        let before = ui.bounds(second).unwrap().y;
        chat.add_older(&mut ui, many(10));
        ui.prepare();
        assert_eq!((rows(&ui, &chat).len(), rows(&ui, &chat)[11]), (40, second));
        assert!((ui.bounds(second).unwrap().y - before).abs() < 0.5);
        wheel(&mut ui, &chat, -10_000.);
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn a_screen_reader_hears_who_wrote_and_what_comes() {
        let chat = Theme::light().chat([ChatMessage::by("Ada", "One").time("10:32"), ChatMessage::own("Two")]);
        let mut ui = page(&chat);
        let heard = |ui: &Ui, role| {
            let tree = ui.access_tree().into_iter().filter(|n| n.role == role && !n.label.is_empty());
            tree.map(|n| n.label).collect::<Vec<_>>()
        };
        assert_eq!(heard(&ui, Role::Group), ["Ada, 10:32", "You"]);
        assert_eq!((heard(&ui, Role::Text), heard(&ui, Role::Status).len()), (vec!["One".into(), "Two".into()], 0));
        chat.push(&mut ui, ChatMessage::by("Bob", "Three"));
        chat.set_typing(&mut ui, "Ada writes …");
        ui.prepare();
        assert_eq!(heard(&ui, Role::Status), ["Ada writes …", "Bob: Three"]);
        chat.push(&mut ui, ChatMessage::own("Four"));
        chat.set_typing(&mut ui, "");
        ui.prepare();
        assert_eq!(heard(&ui, Role::Status), ["Bob: Three"], "the user knows what they wrote");
    }

    #[test]
    fn it_can_be_filled_before_it_is_on_the_page_and_emptied_for_another_chat() {
        let chat = Theme::light().chat([]);
        assert!(chat.is_empty());
        let mut ui = ui_with(div());
        chat.push(&mut ui, ChatMessage::by("Ada", "Two"));
        chat.add_older(&mut ui, [ChatMessage::by("Ada", "One")]);
        chat.set_typing(&mut ui, "Ada writes …");
        let place = widget(&ui);
        ui.append(place, chat.el().h(200.));
        ui.prepare();
        ui.prepare();
        let words = |ui: &Ui| {
            let texts = ui.access_tree().into_iter().filter(|n| n.role == Role::Text);
            texts.map(|n| n.label).collect::<Vec<_>>()
        };
        assert_eq!(words(&ui), ["One", "Two"]);
        chat.clear(&mut ui);
        ui.prepare();
        assert!(chat.is_empty() && words(&ui).is_empty());
        assert!(ui.access_tree().iter().all(|n| n.role != Role::Status || n.label.is_empty()));
        chat.push(&mut ui, ChatMessage::by("Ada", "Three"));
        ui.prepare();
        assert_eq!(words(&ui), ["Three"]);
    }

    #[test]
    fn a_view_that_draws_the_same_chat_again_keeps_its_messages_and_its_place() {
        let chat = Theme::light().chat(many(30));
        let shown = chat.clone();
        let view_of = View::new(0, move |_: &i32, _: &View<i32>| div().size_full().child(shown.el().size_full()));
        let mut ui = ui_with(view_of.el());
        ui.prepare();
        wheel(&mut ui, &chat, -200.);
        chat.push(&mut ui, ChatMessage::by("Bob", "New"));
        ui.prepare();
        let (at, row) = (ui.scroll_y(view(&chat)), rows(&ui, &chat)[0]);
        view_of.update(&mut ui, |n| *n += 1);
        ui.prepare();
        assert_eq!((ui.scroll_y(view(&chat)), rows(&ui, &chat)[0], rows(&ui, &chat).len()), (at, row, 31));
        assert!(button(&ui).is_some());
    }
}
