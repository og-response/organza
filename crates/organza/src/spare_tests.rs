//! Spare room in a text's instances: a text that changed its glyph count keeps
//! instances that draw nothing, so a later change of the count is written in place.

use std::time::Duration;

use crate::scene::is_spare;
use crate::style;
use crate::tests::{assert_frames_match_a_full_rebuild, ui};
use crate::*;

fn spares(ui: &Ui, layer: u32) -> usize {
    ui.layer_instances(layer).0.iter().filter(|i| is_spare(i)).count()
}

fn total(ui: &Ui, layer: u32) -> usize {
    ui.layer_instances(layer).0.len()
}

/// `rows` rows of four fixed-width texts, so a text that changes moves nothing else.
fn sheet(rows: usize, slots: &[Slot]) -> El {
    let mut page = div().size_full().flex_col();
    for r in 0..rows {
        let mut row = div().flex().h(20.).bg(rgb(0xf0f0f0));
        for c in 0..4 {
            row = row.child(text("99").w(100.).slot(&slots[r * 4 + c]));
        }
        page = page.child(row);
    }
    page
}

fn built(rows: usize) -> (Ui, Vec<Slot>) {
    let slots: Vec<Slot> = (0..rows * 4).map(|_| Slot::default()).collect();
    let ui = ui(sheet(rows, &slots));
    (ui, slots)
}

fn set(ui: &mut Ui, slot: &Slot, s: &str) {
    ui.set_text(slot.get().unwrap(), s);
    ui.prepare();
}

#[test]
fn texts_that_keep_their_glyph_count_have_no_spare_instances_and_match_a_rebuild_bit_for_bit() {
    let (mut ui, slots) = built(50);
    let first = total(&ui, 0);
    for (k, s) in ["11", "22", "33"].iter().enumerate() {
        set(&mut ui, &slots[k * 7], s);
        let row = ui.parent(slots[k * 7].get().unwrap()).unwrap();
        ui.set_bg(row, rgb(0x336699));
        ui.prepare();
    }
    assert_eq!(spares(&ui, 0), 0);
    assert_eq!(total(&ui, 0), first);
    let kept = ui.layer_instances(0).0.to_vec();
    ui.invalidate_all_layout();
    ui.layers[0].mark_whole();
    ui.prepare();
    assert_eq!(kept, ui.layer_instances(0).0, "no filter: the instances are the same");
}

#[test]
fn a_text_that_changes_its_glyph_count_gets_room_rounded_up_to_8() {
    let (mut ui, slots) = built(50);
    set(&mut ui, &slots[10], "100");
    assert_eq!(spares(&ui, 0), 5);
    set(&mut ui, &slots[10], "123456789");
    assert_eq!(spares(&ui, 0), 7, "9 glyphs take 16 instances");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_change_of_the_count_within_the_room_is_written_in_place_and_costs_the_same_in_any_layer() {
    let mut written = Vec::new();
    for rows in [100, 2000] {
        let (mut ui, slots) = built(rows);
        set(&mut ui, &slots[rows * 2], "100");
        for next in ["1001", "10", "100", "1"] {
            set(&mut ui, &slots[rows * 2], next);
            let s = ui.stats();
            assert_eq!((s.layers_encoded, s.instances_copied), (1, 0), "{rows} rows, {next}: {s:?}");
            assert!(s.instances_encoded <= 8, "{rows} rows, {next}: {s:?}");
            written.push(s.instances_encoded);
        }
        assert_frames_match_a_full_rebuild(&mut ui);
    }
    assert_eq!(written[..4], written[4..], "the work does not depend on the size of the layer");
}

#[test]
fn a_text_that_outgrows_its_room_encodes_and_gets_more() {
    let (mut ui, slots) = built(100);
    set(&mut ui, &slots[5], "100");
    set(&mut ui, &slots[5], "123456789");
    assert!(ui.stats().instances_copied > 0, "{:?}", ui.stats());
    set(&mut ui, &slots[5], "1234567890123");
    assert_eq!(ui.stats().instances_copied, 0, "16 instances hold 13 glyphs");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn room_is_bounded_by_four_times_the_need() {
    let mut ui = ui(div().size_full().child(text("1")));
    let t = ui.children(ui.root())[0];
    let digits = |n: usize| "1234567890".chars().cycle().take(n).collect::<String>();
    let mut changed = false;
    let mut last = 1;
    for n in [3, 100, 30, 26, 25, 3, 200, 0, 9, 9, 40, 12, 1] {
        ui.set_text(t, &digits(n));
        ui.prepare();
        changed |= n != last;
        last = n;
        let held = total(&ui, 0);
        assert!(held >= n, "{n}: {held}");
        if changed {
            assert_eq!(held % 8, 0, "{n}: {held}");
            assert!(held <= (4 * n).max(8).next_multiple_of(8), "{n}: {held}");
        }
        assert_eq!(held - spares(&ui, 0), n);
    }
    ui.set_text(t, &digits(100));
    ui.prepare();
    assert_eq!(total(&ui, 0), 104);
    ui.set_text(t, &digits(30));
    ui.prepare();
    assert_eq!(total(&ui, 0), 104, "30 is more than a quarter of 104");
    ui.set_text(t, &digits(3));
    ui.prepare();
    assert_eq!(total(&ui, 0), 8, "the rest is given back at the change");
}

#[test]
fn wrapping_ellipsis_rich_text_and_emoji_match_a_rebuild() {
    let (wrapped, clamped, rich) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(text("a b").w(60.).slot(&wrapped))
        .child(text("abc").w(60.).line_clamp(1).slot(&clamped))
        .child(rich_text(["ab", "cd"]).slot(&rich)));
    for step in 0..12 {
        let words = ["aa bb", "aa bb cc dd ee", "x", "\u{1F642}\u{1F642}", "abcdefghijklmnop", "a"][step % 6];
        ui.set_text(wrapped.get().unwrap(), words);
        ui.set_text(clamped.get().unwrap(), words);
        let spans = [
            span("one").bg(rgb(0xff0000)),
            span(words.chars().take(1).collect::<String>()).underline(),
            span(words).line_through(),
        ];
        ui.set_rich_text(rich.get().unwrap(), spans.into_iter().take(1 + step % 3));
        assert_frames_match_a_full_rebuild(&mut ui);
    }
}

#[test]
fn a_clipping_text_node_a_hover_and_an_opacity_transition_match_a_rebuild() {
    let (clip, hover, fading) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(text("1234").w(30.).h(20.).overflow_hidden().slot(&clip))
        .child(text("12").hover_bg(rgb(0x00ff00)).slot(&hover))
        .child(text("12").transition(Duration::from_millis(100)).slot(&fading)));
    for step in 0..9 {
        let s = ["1", "123456", "12", "123456789012", "", "1"][step % 6];
        for slot in [&clip, &hover, &fading] {
            ui.set_text(slot.get().unwrap(), s);
        }
        ui.set_opacity(fading.get().unwrap(), if step % 2 == 0 { 0.4 } else { 1. });
        ui.prepare();
        let later = ui.now + Duration::from_millis(50);
        ui.advance_to(later);
        assert_frames_match_a_full_rebuild(&mut ui);
    }
}

#[test]
fn a_text_hidden_shown_removed_and_added_again_matches_a_rebuild() {
    let (a, host) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().flex_col().child(div().slot(&host).child(text("12").slot(&a))));
    ui.set_text(a.get().unwrap(), "12345");
    ui.prepare();
    ui.set_opacity(a.get().unwrap(), 0.);
    ui.prepare();
    ui.set_text(a.get().unwrap(), "1");
    ui.set_opacity(a.get().unwrap(), 1.);
    assert_frames_match_a_full_rebuild(&mut ui);
    ui.set_style(a.get().unwrap(), |s| s.display = style::Display::None);
    ui.prepare();
    ui.set_style(a.get().unwrap(), |s| s.display = style::Display::Flex);
    ui.set_text(a.get().unwrap(), "123456789");
    assert_frames_match_a_full_rebuild(&mut ui);
    ui.remove(a.get().unwrap());
    ui.prepare();
    ui.append(host.get().unwrap(), text("1234"));
    assert_frames_match_a_full_rebuild(&mut ui);
    assert_eq!(spares(&ui, 0), 0, "a text that was added again starts without room");
}

#[test]
fn a_text_input_gets_no_spare_room() {
    let field = Slot::default();
    let mut ui = ui(div().size_full().child(text_input("12").w(200.).slot(&field)));
    ui.focus(field.get().unwrap());
    for s in ["a", "bcdefgh", "ij"] {
        ui.edit(crate::edit::EditCommand::Insert(s.into()));
        ui.prepare();
    }
    assert_eq!(spares(&ui, 0), 0);
}

#[test]
fn what_draws_is_what_a_page_built_from_scratch_draws() {
    let (mut ui, slots) = built(30);
    let lengths = ["99", "100", "1000", "7", "123456789012", "1", "10"];
    for (step, s) in lengths.iter().enumerate() {
        for k in [3, 40, 71] {
            set(&mut ui, &slots[k], lengths[(step + k) % lengths.len()]);
        }
        set(&mut ui, &slots[11], s);
    }
    let fresh_slots: Vec<Slot> = (0..30 * 4).map(|_| Slot::default()).collect();
    let mut fresh = crate::tests::ui(sheet(30, &fresh_slots));
    for k in [3, 40, 71, 11] {
        fresh.set_text(fresh_slots[k].get().unwrap(), ui.text(slots[k].get().unwrap()).unwrap());
    }
    fresh.prepare();
    let drawn = |ui: &Ui| ui.layer_instances(0).0.iter().filter(|i| !is_spare(i)).copied().collect::<Vec<_>>();
    assert_eq!(drawn(&ui), drawn(&fresh));
}

#[test]
fn a_text_too_big_to_count_keeps_no_room_and_gets_some_when_it_is_small_again() {
    use crate::scene::next_held;
    let (held, total) = next_held(0, 40_000);
    assert_eq!(total, 40_000);
    assert_eq!(next_held(held, 40_001).1, 40_001);
    let (held, total) = next_held(held, 10);
    assert_eq!(total, 16);
    assert_eq!(next_held(held, 11).1, 16);
}
