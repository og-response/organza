//! An assistant that listens, thinks and answers: a ball that moves with a voice, a box to write in, and the steps of its
//! thoughts. It has no model behind it: it knows one answer, and the voice is a sum of waves.
//! Run with `cargo run --release -p organza-desktop --example assistant`. Press the ball to speak, or write and press Enter.
//! With `-- OUT.rgb` it shows no window: it moves a pointer over the page by itself and writes the frames, 60 a second, as
//! raw RGB pictures of 1920 by 1080, which `ffmpeg -f rawvideo -pix_fmt rgb24 -s 1920x1080 -r 60 -i OUT.rgb assistant.mp4`
//! makes a film of. `-- OUT.rgb dark` has the dark theme, as has the window with `dark` alone.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::{
    Cursor, FONT_SEMIBOLD, Icon, Image, ImageId, NodeId, Role, Slot, Ui, WindowOptions, div, icons, rgb, text,
};
use organza_widgets::{Attachment, Prompt, PromptBox, Theme, ThinkingSteps, Value, Voice};

/// The size of the page in logical pixels.
const SIZE: (f64, f64) = (1280., 720.);
/// How often the story goes on.
const BEAT: Duration = Duration::from_millis(50);

const SPOKEN: &str = "Make three slides out of this report";
const ANSWER: &str = "Here are three slides. The first shows that sales grew by 31 % in June, the second where that came from, \
                      and the third what it means for the summer. I left out the table on page four, as its sums do not add up.";

/// What the assistant does at a beat after it was asked.
enum Turn {
    Step(&'static str),
    Note(&'static str),
    Finish(&'static str),
}

const THOUGHTS: [(u32, Turn); 6] = [
    (2, Turn::Step("Reading report.pdf")),
    (28, Turn::Step("Looking for what changed")),
    (40, Turn::Note("Sales go up in June, and the sums on page four do not add up.")),
    (66, Turn::Step("Choosing three slides")),
    (96, Turn::Finish("Thought it through")),
    (100, Turn::Note("Sales go up in June, and the sums on page four do not add up.")),
];
/// The beat at which it begins to speak, and the beats that a word takes.
const SPEAKS: u32 = 102;
const WORD: u32 = 2;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let theme = if words.iter().any(|word| word == "dark") { dark() } else { light() };
    let options = WindowOptions { title: "Assistant".into(), width: SIZE.0, height: SIZE.1, ..Default::default() };
    #[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
    if let Some(path) = words.iter().find(|word| *word != "dark") {
        return film::write(path, &options, &theme).expect("a film");
    }
    organza_desktop::run(options, move |ui| {
        page(ui, &theme);
        Box::new(())
    })
}

fn light() -> Theme {
    Theme {
        background: rgb(0xf1efea),
        border: rgb(0xdcd8ce),
        text: rgb(0x1c1a17),
        muted: rgb(0x7d776b),
        accent: rgb(0x1c1a17),
        hover: rgb(0xf3f1ec),
        pressed: rgb(0xe6e2d9),
        focus: rgb(0xf0428f),
        radius: 12.,
        ..Theme::light()
    }
}

fn dark() -> Theme {
    Theme {
        background: rgb(0x100e14),
        surface: rgb(0x1d1a23),
        border: rgb(0x3a3544),
        text: rgb(0xf6f2fa),
        muted: rgb(0x9f97ad),
        accent: rgb(0xf6f2fa),
        on_accent: rgb(0x1d1a23),
        hover: rgb(0x2a2632),
        pressed: rgb(0x36313f),
        focus: rgb(0xff5ba0),
        radius: 12.,
        ..Theme::dark()
    }
}

/// The parts of the page that the story changes.
struct Assistant {
    theme: Theme,
    voice: Value<Voice>,
    level: Value<f32>,
    /// What it does, in words.
    says: Value<String>,
    ask: RefCell<Option<PromptBox>>,
    talk: Slot,
    clock: Slot,
    cover: ImageId,
    /// The steps and the answer to the question that was asked last.
    turn: RefCell<Option<(ThinkingSteps, Value<String>)>>,
    beat: Cell<u32>,
}

/// How loud a voice is at a beat: words with a breath between them.
fn loud(beat: u32) -> f32 {
    let t = beat as f32 * BEAT.as_secs_f32();
    let words = (t * 7.3).sin() * 0.5 + (t * 12.1 + 1.).sin() * 0.3 + (t * 3.1).sin() * 0.35;
    (0.45 + words * 0.6).clamp(0.04, 1.)
}

impl Assistant {
    fn ask(&self) -> PromptBox {
        self.ask.borrow().clone().expect("the page is made")
    }

    fn turn_to(&self, ui: &mut Ui, voice: Voice) {
        let says = match voice {
            Voice::Idle => "Press the ball to speak",
            Voice::Listening => "Listening",
            Voice::Thinking => "Thinking",
            Voice::Speaking => "Speaking",
        };
        self.voice.set(ui, voice);
        self.says.set(ui, says.to_string());
        if matches!(voice, Voice::Idle | Voice::Thinking) {
            self.level.set(ui, 0.);
        }
    }

    /// Begins to listen, or stops.
    fn press(self: &Rc<Self>, ui: &mut Ui) {
        match self.voice.get() {
            Voice::Idle => {
                self.turn_to(ui, Voice::Listening);
                self.go(ui);
            }
            Voice::Listening => self.rest(ui),
            Voice::Thinking | Voice::Speaking => {}
        }
    }

    fn attach(&self, ui: &mut Ui) {
        self.ask().attach(ui, Attachment::new(1, "report.pdf").note("1.2 MB").picture(self.cover));
    }

    /// Takes the question, and begins to think.
    fn asked(self: &Rc<Self>, ui: &mut Ui, prompt: Prompt) {
        let Some(talk) = self.talk.get() else { return };
        let (theme, steps, answer) = (&self.theme, self.theme.thinking_steps("Thinking"), Value::new(String::new()));
        let files = prompt.attachments.iter().map(|had| text(&*had.name).text_size(13.).opacity(0.7));
        let question = div()
            .flex_col()
            .gap(3.)
            .px(16.)
            .py(11.)
            .rounded(18.)
            .bg(theme.accent)
            .text_color(theme.on_accent)
            .children(files.collect::<Vec<_>>())
            .child(text(prompt.words));
        let said = theme.stream_text(&answer).px(8.).text_size(16.).line_height(26.).text_color(theme.text);
        ui.clear_children(talk);
        ui.append(talk, div().flex_row().justify_end().child(question));
        ui.append(talk, steps.el());
        ui.append(talk, said);
        self.turn.replace(Some((steps, answer)));
        self.ask().set_busy(ui, true);
        self.turn_to(ui, Voice::Thinking);
        self.go(ui);
    }

    fn rest(&self, ui: &mut Ui) {
        if let Some(clock) = self.clock.get() {
            ui.stop_timer(clock);
        }
        if let Some((steps, _)) = &*self.turn.borrow() {
            steps.finish(ui, "Stopped");
        }
        self.ask().set_busy(ui, false);
        self.turn_to(ui, Voice::Idle);
    }

    fn go(self: &Rc<Self>, ui: &mut Ui) {
        self.beat.set(0);
        self.wait(ui);
    }

    fn wait(self: &Rc<Self>, ui: &mut Ui) {
        let assistant = self.clone();
        if let Some(clock) = self.clock.get() {
            ui.after(clock, BEAT, move |ui, _| assistant.go_on(ui));
        }
    }

    /// Plays a beat of the story.
    fn go_on(self: &Rc<Self>, ui: &mut Ui) {
        let beat = self.beat.get() + 1;
        self.beat.set(beat);
        match self.voice.get() {
            Voice::Idle => return,
            Voice::Listening => {
                self.level.set(ui, loud(beat));
                let heard = SPOKEN.split_inclusive(' ').take(beat.saturating_sub(12) as usize / 7).collect::<String>();
                self.ask().set_words(ui, heard.trim_end());
                if heard.len() == SPOKEN.len() && beat % 7 == 6 {
                    return self.rest(ui);
                }
            }
            Voice::Thinking | Voice::Speaking => {
                let Some((steps, answer)) = self.turn.borrow().clone() else { return };
                for (_, turn) in THOUGHTS.iter().filter(|(at, _)| *at == beat) {
                    match turn {
                        Turn::Step(words) => steps.push(ui, words),
                        Turn::Note(words) => steps.note(ui, words),
                        Turn::Finish(words) => steps.finish(ui, words),
                    }
                }
                if beat == SPEAKS {
                    self.turn_to(ui, Voice::Speaking);
                }
                if beat >= SPEAKS {
                    self.level.set(ui, loud(beat));
                    let words = ((beat - SPEAKS) / WORD) as usize;
                    let so_far = ANSWER.split_inclusive(' ').take(words).collect::<String>();
                    let is_all = so_far.len() == ANSWER.len();
                    answer.set(ui, so_far);
                    if is_all {
                        return self.rest(ui);
                    }
                }
            }
        }
        self.wait(ui);
    }
}

/// The first page of a report, drawn small.
fn cover() -> Image {
    const SIDE: u32 = 96;
    let bar = |x: u32| [40, 58, 30, 70][(x / 18).min(3) as usize];
    let pixels = (0..SIDE * SIDE).flat_map(|i| {
        let (x, y) = (i % SIDE, i / SIDE);
        let in_bar = (12..84).contains(&x) && (x - 12) % 18 < 12 && y < 86 && y > 86 - bar(x - 12);
        let color: u32 = if in_bar { 0xff7a3d } else { 0x3a1a6b + (y / 3) * 0x010002 };
        [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255]
    });
    Image::new(SIDE, SIDE, pixels.collect::<Vec<u8>>()).expect("as many pixels as the size says")
}

/// Puts the assistant on the page.
fn page(ui: &mut Ui, theme: &Theme) {
    let plus = ui.add_icon(Icon::from_svg(icons::PLUS).expect("a valid icon"));
    let cover = ui.add_image(cover());
    let assistant = Rc::new(Assistant {
        theme: theme.clone(),
        voice: Value::new(Voice::Idle),
        level: Value::new(0.),
        says: Value::new("Press the ball to speak".to_string()),
        ask: RefCell::default(),
        talk: Slot::default(),
        clock: Slot::default(),
        cover,
        turn: RefCell::default(),
        beat: Cell::new(0),
    });

    let (sends, stops, attaches, drops) = (assistant.clone(), assistant.clone(), assistant.clone(), assistant.clone());
    let (model, tools) = (Value::new(0), theme.clone());
    let ask = theme
        .prompt_box("Ask anything", move |ui, prompt| sends.asked(ui, prompt))
        .on_stop(move |ui| stops.rest(ui))
        .on_files(move |ui, files| {
            for (key, file) in files.iter().enumerate() {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                drops.ask().attach(ui, Attachment::new(key as u64 + 2, name));
            }
        })
        .tools(move || {
            let attaches = attaches.clone();
            let plus = tools.icon_button(plus, "Attach the report").rounded_full().bg(tools.hover);
            let model = tools.select(&["Quick", "Thorough"], &model, |_, _| {}).access_label("Model");
            let row = div().flex_row().items_center().gap(8.);
            row.child(plus.on_click(move |ui, _| attaches.attach(ui))).child(model)
        });
    assistant.ask.replace(Some(ask.clone()));

    let pressed = assistant.clone();
    let names = ["Ready", "Listening", "Thinking", "Speaking"];
    let ball = div()
        .role(Role::Button)
        .access_label("Speak")
        .focusable()
        .cursor(Cursor::Pointer)
        .rounded_full()
        .focus_ring(theme.focus, 2., -8.)
        .child(theme.voice_bead(names, &assistant.voice, &assistant.level).size(400.))
        .on_click(move |ui, _: NodeId| pressed.press(ui));
    let says = theme.morph_text(&assistant.says).text_size(17.).text_color(theme.muted);
    let left = div().w(440.).flex_shrink_0().flex_col().items_center().justify_center().gap(4.).child(ball).child(says);

    let hello = text("What shall we make today?").text_size(30.).font_weight(FONT_SEMIBOLD).text_color(theme.text);
    let talk = div()
        .slot(&assistant.talk)
        .flex_1()
        .min_h_0()
        .flex_col()
        .justify_end()
        .gap(16.)
        .pb(22.)
        .child(div().px(8.).child(hello));
    let right = div().flex_1().min_w_0().flex_col().child(talk).child(ask.el());
    let page = div()
        .size_full()
        .bg(theme.background)
        .text_size(theme.text_size)
        .flex_row()
        .gap(36.)
        .px(56.)
        .py(48.)
        .child(left)
        .child(right)
        .child(div().slot(&assistant.clock).absolute().size(0.));
    ui.append(ui.root(), page);
}

/// A film of the page, for those who only want to see it.
#[cfg(not(any(target_os = "wasi", target_os = "ios", target_os = "android")))]
mod film {
    use std::fs::File;
    use std::io::{self, BufWriter, Write};

    use organza::{Canvas, Color, Event, Point, Slot, WindowOptions, canvas, point};
    use organza_desktop::Headless;
    use organza_widgets::Theme;

    /// The seconds of the film.
    const LONG: f32 = 22.;

    /// Where the pointer goes: the second it gets there, the place, and whether it presses.
    const STOPS: [(f32, f32, f32, bool); 8] = [
        (0., 640., 640., false),
        (1.4, 583., 632., true),
        (2.8, 276., 340., true),
        (3.8, 330., 520., false),
        (6.9, 1199., 632., true),
        (8.2, 1120., 420., false),
        (19.6, 640., 380., false),
        (22., 640., 380., false),
    ];

    /// Writes the frames to the file at `path`, with one and a half device pixels to a logical one.
    pub fn write(out: &str, options: &WindowOptions, theme: &Theme) -> io::Result<()> {
        let hand = Slot::default();
        let mut app = Headless::new(options, 1.5, |ui| {
            super::page(ui, theme);
            let arrow = [point(0., 0.), point(0., 17.), point(4.2, 13.2), point(12., 12.)];
            let arrow = move |c: &mut Canvas| {
                for (grown, ink) in [(1.5, Color::WHITE), (0., Color::BLACK)] {
                    let [tip, foot, notch, wing] = arrow;
                    c.quad([tip, foot, notch, wing], ink);
                    c.polyline(&[tip, foot, notch, wing, tip], 1. + 2. * grown, ink);
                }
            };
            let arrow = canvas(arrow).slot(&hand).absolute().left(0.).top(0.).size(20.).ignore_pointer();
            ui.append(ui.root(), arrow);
            Box::new(())
        })?;
        let mut out = BufWriter::new(File::create(out)?);
        for frame in 0..(LONG * 60.) as u32 {
            let now = frame as f32 / 60.;
            let next = STOPS.iter().position(|stop| stop.0 > now).unwrap_or(STOPS.len() - 1).max(1);
            let (from, to) = (STOPS[next - 1], STOPS[next]);
            // It stays where it is, and goes just in time.
            let t = (1. - (to.0 - now) / (to.0 - from.0).min(0.9)).clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let pos: Point = point(from.1 + (to.1 - from.1) * t, from.2 + (to.2 - from.2) * t);
            app.ui().dispatch(Event::MouseMove { pos });
            if let Some(hand) = hand.get() {
                app.ui().set_paint(hand, |p| p.transform.translate = pos);
            }
            // It presses in the last frame before it goes on.
            if to.3 && frame + 1 == (to.0 * 60.).round() as u32 {
                app.ui().dispatch(Event::MouseDown { pos });
                app.ui().dispatch(Event::MouseUp { pos });
            }
            app.frame();
            for pixel in app.pixels()?.as_chunks::<4>().0 {
                out.write_all(&[pixel[2], pixel[1], pixel[0]])?;
            }
        }
        out.flush()
    }
}
