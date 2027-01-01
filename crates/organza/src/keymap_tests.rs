//! Key bindings: parsing a key from text, matching one key or a chord, and the keymap on a node.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::text::FakeText;
use crate::*;

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

fn key(text: &str) -> Key {
    text.parse().unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A keymap that appends `tag` to `log` for each binding in `texts`.
fn logging(texts: &[&str], log: &Rc<RefCell<Vec<String>>>) -> Keymap {
    texts.iter().fold(Keymap::new(), |map, text| {
        let (log, tag) = (log.clone(), text.to_string());
        map.bind(text, move |_: &mut Ui| log.borrow_mut().push(tag.clone())).expect("a binding")
    })
}

fn log() -> Rc<RefCell<Vec<String>>> {
    Rc::default()
}

#[test]
fn parse_reads_modifiers_in_any_order_and_letter_case_then_one_key() {
    let want = Key { name: "p".into(), shift: true, command: true, ..Default::default() };
    assert_eq!(key("cmd-shift-p"), want);
    assert_eq!(key("SHIFT-Cmd-p"), want);
    assert_eq!(key("cmd-P").name, "P", "a character keeps its case");
    assert_eq!(key("ctrl-alt-enter"), Key { name: "enter".into(), control: true, option: true, ..Default::default() });
    assert_eq!(key("Escape"), Key { name: "escape".into(), ..Default::default() });
    assert_eq!(key("cmd--"), Key { name: "-".into(), command: true, ..Default::default() });
    assert_eq!(key("-"), Key { name: "-".into(), ..Default::default() });
}

#[test]
fn parse_takes_every_key_name_and_any_one_character() {
    for name in KEY_NAMES {
        assert_eq!(key(name).name, *name);
    }
    assert_eq!(key("cmd-é").name, "é");
    assert_eq!(key("1").name, "1");
}

#[test]
fn parse_errors_name_what_is_wrong() {
    use KeyParseError::*;
    let err = |text: &str| text.parse::<Key>().expect_err(text);
    assert_eq!(err(""), Empty);
    assert_eq!(err("cmd-bogus"), UnknownName("bogus".into()));
    assert_eq!(err("meta-p"), UnknownModifier("meta".into()));
    assert_eq!(err("cmd-cmd-p"), RepeatedModifier("cmd".into()));
    assert_eq!(err("Cmd-cmd-p"), RepeatedModifier("cmd".into()));
    assert_eq!(err("cmd-"), NoKey);
    assert_eq!(err("cmd"), NoKey);
    assert_eq!(err("cmd-shift"), NoKey);
    assert_eq!(err("cmd-p "), Spaces);
    assert_eq!(err("cmd p"), Spaces);
    assert_eq!(err(" cmd-p"), Spaces);
    assert!(!err("cmd-bogus").to_string().is_empty());
    let boxed: Box<dyn std::error::Error> = Box::new(err(""));
    assert!(!boxed.to_string().is_empty());
}

#[test]
fn display_writes_modifiers_in_a_fixed_order_and_parses_back_to_an_equal_key() {
    assert_eq!(key("cmd-shift-alt-ctrl-p").to_string(), "ctrl-alt-shift-cmd-p");
    assert_eq!(key("escape").to_string(), "escape");
    for text in ["A", "cmd-P", "cmd--", "ctrl-alt-shift-cmd-pagedown", "shift-insert", "shift-tab", "-", "alt-é"] {
        let k = key(text);
        assert_eq!(key(&k.to_string()), k);
    }
    for name in KEY_NAMES {
        let k = Key { name: (*name).into(), command: true, control: true, option: true, shift: true };
        assert_eq!(key(&k.to_string()), k);
    }
}

#[test]
fn rule_1_a_binding_matches_like_a_menu_shortcut_letters_without_case_modifiers_exact() {
    let hits = log();
    let map = logging(&["cmd-k"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &Key { name: "K".into(), command: true, ..Default::default() }));
    assert!(!map.press(&mut ui, &key("cmd-shift-k")));
    assert!(!map.press(&mut ui, &key("ctrl-k")));
    assert!(!map.press(&mut ui, &key("cmd-alt-k")));
    assert!(!map.press(&mut ui, &key("k")));
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_2_the_last_binding_for_a_sequence_wins() {
    let hits = log();
    let map = logging(&["cmd-k", "cmd-j"], &hits);
    let hits2 = hits.clone();
    let map = map.bind("cmd-k", move |_: &mut Ui| hits2.borrow_mut().push("second".into())).expect("binds");
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert_eq!(*hits.borrow(), ["second"]);
    let hits3 = hits.clone();
    let chord = logging(&["cmd-k cmd-s"], &hits)
        .bind("CMD-K cmd-S", move |_: &mut Ui| hits3.borrow_mut().push("later".into()))
        .expect("binds");
    hits.borrow_mut().clear();
    chord.press(&mut ui, &key("cmd-k"));
    chord.press(&mut ui, &key("cmd-s"));
    assert_eq!(*hits.borrow(), ["later"]);
}

#[test]
fn bind_rejects_bad_text_and_splits_a_chord_on_white_space() {
    let hits = log();
    assert!(matches!(Keymap::new().bind("", |_: &mut Ui| {}), Err(KeyParseError::Empty)));
    assert!(matches!(Keymap::new().bind("  \t ", |_: &mut Ui| {}), Err(KeyParseError::Empty)));
    assert!(Keymap::new().bind("cmd-k bogus", |_: &mut Ui| {}).is_err());
    let map = logging(&["cmd-k   \t cmd-s"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(map.press(&mut ui, &key("cmd-s")));
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_3_a_chord_waits_after_its_first_key_and_runs_on_its_last() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")), "waits");
    assert!(hits.borrow().is_empty());
    assert!(map.press(&mut ui, &key("cmd-s")));
    assert_eq!(hits.borrow().len(), 1);
    assert!(!map.press(&mut ui, &key("cmd-s")), "no chord waits now");
}

#[test]
fn rule_3_a_chord_of_three_keys_waits_twice() {
    let hits = log();
    let map = logging(&["a b c"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("a")));
    assert!(map.press(&mut ui, &key("b")));
    assert!(hits.borrow().is_empty());
    assert!(map.press(&mut ui, &key("c")));
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_3_a_complete_binding_that_starts_a_longer_one_runs_at_once() {
    let hits = log();
    let map = logging(&["cmd-k", "cmd-k cmd-s"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert_eq!(*hits.borrow(), ["cmd-k"]);
    assert!(!map.press(&mut ui, &key("cmd-s")), "the longer chord never started");
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_4_a_key_that_does_not_continue_the_chord_cancels_it_and_is_matched_as_a_first_key() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s", "cmd-j"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(map.press(&mut ui, &key("cmd-j")), "runs as a first key");
    assert_eq!(*hits.borrow(), ["cmd-j"]);
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(!map.press(&mut ui, &key("cmd-x")), "matches nothing");
    assert!(!map.press(&mut ui, &key("cmd-s")), "the chord is gone");
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_4_a_key_that_cancels_a_chord_may_start_another() {
    let hits = log();
    let map = logging(&["a b", "c d"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("a")));
    assert!(map.press(&mut ui, &key("c")), "waits again");
    assert!(map.press(&mut ui, &key("d")));
    assert_eq!(*hits.borrow(), ["c d"]);
}

#[test]
fn rule_5_escape_cancels_a_waiting_chord_and_is_used() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(map.press(&mut ui, &key("escape")));
    assert!(!map.press(&mut ui, &key("cmd-s")), "no chord waits");
    assert!(!map.press(&mut ui, &key("escape")), "with none waiting, Escape is not used");
    assert!(hits.borrow().is_empty());
}

#[test]
fn rule_5_a_chord_that_continues_with_escape_runs() {
    let hits = log();
    let map = logging(&["cmd-k escape"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(map.press(&mut ui, &key("escape")));
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_6_a_waiting_chord_ends_after_one_second_of_ui_time_and_exactly_one_second_is_in_time() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s", "cmd-s"], &hits);
    let mut ui = ui_of(div());
    let start = Instant::now();
    ui.advance_to(start);
    assert!(map.press(&mut ui, &key("cmd-k")));
    ui.advance_to(start + Duration::from_secs(1));
    assert!(map.press(&mut ui, &key("cmd-s")));
    assert_eq!(*hits.borrow(), ["cmd-k cmd-s"]);

    hits.borrow_mut().clear();
    assert!(map.press(&mut ui, &key("cmd-k")));
    ui.advance_to(start + Duration::from_millis(2001));
    assert!(map.press(&mut ui, &key("cmd-s")), "late: matched as a first key");
    assert_eq!(*hits.borrow(), ["cmd-s"]);
}

#[test]
fn rule_6_the_system_clock_does_not_count() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s"], &hits);
    let mut ui = ui_of(div());
    ui.advance_to(Instant::now());
    assert!(map.press(&mut ui, &key("cmd-k")));
    std::thread::sleep(Duration::from_millis(1100));
    assert!(map.press(&mut ui, &key("cmd-s")));
    assert_eq!(hits.borrow().len(), 1, "Ui time stood still");
}

#[test]
fn rule_6_an_expired_chord_leaves_nothing_waiting() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s"], &hits);
    let mut ui = ui_of(div());
    let start = Instant::now();
    ui.advance_to(start);
    assert!(map.press(&mut ui, &key("cmd-k")));
    ui.advance_to(start + Duration::from_secs(2));
    assert!(!map.press(&mut ui, &key("cmd-s")));
    assert!(!map.press(&mut ui, &key("escape")), "nothing waits to be cancelled");
}

fn field_ui() -> (Ui, NodeId) {
    let field = Slot::default();
    let mut ui = ui_of(div().size_full().child(text_input("").slot(&field)));
    let id = field.get().expect("the field");
    ui.focus(id);
    assert!(ui.focused_input().is_some());
    (ui, id)
}

#[test]
fn rule_7_a_focused_text_input_takes_first_keys_without_cmd_or_ctrl_and_the_edit_shortcuts() {
    let hits = log();
    let map = logging(
        &["k", "alt-k", "shift-k", "cmd-c", "cmd-v", "cmd-x", "cmd-a", "cmd-z", "cmd-shift-z", "cmd-f", "ctrl-g"],
        &hits,
    );
    let (mut ui, _) = field_ui();
    for typed in ["k", "alt-k", "shift-k", "cmd-c", "cmd-v", "cmd-x", "cmd-a", "cmd-z", "cmd-shift-z"] {
        assert!(!map.press(&mut ui, &key(typed)), "{typed}");
    }
    assert!(map.press(&mut ui, &key("cmd-f")));
    assert!(map.press(&mut ui, &key("ctrl-g")));
    assert_eq!(*hits.borrow(), ["cmd-f", "ctrl-g"]);
    let map = logging(&["insert", "shift-insert", "cmd-insert"], &hits);
    assert!(!map.press(&mut ui, &key("insert")) && !map.press(&mut ui, &key("shift-insert")));
    let copies = !cfg!(target_vendor = "apple");
    assert_eq!(map.press(&mut ui, &key("cmd-insert")), !copies, "it copies on Windows and Linux alone");
}

#[test]
fn rule_7_the_continuing_keys_of_a_chord_are_subject_to_it() {
    let hits = log();
    let map = logging(&["cmd-k s", "cmd-k cmd-s", "cmd-k cmd-c"], &hits);
    let (mut ui, _) = field_ui();
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(!map.press(&mut ui, &key("s")), "typed, not a continuation");
    assert!(!map.press(&mut ui, &key("cmd-s")), "the chord ended");
    assert!(map.press(&mut ui, &key("cmd-k")));
    assert!(!map.press(&mut ui, &key("cmd-c")), "an edit shortcut");
    assert!(hits.borrow().is_empty());
}

#[test]
fn rule_7_with_no_input_focused_plain_keys_run() {
    let hits = log();
    let map = logging(&["k"], &hits);
    let mut ui = ui_of(div());
    assert!(map.press(&mut ui, &key("k")));
    assert_eq!(hits.borrow().len(), 1);
}

#[test]
fn rule_7_escape_still_cancels_a_chord_when_focus_moved_into_an_input() {
    let hits = log();
    let map = logging(&["cmd-k cmd-s"], &hits);
    let (mut ui, field) = field_ui();
    ui.blur();
    assert!(map.press(&mut ui, &key("cmd-k")));
    ui.focus(field);
    assert!(map.press(&mut ui, &key("escape")));
    assert!(!map.press(&mut ui, &key("cmd-s")));
}

#[test]
fn rule_8_an_action_may_remove_the_node_that_has_the_keymap() {
    let node = Slot::default();
    let runs = Rc::new(Cell::new(0));
    let map = Keymap::new()
        .bind("cmd-w", {
            let (node, runs) = (node.clone(), runs.clone());
            move |ui: &mut Ui| {
                runs.set(runs.get() + 1);
                ui.remove(node.get().expect("node"));
            }
        })
        .expect("binds");
    let mut ui = ui_of(div().child(div().focusable().slot(&node).keymap(map)));
    ui.focus(node.get().expect("node"));
    assert!(ui.key(&key("cmd-w")));
    assert_eq!(runs.get(), 1);
    assert!(!ui.is_live(node.get().expect("node")));
    assert!(!ui.key(&key("cmd-w")));
    ui.prepare();
}

#[test]
fn rule_8_an_action_may_remove_the_node_while_a_chord_is_half_done() {
    let node = Slot::default();
    let map = Keymap::new()
        .bind("cmd-k cmd-w", {
            let node = node.clone();
            move |ui: &mut Ui| ui.remove(node.get().expect("node"))
        })
        .expect("binds");
    let mut ui = ui_of(div().child(div().focusable().slot(&node).keymap(map)));
    ui.focus(node.get().expect("node"));
    assert!(ui.key(&key("cmd-k")));
    assert!(ui.key(&key("cmd-w")));
    assert!(!ui.is_live(node.get().expect("node")));
}

#[test]
fn rule_8_an_action_may_change_the_focus() {
    let (a, b) = (Slot::default(), Slot::default());
    let map = Keymap::new()
        .bind("cmd-k cmd-j", {
            let b = b.clone();
            move |ui: &mut Ui| ui.focus(b.get().expect("b"))
        })
        .expect("binds");
    let mut ui = ui_of(div().child(div().focusable().slot(&a).keymap(map)).child(div().focusable().slot(&b)));
    ui.focus(a.get().expect("a"));
    assert!(ui.key(&key("cmd-k")));
    assert!(ui.key(&key("cmd-j")));
    assert_eq!(ui.focused(), b.get());
    assert!(!ui.key(&key("cmd-j")), "the new focus has no keymap, and no chord waits");
}

#[test]
fn rule_8_an_action_may_press_a_key_on_the_same_keymap_again() {
    let map: Rc<RefCell<Option<Rc<Keymap>>>> = Rc::default();
    let hits = log();
    let built = Keymap::new()
        .bind("cmd-k cmd-s", {
            let (map, hits) = (map.clone(), hits.clone());
            move |ui: &mut Ui| {
                hits.borrow_mut().push("outer".into());
                let again = map.borrow().clone().expect("map");
                again.press(ui, &key("cmd-k"));
                again.press(ui, &key("cmd-x"));
            }
        })
        .and_then(|m| {
            let hits = hits.clone();
            m.bind("cmd-x", move |_: &mut Ui| hits.borrow_mut().push("x".into()))
        })
        .expect("binds");
    let built = Rc::new(built);
    *map.borrow_mut() = Some(built.clone());
    let mut ui = ui_of(div());
    assert!(built.press(&mut ui, &key("cmd-k")));
    assert!(built.press(&mut ui, &key("cmd-s")));
    assert_eq!(*hits.borrow(), ["outer", "x"], "the inner presses ran, no panic");
    assert!(!built.press(&mut ui, &key("cmd-s")), "nothing is left waiting");
    assert!(built.press(&mut ui, &key("cmd-k")), "the binding is not lost");
    assert!(built.press(&mut ui, &key("cmd-s")));
}

#[test]
fn rule_8_a_keymap_pressed_from_its_own_action_through_the_ui_is_skipped_without_a_panic() {
    let node = Slot::default();
    let hits = log();
    let map = Keymap::new()
        .bind("cmd-k", {
            let hits = hits.clone();
            move |ui: &mut Ui| {
                hits.borrow_mut().push("run".into());
                ui.key(&key("cmd-k"));
            }
        })
        .expect("binds");
    let mut ui = ui_of(div().child(div().focusable().slot(&node).keymap(map)));
    ui.focus(node.get().expect("node"));
    assert!(ui.key(&key("cmd-k")));
    assert!(ui.key(&key("cmd-k")), "still bound afterwards");
    assert_eq!(hits.borrow().len(), 2);
}

#[test]
fn keymap_on_a_node_gets_the_keys_of_the_focused_node_and_its_path_inner_nodes_win() {
    let (outer, inner, other) = (Slot::default(), Slot::default(), Slot::default());
    let hits = log();
    let outer_map = logging(&["cmd-k", "cmd-o"], &hits);
    let hits_in = hits.clone();
    let inner_map =
        Keymap::new().bind("cmd-k", move |_: &mut Ui| hits_in.borrow_mut().push("inner".into())).expect("binds");
    let mut ui = ui_of(
        div()
            .child(
                div()
                    .focusable()
                    .slot(&outer)
                    .keymap(outer_map)
                    .child(div().focusable().slot(&inner).keymap(inner_map)),
            )
            .child(div().focusable().slot(&other)),
    );
    ui.focus(inner.get().expect("inner"));
    assert!(ui.key(&key("cmd-k")));
    assert!(ui.key(&key("cmd-o")), "falls through to the outer node");
    assert_eq!(*hits.borrow(), ["inner", "cmd-o"]);
    hits.borrow_mut().clear();
    ui.focus(outer.get().expect("outer"));
    assert!(ui.key(&key("cmd-k")));
    assert_eq!(*hits.borrow(), ["cmd-k"], "only the path of the focus counts");
    ui.focus(other.get().expect("other"));
    assert!(!ui.key(&key("cmd-k")));
}

#[test]
fn keymap_and_on_key_on_one_node_both_get_keys() {
    let node = Slot::default();
    let hits = log();
    let hits_key = hits.clone();
    let mut ui = ui_of(div().focusable().slot(&node).keymap(logging(&["cmd-k"], &hits)).on_key(move |_, _, k| {
        hits_key.borrow_mut().push(k.name.clone());
        k.name == "q"
    }));
    ui.focus(node.get().expect("node"));
    assert!(ui.key(&key("cmd-k")));
    assert!(ui.key(&key("q")));
    assert_eq!(*hits.borrow(), ["cmd-k", "q"]);
}

#[test]
fn rule_9_a_keymap_adds_no_size_to_a_node_or_an_el() {
    assert_eq!(std::mem::size_of::<crate::tree::Node>(), 368);
    assert_eq!(std::mem::size_of::<crate::el::Parts>(), 248);
}

/// The guide's example of `Keymap`, kept here so that it is compiled and run.
fn guide_keymap(ui: &mut Ui, saved: Rc<Cell<u32>>) -> Result<(), KeyParseError> {
    let keymap = Keymap::new()
        .bind("cmd-s", move |_: &mut Ui| saved.set(saved.get() + 1))?
        .bind("cmd-k cmd-b", |ui: &mut Ui| ui.blur())?;
    ui.append(ui.root(), div().focusable().w(200.).h(40.).keymap(keymap));
    Ok(())
}

#[test]
fn the_guide_example_binds_and_runs() {
    let saved = Rc::new(Cell::new(0));
    let mut ui = ui_of(div());
    guide_keymap(&mut ui, saved.clone()).expect("the keys parse");
    ui.prepare();
    let node = ui.children(ui.root()).first().copied().expect("the node");
    ui.focus(node);
    assert!(ui.key(&key("cmd-s")));
    assert_eq!(saved.get(), 1);
    assert!(ui.key(&key("cmd-k")));
    assert!(ui.key(&key("cmd-b")));
    assert_eq!(ui.focused(), None);
}
