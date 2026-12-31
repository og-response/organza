use std::sync::mpsc::{Sender, channel};

use organza::text::FakeText;
use organza::{El, MenuItem, Overlay, WindowOptions, div, size, text, text_input};

use super::*;

/// A page of 200 by 100 with a driver, whose frames run at 60 Hz of a clock of its own.
struct Page {
    ui: Ui,
    app: Box<dyn App>,
    menus: Vec<Menu>,
    driver: Driver,
    requests: Sender<String>,
    answers: Rc<RefCell<Vec<Json>>>,
    now: Instant,
}

fn page(el: El) -> Page {
    let ui = Ui::new(Box::new(FakeText::default()), size(200., 100.), 2., el);
    let (requests, receiver) = channel();
    let answers = Rc::new(RefCell::new(Vec::new()));
    let given = answers.clone();
    let driver = Driver::new(receiver, move |answer| given.borrow_mut().push(answer.clone()), true);
    Page { ui, app: Box::new(()), menus: Vec::new(), driver, requests, answers, now: Instant::now() }
}

impl Page {
    fn frame(&mut self) {
        self.now += Duration::from_millis(16);
        self.ui.start_frame(self.now);
        let mut driven = Driven { app: self.app.as_mut(), menus: &self.menus };
        self.driver.step(&mut self.ui, &mut driven, self.now);
        self.ui.prepare();
        if self.ui.wants_picture() {
            // Each pixel says where it is.
            let pixels = (0..200 * 400).flat_map(|at| [0, (at / 400) as u8, (at % 400 / 2) as u8, 255]).collect();
            self.ui.answer_pictures::<String>((400, 200), Ok(pixels));
        }
    }

    /// The answer to a request, which is JSON without its braces.
    fn ask(&mut self, request: &str) -> Json {
        self.requests.send(format!("{{\"id\":7,{request}}}")).expect("the driver listens");
        for _ in 0..5000 {
            self.frame();
            if let Some(answer) = self.answers.borrow_mut().pop() {
                assert_eq!(answer.get("id"), Some(&Json::Number(7.)));
                return answer;
            }
        }
        panic!("no answer to {request}");
    }

    /// The text of an answer to a request that is to go well.
    fn said(&mut self, request: &str) -> String {
        let answer = self.ask(request);
        assert!(answer.get("ok").is_some_and(Json::is_true), "{request}: {answer}");
        answer.get("text").and_then(Json::text).expect("a text").to_string()
    }

    /// The text of an answer to a request that is to fail.
    fn refused(&mut self, request: &str) -> String {
        let answer = self.ask(request);
        assert_eq!(answer.get("ok"), Some(&Json::Bool(false)), "{request}: {answer}");
        answer.get("text").and_then(Json::text).expect("a text").to_string()
    }
}

type Seen = Rc<RefCell<Vec<String>>>;

fn button(label: &str, seen: &Seen) -> El {
    let (label, seen) = (label.to_string(), seen.clone());
    div().w(80.).h(20.).child(text(label.clone())).on_click(move |ui, _| {
        let held = if ui.modifiers().shift { " with shift" } else { "" };
        seen.borrow_mut().push(format!("{label}{held}"));
    })
}

#[test]
fn a_click_goes_to_what_is_named_and_the_answer_says_what_changed() {
    let seen = Seen::default();
    let rows = (0..10).map(|n| text(format!("Row {n}")).h(5.));
    let count = text("None").h(10.);
    let slot = organza::Slot::default();
    let words = slot.clone();
    let add = div().w(80.).h(20.).child(text("Add one")).on_click(move |ui, _| {
        if let Some(id) = words.get() {
            ui.set_text(id, "One");
        }
    });
    let mut page =
        page(div().flex_col().child(count.slot(&slot)).child(add).child(button("Add more", &seen)).children(rows));
    let whole = page.said("\"do\":\"page\"");
    assert!(whole.starts_with("- text \"None\" [e1]\n- button \"Add one\" [e2]\n"), "{whole}");

    let said = page.said("\"do\":\"click\",\"target\":\"e2\"");
    assert_eq!(
        said,
        "Clicked button \"Add one\" [e2].\nWhat changed on the page:\n- text \"None\" [e1]\n+ text \"One\" [e1]\n"
    );
    // By its name, whatever the case, and the whole name comes before a part of it.
    page.said("\"do\":\"click\",\"target\":\"add More\"");
    page.said("\"do\":\"click\",\"target\":\"more\",\"modifiers\":\"shift\",\"count\":2");
    assert_eq!(seen.take(), ["Add more", "Add more with shift", "Add more with shift"]);
    let which = page.refused("\"do\":\"click\",\"target\":\"add\"");
    assert!(which.contains("[e2]") && which.contains("[e3]"), "{which}");
    assert!(page.refused("\"do\":\"click\",\"target\":\"Remove\"").contains("nothing on the page is called"));
    assert!(page.refused("\"do\":\"click\"").contains("say where"));
    assert!(page.refused("\"do\":\"dance\"").contains("dance"));
    assert_eq!(page.said("\"do\":\"click\",\"x\":10,\"y\":35").lines().next(), Some("Clicked 10, 35."));
    assert_eq!(seen.take(), ["Add more"]);
}

#[test]
fn a_node_that_a_user_cannot_press_is_not_pressed() {
    let seen = Seen::default();
    let off = button("Off", &seen).disabled(true);
    let mut page = page(div().flex_col().child(button("On", &seen)).child(off).child(button("Gone", &seen)));
    page.said("\"do\":\"page\"");
    assert!(page.refused("\"do\":\"click\",\"target\":\"Off\"").ends_with("takes no press"));

    let last = *page.ui.children(page.ui.root()).last().expect("a button");
    page.ui.remove(last);
    assert_eq!(page.refused("\"do\":\"click\",\"target\":\"e3\""), "[e3] is gone from the page");

    let cover = div().size_full().role(Role::Dialog).access_label("Sure?");
    page.ui.open_overlay(cover, Overlay::default());
    let covered = page.refused("\"do\":\"click\",\"target\":\"e1\"");
    assert!(covered.starts_with("[e1] is covered by dialog \"Sure?\""), "{covered}");
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_node_that_is_scrolled_away_comes_into_view_before_it_is_pressed() {
    let seen = Seen::default();
    let rows = (0..50).map(|n| button(&format!("Row {n}"), &seen).flex_shrink_0());
    let mut page = page(div().child(div().w(100.).h(60.).flex_col().overflow_y_scroll().children(rows)));
    let whole = page.said("\"do\":\"page\"");
    assert!(whole.contains("\"Row 40\" [e41] out of view"), "{whole}");
    page.said("\"do\":\"click\",\"target\":\"Row 40\"");
    assert_eq!(seen.take(), ["Row 40"]);

    page.said("\"do\":\"scroll\",\"x\":50,\"y\":30,\"dy\":-2000");
    page.said("\"do\":\"click\",\"x\":10,\"y\":10");
    assert_eq!(seen.take(), ["Row 0"]);
    assert!(page.said("\"do\":\"scroll\",\"x\":150,\"y\":90,\"dy\":10").starts_with("Nothing scrolls at 150, 90."));
    page.refused("\"do\":\"scroll\"");
}

#[test]
fn text_is_typed_into_a_field_and_a_key_goes_where_a_users_goes() {
    let seen = Seen::default();
    let (sent, saved) = (seen.clone(), seen.clone());
    let field = text_input("old").placeholder("Name").w(100.).h(20.).on_submit(move |ui, id| {
        sent.borrow_mut().push(ui.input_text(id).unwrap_or_default().to_string());
    });
    let mut page = page(div().flex_col().child(field).child(button("Name it", &seen)));
    let save = MenuItem::new("Save", move |_: &mut Ui| saved.borrow_mut().push("saved".into()));
    page.menus = vec![Menu::new("File").item(save.shortcut("cmd-s".parse().expect("a key")))];

    let said = page.said("\"do\":\"type\",\"target\":\"name\",\"text\":\"Ada\",\"clear\":true,\"submit\":true");
    assert!(said.contains("value \"Ada\" focused"), "{said}");
    assert_eq!(seen.take(), ["Ada"]);
    page.said("\"do\":\"type\",\"text\":\" L\"");
    page.said("\"do\":\"key\",\"keys\":\"backspace shift-b x\"");
    page.said("\"do\":\"key\",\"keys\":\"cmd-s enter\"");
    assert_eq!(seen.take(), ["saved", "Ada Bx"]);
    page.said("\"do\":\"type\",\"target\":\"name\",\"text\":\"\",\"clear\":true");
    page.said("\"do\":\"key\",\"keys\":\"enter\"");
    assert_eq!(seen.take(), [""]);
    assert!(page.said("\"do\":\"key\",\"keys\":\"f5\"").starts_with("Pressed f5. Nothing used f5."));
    assert!(page.refused("\"do\":\"key\",\"keys\":\"hyper-x\"").contains("hyper"));

    page.ui.blur();
    assert!(page.refused("\"do\":\"type\",\"text\":\"lost\"").contains("nothing takes the text"));
}

#[test]
fn a_password_is_typed_and_never_told() {
    let mut page = page(div().child(text_input("").password().placeholder("Password").w(100.).h(20.)));
    let said = page.said("\"do\":\"type\",\"target\":\"Password\",\"text\":\"hunter2\"");
    let whole = page.said("\"do\":\"page\"");
    let field = page.said("\"do\":\"inspect\",\"target\":\"Password\"");
    assert!(whole.contains("password field \"Password\" [e1] focused"), "{whole}");
    assert!(![said, whole, field].iter().any(|text| text.contains("hunter2")));
}

#[test]
fn a_drag_goes_there_in_steps() {
    let places = Rc::new(RefCell::new(Vec::new()));
    let seen = places.clone();
    let knob = div().w(20.).h(20.).role(Role::Button).access_label("Knob").on_drag(move |_, _, drag| {
        seen.borrow_mut().push((drag.phase, drag.pos.x));
    });
    let mut page = page(div().child(knob));
    let said = page.said("\"do\":\"drag\",\"target\":\"Knob\",\"to_x\":90,\"to_y\":10");
    assert!(said.starts_with("Dragged button \"Knob\" [e1] to 90, 10."), "{said}");
    let places = places.take();
    assert_eq!(places.first(), Some(&(organza::DragPhase::Start, 10.)));
    assert_eq!(places.last(), Some(&(organza::DragPhase::End, 90.)));
    assert_eq!(places.len(), usize::from(MOVES) + 2);
}

#[test]
fn a_picture_is_of_the_page_or_of_one_node() {
    let box_ = div().w(10.).h(5.).role(Role::Image).access_label("Dot");
    let mut page = page(div().p(20.).child(box_));
    let whole = page.ask("\"do\":\"picture\"");
    assert_eq!(whole.get("text").and_then(Json::text), Some("400 × 200 pixels"));
    assert!(whole.get("png").and_then(Json::text).is_some_and(|png| png.starts_with("iVBORw0KGgo")));
    let part = page.ask("\"do\":\"picture\",\"target\":\"Dot\"");
    assert_eq!(part.get("text").and_then(Json::text), Some("20 × 10 pixels"));

    let pixels: Vec<u8> = (0..6u8).flat_map(|at| [at, 0, 0, 255]).collect();
    let image = Image::new(3, 2, pixels).expect("an image");
    let part = cut(&image, Rect::new(0.5, 0.5, 1., 9.), 2.);
    assert_eq!((part.width, part.height, part.pixels[0], part.pixels[4]), (2, 1, 4, 5));
}

#[test]
fn a_wait_ends_when_the_text_comes_or_time_is_up() {
    let mut page = page(div().child(text("Loading")));
    let root = page.ui.root();
    assert!(page.refused("\"do\":\"wait\",\"text\":\"Ready\",\"ms\":100").contains("did not come"));
    page.requests.send("{\"id\":1,\"do\":\"wait\",\"text\":\"ready\"}".into()).expect("the driver listens");
    (0..20).for_each(|_| page.frame());
    assert!(page.answers.borrow().is_empty());
    page.ui.append(root, text("It is ready now"));
    (0..5).for_each(|_| page.frame());
    let answer = page.answers.borrow_mut().pop().expect("an answer");
    assert!(answer.get("ok").is_some_and(Json::is_true), "{answer}");
    page.refused("\"do\":\"wait\",\"gone\":\"ready\",\"ms\":50");
}

#[test]
fn what_an_app_asks_of_the_system_is_answered_without_a_window() {
    let files = Rc::new(RefCell::new(None));
    let chosen = files.clone();
    let open = button("Open", &Seen::default()).on_click(move |ui, _| {
        let chosen = chosen.clone();
        ui.choose_files(FileDialog::open().title("Pick"), move |_, files| *chosen.borrow_mut() = Some(files));
        ui.notify(organza::Notification::new("Hello"));
        ui.open_window(WindowOptions { title: "Second".into(), ..Default::default() }, |_| Box::new(()));
    });
    let mut page = page(div().child(open));
    page.refused("\"do\":\"choose_files\",\"files\":[\"a\"]");
    let said = page.said("\"do\":\"click\",\"target\":\"Open\"");
    for part in ["\"Hello\"", "\"Second\"", "a file dialog (\"Pick\", a file to open)"] {
        assert!(said.contains(part), "{said}");
    }
    assert_eq!(page.refused("\"do\":\"choose_files\",\"files\":[\"a\",\"b\"]"), "the dialog takes one file");
    page.said("\"do\":\"choose_files\",\"files\":[\"/tmp/a.png\"]");
    assert_eq!(files.take(), Some(vec![PathBuf::from("/tmp/a.png")]));
}

#[test]
fn what_is_no_request_is_refused_and_an_app_that_closes_answers_first() {
    let mut page = page(div());
    page.requests.send("hello".into()).expect("the driver listens");
    page.frame();
    let answer = page.answers.borrow_mut().pop().expect("an answer");
    assert!(answer.get("text").and_then(Json::text).is_some_and(|text| text.starts_with("not JSON")));
    page.requests.send("{\"id\":2,\"do\":\"quit\"}".into()).expect("the driver listens");
    (0..3).for_each(|_| page.frame());
    assert_eq!(page.ui.take_window_commands(), [organza::WindowCommand::Close]);
    page.driver.close();
    let answer = page.answers.borrow_mut().pop().expect("an answer");
    assert!(answer.get("text").and_then(Json::text).is_some_and(|text| text.contains("closed")));
}
