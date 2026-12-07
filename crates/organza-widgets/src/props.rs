//! Properties of the widgets: sizes that hold in any parent. `docs/BUGS.md` names the bug behind each.

use organza::{El, Size, div};

use crate::Theme;
use crate::test_support::*;

/// A widget's name, how to make it, and whether its size is that of its first child.
type Maker = (&'static str, fn(&Theme) -> El, bool);

fn xorshift(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}

/// The size of the widget put in `parent`, or of its first child (the box of a checkbox) when `inner`.
fn size_in(parent: impl FnOnce(El) -> El, widget_el: El, inner: bool) -> Size {
    let ui = ui_with(parent(widget_el));
    let w = child(&ui, widget(&ui), 0);
    ui.layout_size(if inner { child(&ui, w, 0) } else { w }).expect("laid out")
}

// 8b28834: in a narrow row or a short column the checkbox box, the switch pill, the field and the
// select field shrank. A control keeps the size it has in a roomy parent, whatever the room.
#[test]
fn a_control_keeps_its_size_in_a_row_or_a_column_with_no_room() {
    let theme = Theme::light();
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let makers: [Maker; 3] = [
        ("switch", |t| t.switch(false, |_, _| {}), false),
        ("select", |t| t.select(&["one", "two"], 0, |_, _| {}), false),
        ("checkbox", |t| t.checkbox("a label that wraps when the row is narrow", false, |_, _| {}), true),
    ];
    for (name, make, inner) in makers {
        let widthless = name == "select";
        let roomy = size_in(|e| div().w(400.).h(200.).flex_row().child(e), make(&theme), inner);
        for _ in 0..40 {
            let (narrow, short) = (4. + (xorshift(&mut x) % 60) as f32, 4. + (xorshift(&mut x) % 30) as f32);
            let in_row = size_in(|e| div().w(narrow).flex_row().child(e), make(&theme), inner);
            let in_column = size_in(|e| div().h(short).flex_col().child(e), make(&theme), inner);
            assert_eq!(in_row.h, roomy.h, "{name} in a row {narrow} px wide");
            assert_eq!(in_column.h, roomy.h, "{name} in a column {short} px high");
            if !widthless {
                assert_eq!(in_row.w, roomy.w, "{name} in a row {narrow} px wide");
            }
        }
    }
    let field = |t: &Theme| t.text_field("");
    let roomy = size_in(|e| div().w(400.).flex_col().child(e), field(&theme), false);
    for _ in 0..40 {
        let short = 4. + (xorshift(&mut x) % 30) as f32;
        let in_column = size_in(|e| div().h(short).flex_col().child(e), field(&theme), false);
        assert_eq!(in_column.h, roomy.h, "a text field in a column {short} px high");
    }
}
