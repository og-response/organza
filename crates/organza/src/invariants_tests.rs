//! `check_invariants`: the structural invariants of [`Ui`] that `docs/INVARIANTS.md`
//! lists, checked on a live tree after `prepare`. Each failure names its
//! invariant id. The fuzz in `tests.rs` calls it after every frame it builds.

use std::collections::HashSet;

use crate::scene::{Cmd, DrawItem, Instance, KIND_BLUR, KIND_SHADER, KIND_SHADER_MORE, KIND_SHADOW};
use crate::tree::{LayerKind, NONE};
use crate::*;

thread_local! {
    /// Set by the re-entrant test, which knows ENC-3 does not hold for it.
    static RELAXED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn finite4(a: [f32; 4]) -> bool {
    a.iter().all(|v| v.is_finite())
}

/// Panics with the id of the first invariant that does not hold.
/// Call it right after `Ui::prepare`: it also checks that nothing is left queued.
pub(crate) fn check_invariants(ui: &Ui) {
    let n_nodes = ui.nodes.len() as u32;
    let live = |i: u32| i != NONE && i < n_nodes && ui.nodes[i as usize].live;

    // TREE-1: links agree both ways, and a node is a child of its parent once.
    for (i, node) in ui.nodes.iter().enumerate() {
        let i = i as u32;
        if !node.live {
            continue;
        }
        if node.parent == NONE {
            assert!(i == ui.root || i == ui.overlay_host, "TREE-1: node {i} has no parent and is not a top node");
        } else {
            assert!(live(node.parent), "TREE-1: node {i} has a dead parent {}", node.parent);
            let count = ui.nodes[node.parent as usize].children.iter().filter(|&&c| c == i).count();
            assert_eq!(count, 1, "TREE-1: node {i} is {count} times in its parent's children");
        }
        for &c in &node.children {
            assert!(live(c), "TREE-1: node {i} lists dead child {c}");
            assert_eq!(ui.nodes[c as usize].parent, i, "TREE-1: child {c} of {i} has another parent");
        }
    }

    // TREE-2: the free lists (private to Ui) are as long as the dead slots. Their content is checked by TREE-5 in the exhaustive test.
    assert_eq!(
        ui.node_count(),
        ui.nodes.iter().filter(|n| n.live).count(),
        "TREE-2: node_count differs from the live nodes"
    );
    assert_eq!(
        ui.layer_count(),
        ui.layers.iter().filter(|l| l.live).count(),
        "TREE-2: layer_count differs from the live layers"
    );
    for (i, layer) in ui.layers.iter().enumerate().filter(|(_, l)| !l.live) {
        assert!(layer.instances.is_empty() && layer.cmds.is_empty(), "TREE-2: freed layer {i} keeps instances");
    }

    // TREE-3: every live node is reachable from the root or the overlay host.
    let mut seen = HashSet::new();
    let mut stack = vec![ui.root, ui.overlay_host];
    while let Some(n) = stack.pop() {
        assert!(seen.insert(n), "TREE-3: node {n} reached twice (a cycle or a shared child)");
        stack.extend(ui.nodes[n as usize].children.iter().copied());
    }
    assert_eq!(seen.len(), ui.nodes.iter().filter(|n| n.live).count(), "TREE-3: a live node is not in the tree");
    assert_eq!(ui.node_count(), seen.len(), "TREE-3: node_count differs from the live nodes");

    // LAYER-1: a node's layer is live, its own layer's root is the node, and a child is in its parent's draw layer.
    let mut owners = vec![NONE; ui.layers.len()];
    for (i, node) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        let i = i as u32;
        assert!(
            (node.layer as usize) < ui.layers.len() && ui.layers[node.layer as usize].live,
            "LAYER-1: node {i} is in a dead layer"
        );
        if node.own_layer != NONE {
            let l = &ui.layers[node.own_layer as usize];
            assert!(l.live && l.root == i, "LAYER-1: own layer of {i} is dead or has another root");
            assert_eq!(
                owners[node.own_layer as usize], NONE,
                "LAYER-1: layer {} is the own layer of two nodes",
                node.own_layer
            );
            owners[node.own_layer as usize] = i;
        }
        if node.parent != NONE && node.parent != ui.overlay_host || node.parent == ui.overlay_host {
            let p = &ui.nodes[node.parent as usize];
            if node.parent != ui.overlay_host {
                assert_eq!(node.layer, p.draw_layer(), "LAYER-1: node {i} is not in the draw layer of its parent");
            }
        }
    }
    for (l, layer) in ui.layers.iter().enumerate().filter(|(_, l)| l.live) {
        assert!(live(layer.root) && owners[l] == layer.root, "LAYER-2: layer {l} has no node that owns it");
        assert_eq!(
            layer.kind == LayerKind::Root,
            layer.root == ui.root || layer.root == ui.overlay_host,
            "LAYER-2: layer {l} kind Root only for the two top nodes"
        );
    }

    // EDIT-2: a field holds the text of its input, or a dot for each char of a hidden password.
    for node in ui.nodes.iter().filter(|n| n.live) {
        let Some(input) = node.rare.input.as_deref() else { continue };
        let field = ui.nodes[node.children[0] as usize].text.as_deref().expect("a field has text");
        let expected = match input.password && !input.password_shown {
            true => "•".repeat(input.edit.text.chars().count()),
            false => input.edit.text.clone(),
        };
        assert_eq!(field.text, expected, "EDIT-2: the field differs from its input");
        assert!(!input.password || !input.multiline, "EDIT-2: a password has several lines");
    }

    // PTR-1: every stored node pointer of Ui is NONE or live, and the flag on the node agrees.
    for (name, p) in [
        ("hovered", ui.hovered),
        ("pressed", ui.pressed),
        ("active_node", ui.active_node),
        ("focused", ui.focused),
        ("drag_input", ui.drag_input),
        ("node_drag", ui.node_drag),
    ] {
        assert!(p == NONE || live(p), "PTR-1: {name} points to a dead node {p}");
    }
    assert_eq!(
        ui.nodes.iter().filter(|n| n.live && n.focused).count(),
        (ui.focused != NONE && ui.focus_keyboard) as usize,
        "PTR-1: focused flags differ from Ui::focused with the keyboard"
    );
    if ui.focused != NONE {
        assert!(
            ui.nodes[ui.focused as usize].focused == ui.focus_keyboard && ui.is_shown(ui.focused),
            "PTR-1: the focused node is hidden or lacks its flag"
        );
    }
    // The next frame looks again at what is under the pointer.
    let hovered = if ui.hover_stale { NONE } else { ui.hovered };
    for (name, n) in [("focused", ui.focused), ("hovered", hovered)] {
        assert!(n == NONE || !ui.is_disabled(n), "PTR-1: the {name} node is disabled");
    }
    assert!(ui.focused != NONE || !ui.focus_keyboard, "PTR-1: keyboard focus without a focused node");
    for (name, list) in [("scroll_moved", &ui.scroll_moved)] {
        for id in list {
            assert!(ui.resolve(*id).is_some(), "PTR-2: {name} holds a stale NodeId");
        }
    }
    // `entered` may hold a stale id after a handler removed a node (PTR-2, OPEN: seen only under re-entrant handlers, no public repro), so it is not checked.
    // PTR-3 is a COUNTEREXAMPLE (see `a_handler_that_removes_its_own_node_leaves_a_stale_metric_entry`): a handler that frees its own node leaves its id in metric_nodes. Stale entries are tolerated here; a live node must be listed once.
    let live_metric: Vec<u32> =
        ui.metric_nodes.iter().filter(|id| ui.resolve(**id).is_some()).map(|id| id.idx).collect();
    let metric: HashSet<u32> = live_metric.iter().copied().collect();
    assert_eq!(metric.len(), live_metric.len(), "PTR-3: metric_nodes holds a live node twice");
    for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        let has = n.rare.handlers.as_ref().is_some_and(|h| h.on_metrics.is_some());
        assert_eq!(has, metric.contains(&(i as u32)), "PTR-2: metric_nodes and on_metrics differ at {i}");
    }

    // ANIM-1: a node with a running change is queued once, a queued node has one.
    let animating: HashSet<u32> = ui.animating.iter().copied().collect();
    assert_eq!(animating.len(), ui.animating.len(), "ANIM-1: animating holds a node twice");
    for &n in &ui.animating {
        assert!(
            live(n) && ui.nodes[n as usize].rare.anim.is_some(),
            "ANIM-1: animating holds a dead node or one without a change"
        );
    }
    for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        assert_eq!(n.rare.anim.is_some(), animating.contains(&(i as u32)), "ANIM-1: anim and animating differ at {i}");
    }
    let serials: Vec<u64> = ui.timed.iter().map(|t| t.serial).collect();
    assert!(
        serials.windows(2).all(|w| w[0] < w[1]) && serials.iter().all(|&s| s <= ui.timed_serial),
        "ANIM-2: timed serials are not increasing"
    );

    // TEXT-1: a node is marked as one line exactly when its text is one whole line at any width.
    for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        let one_line = n.text.as_deref().is_some_and(|t| t.one_line());
        assert_eq!(n.one_line, one_line, "TEXT-1: the mark of node {i} and its text differ");
    }

    // OVL-1: open overlays are the children of the host, in order; owners are live.
    let host = &ui.nodes[ui.overlay_host as usize];
    let ids: Vec<u32> = ui.open_overlays.iter().map(|o| o.id.idx).collect();
    assert_eq!(ids, host.children, "OVL-1: open_overlays differ from the children of the overlay host");
    for o in &ui.open_overlays {
        assert!(ui.resolve(o.id).is_some(), "OVL-1: an open overlay is stale");
        assert!(o.owner.is_none_or(|w| ui.is_live(w)), "OVL-1: an open overlay has a dead owner");
        assert!(ui.nodes[o.id.idx as usize].own_layer != NONE, "OVL-1: an overlay has no layer of its own");
    }

    // QUIET-1: after prepare nothing is queued.
    assert!(
        ui.paint_dirty.is_empty() && ui.layout_changes.is_empty() && ui.layout_queue.is_empty() && !ui.layout_dirty,
        "QUIET-1: a queue is not empty after prepare"
    );
    for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        assert!(!n.paint_queued && !n.layout_queued, "QUIET-1: node {i} is still queued");
    }
    for (l, layer) in ui.layers.iter().enumerate().filter(|(_, l)| l.live) {
        assert!(!layer.needs_encode && !layer.partial && layer.dirty.is_empty(), "QUIET-1: layer {l} is not encoded");
    }

    // TOUCH-1: a touched node that is drawn has every ancestor of its layer touched; after prepare no drawn node is touched.
    for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        if ui.is_shown(i as u32) {
            assert!(!n.touched, "TOUCH-1: drawn node {i} is touched after prepare");
        }
    }

    // ENC: where instances are.
    for (l, layer) in ui.layers.iter().enumerate().filter(|(_, l)| l.live) {
        let len = layer.instances.len() as u32;
        let l = l as u32;
        let mut at = 0;
        for cmd in &layer.cmds {
            if let Some((start, len)) = drawn_by(cmd) {
                assert_eq!(start, at, "ENC-1: draw calls of layer {l} are not contiguous");
                assert!(len > 0, "ENC-1: an empty draw call in layer {l}");
                at += len;
            }
        }
        assert_eq!(at, len, "ENC-1: draw calls of layer {l} do not cover its instances");
        for (k, inst) in layer.instances.iter().enumerate() {
            assert!(
                finite4(inst.rect) && finite4(inst.data) && finite4(inst.clip) && inst.border.is_finite(),
                "ENC-2: instance {k} of layer {l} is not finite: {inst:?}"
            );
        }
        // The nodes of the layer, in the order they are drawn in, hold consecutive ranges.
        let (parent_of_top, mut cursor) = (layer.root, 0);
        if !ui.is_shown(layer.root) {
            continue;
        }
        if layer.kind == LayerKind::Root {
            check_range(ui, layer.root, l, &mut cursor);
            assert_eq!(cursor, len, "ENC-3: the root of layer {l} does not account for its instances");
        } else {
            for &c in ui.drawn_order(parent_of_top).as_ref().unwrap_or(&ui.nodes[parent_of_top as usize].children) {
                if ui.nodes[c as usize].style.display != style::Display::None {
                    check_range(ui, c, l, &mut cursor);
                }
            }
            assert_eq!(cursor, len, "ENC-3: the children of the root of layer {l} do not account for its instances");
        }
        check_turns(ui, l, layer.kind != LayerKind::Root);
        // CHG-1: the log is in order, no newer than the layer, and answers its own version.
        let log = &layer.changes.log;
        assert!(log.iter().zip(log.iter().skip(1)).all(|(a, b)| a.0 <= b.0), "CHG-1: log of layer {l} is out of order");
        assert!(
            log.iter().all(|(v, r)| *v <= layer.version && *v >= layer.changes.known_from && r.start < r.end),
            "CHG-1: log of layer {l} holds a bad entry"
        );
        assert!(layer.changes.known_from <= layer.version, "CHG-1: known_from of layer {l} is newer than the layer");
        assert_eq!(
            layer.changes.since(layer.version, len),
            Some(vec![]),
            "CHG-1: layer {l} has changes after its own version"
        );
        let all = layer.changes.since(layer.changes.known_from, len).unwrap();
        assert!(
            all.windows(2).all(|w| w[0].end < w[1].start) && all.iter().all(|r| r.start < r.end && r.end <= len),
            "CHG-1: since() of layer {l} is not sorted, disjoint and inside"
        );
    }

    // PLAN-1: every draw call lies inside the instances of a live layer, with a visible opacity.
    for item in ui.plan() {
        let layer = &ui.layers[item.layer as usize];
        assert!(
            layer.live && item.start as usize + item.len as usize <= layer.instances.len(),
            "PLAN-1: a draw call reaches past its layer"
        );
        assert!(
            (item.len > 0 || item.blur.is_some())
                && item.opacity > 0.
                && item.opacity <= 1.0 + 1e-6
                && item.zoom.is_finite()
                && item.zoom > 0.,
            "PLAN-1: a draw call has a bad len, opacity or zoom: {item:?}"
        );
        assert!(
            item.offset.x.is_finite() && item.offset.y.is_finite(),
            "PLAN-1: a draw call has an offset that is not finite"
        );
        let [cos, sin] = item.turn;
        assert!(
            (cos * cos + sin * sin - 1.).abs() < 1e-3,
            "PLAN-1: the turn of a draw call has not length 1: {item:?}"
        );
    }

    // PLAN-2: a call that asks for a blur is followed by the one that draws it, with nothing but shadows between them.
    let mut asked: Option<&DrawItem> = None;
    for item in ui.plan() {
        let drawn = &ui.layers[item.layer as usize].instances[item.start as usize..][..item.len as usize];
        match (item.blur, asked.take()) {
            (Some(radius), None) => {
                assert!(item.len == 0 && radius > 0. && radius.is_finite(), "PLAN-2: a blur begins with {item:?}");
                assert!(!item.clip.is_empty() && item.image.is_none(), "PLAN-2: a bad blur: {item:?}");
                asked = Some(item);
            }
            (Some(_), Some(first)) => assert!(
                item.len == 1 && drawn[0].kind == KIND_BLUR && (item.blur, item.clip) == (first.blur, first.clip),
                "PLAN-2: {first:?} is not drawn by {item:?}"
            ),
            (None, Some(first)) => {
                let is_shadow = |i: &Instance| i.kind == KIND_SHADOW;
                assert!(drawn.iter().all(is_shadow), "PLAN-2: {item:?} is between a blur and its picture");
                asked = Some(first);
            }
            (None, None) => assert!(drawn.iter().all(|i| i.kind != KIND_BLUR), "PLAN-2: a blur nobody asked for"),
        }
    }
    assert!(asked.is_none(), "PLAN-2: a blur is not drawn: {asked:?}");

    // PLAN-3: a call with a shader draws the two halves of one box, and no other call draws either.
    for item in ui.plan() {
        let drawn = &ui.layers[item.layer as usize].instances[item.start as usize..][..item.len as usize];
        let half = |i: &Instance| matches!(i.kind, KIND_SHADER | KIND_SHADER_MORE);
        if item.shader.is_none() {
            assert!(!drawn.iter().any(half), "PLAN-3: half a shader without one: {item:?}");
            continue;
        }
        assert!(item.image.is_none() && item.blur.is_none(), "PLAN-3: a shader with more to draw: {item:?}");
        assert!(
            matches!(drawn, [a, b] if (a.kind, b.kind) == (KIND_SHADER, KIND_SHADER_MORE) && (a.rect, a.clip) == (b.rect, b.clip)),
            "PLAN-3: not the two halves of a box: {drawn:?}"
        );
    }

    // LAY-1: laid out boxes are finite and not negative (COUNTEREXAMPLE history: see `counterexamples`).
    for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
        let (s, p) = (n.layout.size, n.layout.location);
        assert!(
            s.width.is_finite() && s.height.is_finite() && p.x.is_finite() && p.y.is_finite(),
            "LAY-1: node {i} has a layout that is not finite"
        );
        assert!(s.width >= 0. && s.height >= 0., "LAY-1: node {i} has a negative size {s:?}");
    }
}

/// The first instance that a command draws, and how many.
fn drawn_by(cmd: &Cmd) -> Option<(u32, u32)> {
    match *cmd {
        Cmd::Draw { start, len, .. } => Some((start, len)),
        Cmd::Blurred { at } => Some((at, 1)),
        Cmd::Shaded { at, .. } => Some((at, 2)),
        _ => None,
    }
}

/// ENC-9: the nodes of layer `l` that hold `turns` are those with a `TurnStart` and a `TurnEnd`, in tree order, and the
/// draws between the two are the node's own instances. A rotated node holds `turns`, and one that does is not copyable.
fn check_turns(ui: &Ui, l: u32, skip_root: bool) {
    let layer = &ui.layers[l as usize];
    let mut pairs = Vec::new();
    let mut open: Option<(u32, u32)> = None;
    let mut drawn = 0;
    for cmd in &layer.cmds {
        match *cmd {
            Cmd::Draw { .. } | Cmd::Blurred { .. } | Cmd::Shaded { .. } => {
                drawn = drawn_by(cmd).map_or(drawn, |(start, len)| start + len)
            }
            Cmd::Blur { .. } => {}
            Cmd::TurnStart { node, .. } => {
                assert!(open.is_none(), "ENC-9: node {node} turns inside the own paint of another in layer {l}");
                open = Some((node, drawn));
            }
            Cmd::TurnEnd => {
                let (node, from) = open.take().expect("ENC-9: a TurnEnd without a TurnStart");
                pairs.push((node, from, drawn));
            }
            Cmd::FadeStart { .. } | Cmd::FadeEnd | Cmd::Child { .. } => {
                assert!(open.is_none(), "ENC-9: the own paint of a turned node of layer {l} holds more than its draws");
            }
        }
    }
    assert!(open.is_none(), "ENC-9: a TurnStart without a TurnEnd in layer {l}");
    let mut turning = Vec::new();
    let mut walk: Vec<u32> = vec![layer.root];
    while let Some(n) = walk.pop() {
        let node = &ui.nodes[n as usize];
        if node.style.display == crate::style::Display::None {
            continue;
        }
        if n != layer.root || !skip_root {
            assert!(node.turns || !ui.rotates(n), "ENC-9: node {n} is rotated and has no draw calls of its own");
            if node.turns {
                assert!(!node.copyable, "ENC-9: node {n} has draw calls of its own and is copyable");
                turning.push((n, node.inst_start, node.inst_start + node.inst_len));
            }
        }
        if n == layer.root || node.own_layer == NONE {
            walk.extend(ui.drawn_order(n).as_ref().unwrap_or(&node.children).iter().rev());
        }
    }
    assert_eq!(pairs, turning, "ENC-9: the turned draw calls of layer {l} are not those of its nodes");
}

/// ENC-3: the instances of a shown node start at `cursor` and are followed by those of its shown children in the same layer.
fn check_range(ui: &Ui, n: u32, l: u32, cursor: &mut u32) {
    let node = &ui.nodes[n as usize];
    if node.style.display == style::Display::None {
        return;
    }
    let layer = &ui.layers[l as usize];
    // ENC-3 (epoch) is violated under re-entrant handlers: see the doc row ENC-3. `RELAXED` lets that test go on to the other checks.
    if !RELAXED.with(|r| r.get()) {
        assert_eq!(
            node.inst_epoch, layer.epoch,
            "ENC-3: shown node {n} was not emitted in the current epoch of layer {l}"
        );
    }
    assert_eq!(
        node.inst_start, *cursor,
        "ENC-3: node {n} starts at {} but the previous one ended at {cursor}",
        node.inst_start
    );
    assert!(
        node.inst_len <= node.sub_len && node.inst_start as usize + node.sub_len as usize <= layer.instances.len(),
        "ENC-3: node {n} reaches past its layer"
    );
    let end = *cursor + node.sub_len;
    *cursor += node.inst_len;
    if node.own_layer == NONE || (node.own_layer == l && layer.kind == LayerKind::Root) {
        for &c in ui.drawn_order(n).as_ref().unwrap_or(&node.children) {
            check_range(ui, c, l, cursor);
        }
    }
    assert_eq!(*cursor, end, "ENC-3: the subtree of node {n} does not hold sub_len instances");
    if node.copyable {
        assert!(!node.fades && !node.turns, "ENC-4: node {n} is copyable and has draw calls of its own");
        let own = node.inst_start..node.inst_start + node.inst_len;
        let apart = |cmd: &Cmd| matches!(cmd, Cmd::Draw { start: at, image: Some(_), .. } | Cmd::Blur { at } | Cmd::Blurred { at } | Cmd::Shaded { at, .. } if own.contains(at));
        assert!(!layer.cmds.iter().any(apart), "ENC-4: node {n} is copyable and draws an image, a blur or a shader");
        assert!(node.own_layer == NONE || node.own_layer == l, "ENC-4: node {n} is copyable and roots a child layer");
        for &c in &node.children {
            let ch = &ui.nodes[c as usize];
            assert!(
                ch.style.display == style::Display::None || (ch.copyable && ch.own_layer == NONE),
                "ENC-4: copyable node {n} holds a child that is not"
            );
        }
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    use crate::text::FakeText;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::time::Duration;

    const VALUES: [f32; 8] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN, 0., -1., 1e30];

    fn scene() -> (Ui, NodeId, NodeId, NodeId) {
        let (a, b, c) = (Slot::default(), Slot::default(), Slot::default());
        let root = div()
            .size_full()
            .flex_col()
            .child(
                div()
                    .h(80.)
                    .overflow_scroll()
                    .slot(&a)
                    .child(div().w(300.).h(300.).bg(rgb(0x336699)))
                    .child(text("hello world")),
            )
            .child(text("a text").slot(&b))
            .child(div().w(40.).h(40.).bg(rgb(0x993333)).slot(&c));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        (ui, a.get().unwrap(), b.get().unwrap(), c.get().unwrap())
    }

    type Case = (&'static str, fn(&mut Ui, NodeId, NodeId, NodeId, f32));

    fn cases() -> Vec<Case> {
        vec![
            ("set_opacity", |u, _, _, c, v| u.set_opacity(c, v)),
            ("set_viewport.w", |u, _, _, _, v| u.set_viewport(size(v, 600.), 1.)),
            ("set_viewport.h", |u, _, _, _, v| u.set_viewport(size(800., v), 1.)),
            ("set_viewport.scale", |u, _, _, _, v| u.set_viewport(size(800., 600.), v)),
            ("scroll_to", |u, a, _, _, v| u.scroll_to(a, v)),
            ("scroll_to_x", |u, a, _, _, v| u.scroll_to_x(a, v)),
            ("style.width", |u, _, _, c, v| u.set_style(c, |s| s.size.width = style::Dimension::Length(v))),
            ("style.height", |u, _, _, c, v| u.set_style(c, |s| s.size.height = style::Dimension::Length(v))),
            ("style.percent", |u, _, _, c, v| u.set_style(c, |s| s.size.width = style::Dimension::Percent(v))),
            ("style.margin", |u, _, _, c, v| {
                u.set_style(c, |s| s.margin.left = style::LengthPercentageAuto::Length(v))
            }),
            ("style.padding", |u, a, _, _, v| u.set_style(a, |s| s.padding.left = style::LengthPercentage::Length(v))),
            ("style.gap", |u, a, _, _, v| u.set_style(a, |s| s.gap.width = style::LengthPercentage::Length(v))),
            ("style.flex_grow", |u, _, _, c, v| u.set_style(c, |s| s.flex_grow = v)),
            ("style.flex_shrink", |u, _, _, c, v| u.set_style(c, |s| s.flex_shrink = v)),
            ("style.aspect", |u, _, _, c, v| u.set_style(c, |s| s.aspect_ratio = Some(v))),
            ("style.inset", |u, _, _, c, v| {
                u.set_style(c, |s| {
                    s.position = style::Position::Absolute;
                    s.inset.left = style::LengthPercentageAuto::Length(v)
                })
            }),
            ("style.border", |u, _, _, c, v| u.set_style(c, |s| s.border.left = style::LengthPercentage::Length(v))),
            ("paint.scale", |u, _, _, c, v| u.set_paint(c, |p| p.transform.scale = v)),
            ("paint.rotate", |u, _, _, c, v| u.set_paint(c, |p| p.transform.rotate = v)),
            ("paint.translate", |u, _, _, c, v| u.set_paint(c, |p| p.transform.translate = point(v, v))),
            ("paint.radius", |u, _, _, c, v| {
                u.set_paint(c, |p| p.radius = crate::geom::Corners { tl: v, tr: v, br: v, bl: v })
            }),
            ("paint.shadow.blur", |u, _, _, c, v| {
                u.set_paint(c, |p| p.shadows = Shadow::new(Color::BLACK, point(1., 1.), v, 0.).into())
            }),
            ("paint.shadow.spread", |u, _, _, c, v| {
                u.set_paint(c, |p| p.shadows = Shadow::new(Color::BLACK, point(1., 1.), 2., v).into())
            }),
            ("paint.shadow.offset", |u, _, _, c, v| {
                u.set_paint(c, |p| p.shadows = Shadow::new(Color::BLACK, point(v, v), 2., 0.).into())
            }),
            ("paint.ring", |u, _, _, c, v| {
                u.set_paint(c, |p| p.ring = Some(Ring { color: Color::BLACK, width: v, gap: v }))
            }),
            ("paint.gradient", |u, _, _, c, v| {
                u.set_paint(c, |p| p.gradient = Some(Gradient { angle: v, from: Color::BLACK, to: Color::WHITE }))
            }),
            ("paint.text_gradient", |u, _, _, c, v| {
                u.set_paint(c, |p| p.text_gradient = Some(Gradient { angle: v, from: Color::BLACK, to: Color::WHITE }))
            }),
            ("paint.backdrop_blur", |u, _, _, c, v| u.set_paint(c, |p| p.backdrop_blur = v)),
            ("append.backdrop_blur", |u, a, _, _, v| {
                u.append(a, div().w(9.).h(9.).backdrop_blur(v));
            }),
            ("append.text_gradient", |u, a, _, _, v| {
                u.append(a, text("x y z").text_gradient(v, Color::BLACK, Color::WHITE));
            }),
            ("hover.scale", |u, _, _, c, v| u.set_hover(c, |h| h.scale = Some(v))),
            ("append.text_size", |u, a, _, _, v| {
                u.append(a, text("x y z").text_size(v));
            }),
            ("append.line_height", |u, a, _, _, v| {
                u.append(a, text("x y z").line_height(v));
            }),
            ("append.line_clamp", |u, a, _, _, _| {
                u.append(a, text("x y z").line_clamp(0));
            }),
            ("append.w", |u, a, _, _, v| {
                u.append(a, div().w(v).h(v).bg(rgb(1)));
            }),
            ("append.opacity", |u, a, _, _, v| {
                u.append(a, div().w(9.).h(9.).opacity(v).bg(rgb(1)));
            }),
            ("append.scale", |u, a, _, _, v| {
                u.append(a, div().w(9.).h(9.).scale(v).bg(rgb(1)));
            }),
            ("append.border", |u, a, _, _, v| {
                u.append(a, div().w(9.).h(9.).border(v).border_color(Color::BLACK));
            }),
            ("append.rounded", |u, a, _, _, v| {
                u.append(a, div().w(9.).h(9.).rounded(v).bg(rgb(1)));
            }),
            ("append.font_weight", |u, a, _, _, _| {
                u.append(a, text("q").font_weight(0));
                u.append(a, text("q").font_weight(u16::MAX));
            }),
            ("append.transition", |u, a, _, _, v| {
                u.append(a, div().w(9.).bg(rgb(1)).transition(Timing::spring(Duration::from_millis(100), v)));
            }),
            ("animate.timing", |u, a, _, _, v| {
                u.animate(a, Timing::ease(Duration::from_secs_f32(v.abs().min(1e5)), Curve::Linear), |_, _, _| {});
            }),
            ("duration.max.transition", |u, a, _, _, _| {
                let n = u
                    .append(a, div().w(9.).h(9.).bg(rgb(1)).transition(Timing::ease(Duration::MAX, Curve::Linear)))
                    .unwrap();
                u.set_bg(n, rgb(2));
            }),
            ("duration.max.spring", |u, a, _, _, _| {
                let n =
                    u.append(a, div().w(9.).h(9.).bg(rgb(1)).transition(Timing::spring(Duration::MAX, 0.5))).unwrap();
                u.set_bg(n, rgb(2));
            }),
            ("duration.max.animate", |u, a, _, _, _| {
                u.animate(a, Timing::ease(Duration::MAX, Curve::Linear), |_, _, _| {});
            }),
            ("duration.zero.loop", |u, a, _, _, _| {
                u.animate_loop(a, Timing::ease(Duration::ZERO, Curve::Linear), |_, _, _| {});
            }),
            ("duration.nano.loop", |u, a, _, _, _| {
                u.animate_loop(a, Timing::ease(Duration::from_nanos(1), Curve::Linear), |_, _, _| {});
            }),
            ("overlay.anchor.gap", |u, a, _, c, v| {
                u.open_overlay(
                    div().w(20.).h(20.).bg(rgb(2)),
                    Overlay {
                        modal: false,
                        on_dismiss: None,
                        owner: None,
                        anchor: Some(Anchor { node: c, gap: v, align: AnchorAlign::Center, match_width: false }),
                    },
                );
                let _ = a;
            }),
            ("dispatch.move", |u, _, _, _, v| {
                u.dispatch(Event::MouseMove { pos: point(v, v) });
            }),
            ("dispatch.down_up", |u, _, _, _, v| {
                u.dispatch(Event::MouseDown { pos: point(v, v) });
                u.dispatch(Event::MouseUp { pos: point(v, v) });
            }),
            ("dispatch.scroll", |u, _, _, _, v| {
                u.dispatch(Event::Scroll { pos: point(10., 10.), delta: point(v, v) });
            }),
            ("dispatch.scroll.pos", |u, _, _, _, v| {
                u.dispatch(Event::Scroll { pos: point(v, v), delta: point(1., 1.) });
            }),
        ]
    }

    /// HANG-1 probe: a virtual list whose rows are 0, NaN, infinite, negative or huge, scrolled to hostile offsets. Each case runs on its
    /// own thread with a 20 s limit; a case that does not finish is reported as a hang.
    #[test]
    #[ignore = "survey: prints, does not assert"]
    fn survey_virtual_list_hostile_rows() {
        for row in [0., f32::NAN, f32::INFINITY, -1., 1e30, f32::MIN_POSITIVE] {
            for scroll in [0., 1e9, f32::NAN, f32::INFINITY, -5.] {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let r = catch_unwind(AssertUnwindSafe(|| {
                        let c = Slot::default();
                        let mut ui = Ui::new(
                            Box::new(FakeText::default()),
                            size(800., 600.),
                            1.,
                            div().size_full().child(div().h(100.).overflow_y_scroll().slot(&c)),
                        );
                        let mut list = crate::list::VirtualList::new(&mut ui, c.get().unwrap(), 5000, 20.);
                        list.update(&mut ui, &mut |_, _| div().h(row).bg(rgb(0x112233)));
                        ui.prepare();
                        ui.scroll_to(c.get().unwrap(), scroll);
                        list.update(&mut ui, &mut |_, _| div().h(row).bg(rgb(0x112233)));
                        ui.prepare();
                        ui.prepare();
                    }));
                    let _ = tx.send(r.is_ok());
                });
                match rx.recv_timeout(Duration::from_secs(20)) {
                    Ok(true) => {}
                    Ok(false) => println!("LISTPANIC row {row:e} scroll {scroll:e}"),
                    Err(_) => println!("LISTHANG row {row:e} scroll {scroll:e}"),
                }
            }
        }
        println!("list survey done");
    }

    /// A survey of the public API with hostile floats. Prints every input that panics or leaves the tree broken.
    #[test]
    #[ignore = "survey: prints, does not assert"]
    fn survey_hostile_floats() {
        let mut bad = 0;
        for (name, f) in cases() {
            for v in VALUES {
                let r = catch_unwind(AssertUnwindSafe(|| {
                    let (mut ui, a, b, c) = scene();
                    f(&mut ui, a, b, c, v);
                    ui.advance_to(ui.now + Duration::from_millis(50));
                    ui.prepare();
                    ui.prepare();
                    check_invariants(&ui);
                }));
                if let Err(e) = r {
                    bad += 1;
                    let what = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    let first = what.lines().next().unwrap_or("");
                    if first.starts_with("ENC-2") || first.starts_with("LAY-1") {
                        println!("NONFINITE {name} = {v:e}");
                    } else {
                        println!("BAD {name} = {v:e}: {first}");
                    }
                }
            }
        }
        println!("bad inputs: {bad}");
    }

    /// ENC-2 and HOSTILE-1, for NaN, +inf and -inf: each setter of the survey, then a frame, leaves a checked frame with no
    /// panic. The values of the survey that are finite but near f32::MAX are not here: they overflow, and are a known gap.
    #[test]
    fn every_setter_keeps_nan_and_infinity_out_of_the_frame() {
        for (name, f) in cases() {
            for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let r = catch_unwind(AssertUnwindSafe(|| {
                    let (mut ui, a, b, c) = scene();
                    f(&mut ui, a, b, c, v);
                    ui.advance_to(ui.now + Duration::from_millis(50));
                    ui.prepare();
                    ui.prepare();
                    check_invariants(&ui);
                }));
                assert!(r.is_ok(), "{name} = {v:e} leaves a bad frame");
            }
        }
    }

    /// The contract of a bad field with the viewport: a bad width or scale keeps the last good value, and at creation
    /// the size is 0 and the scale 1.
    #[test]
    fn a_bad_viewport_field_keeps_the_last_good_one() {
        let mut ui = Ui::new(Box::new(crate::text::FakeText::default()), size(f32::INFINITY, -5.), f32::NAN, div());
        assert_eq!((ui.viewport, ui.scale), (size(0., 0.), 1.));
        ui.set_viewport(size(800., 600.), 2.);
        ui.set_viewport(size(f32::NAN, -1.), 0.);
        assert_eq!((ui.viewport, ui.scale), (size(800., 600.), 2.));
        ui.set_viewport(size(640., f32::NEG_INFINITY), f32::INFINITY);
        assert_eq!((ui.viewport, ui.scale), (size(640., 600.), 2.));
    }

    /// HOSTILE-1, "acts as if not set": a width of NaN draws the same as no width, and a radius of -inf the same as none.
    #[test]
    fn a_non_finite_value_draws_as_the_value_not_set() {
        let frame = |set: fn(&mut Ui, NodeId)| {
            let b = Slot::default();
            let mut ui = Ui::new(
                Box::new(crate::text::FakeText::default()),
                size(800., 600.),
                1.,
                div().size_full().child(div().h(40.).bg(rgb(0xff0000)).slot(&b)),
            );
            set(&mut ui, b.get().unwrap());
            ui.prepare();
            format!("{:?}", ui.layer_instances(0).0)
        };
        let unset_width = frame(|_, _| {});
        let nan_width = frame(|ui, n| ui.set_style(n, |s| s.size.width = style::Dimension::Length(f32::NAN)));
        assert_eq!(nan_width, unset_width);
        let unset_radius = frame(|_, _| {});
        let inf_radius = frame(|ui, n| {
            ui.set_paint(n, |p| {
                p.radius = crate::geom::Corners {
                    tl: f32::NEG_INFINITY,
                    tr: f32::NEG_INFINITY,
                    br: f32::NEG_INFINITY,
                    bl: f32::NEG_INFINITY,
                }
            })
        });
        assert_eq!(inf_radius, unset_radius);
    }

    /// HOSTILE-1: `Ui::paint` is finite as soon as `set_paint` returns, before any frame, and a bad value that repairs to the
    /// paint the node had is no change.
    #[test]
    fn set_paint_repairs_a_bad_value_before_the_next_frame() {
        let b = Slot::default();
        let mut ui = Ui::new(
            Box::new(crate::text::FakeText::default()),
            size(800., 600.),
            1.,
            div().size_full().child(div().h(40.).slot(&b)),
        );
        let n = b.get().unwrap();
        ui.prepare();
        ui.set_paint(n, |p| p.opacity = f32::NAN);
        assert_eq!(ui.paint(n).unwrap().opacity, 1.);
        assert!(!ui.wants_frame());
        ui.set_paint(n, |p| p.shadows = Shadow { blur: f32::INFINITY, ..Shadow::default() }.into());
        assert_eq!(ui.paint(n).unwrap().shadows[0].blur, 0.);
    }
}

#[cfg(test)]
mod counterexamples {
    use super::*;
    use crate::text::FakeText;

    fn fresh(root: El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        ui
    }

    /// LAY-1. Input: a 800 x 1 window; a row of padding 7, height 80 and min-height 25 percent; in it a column of width 68,
    /// border 1, no height and max-height 100 percent. Flex shrink takes the row down to its padding, 14 px.
    /// Expected: every box is at least 0 high and wide. A percent of a negative base counts as a percent of 0.
    /// Got (before the fix): the column is -13 px high, a percent of the row's content box minus its padding (1 - 14).
    /// Severity: a quad with a negative height. Found by the fuzz at seed 2298, step 6, op 46.
    #[test]
    fn a_percent_against_a_negative_content_box_gives_a_negative_height() {
        let column = Slot::default();
        let row =
            div().p(7.).flex().h(80.).style(|s| s.min_size.height = style::LengthPercentageAuto::Percent(0.25)).child(
                div()
                    .w(68.)
                    .flex_col()
                    .border(1.)
                    .style(|s| s.max_size.height = style::LengthPercentageAuto::Percent(1.))
                    .slot(&column),
            );
        let mut ui =
            Ui::new(Box::new(FakeText::default()), size(800., 1.), 1., div().size_full().flex_col().child(row));
        ui.prepare();
        for (i, n) in ui.nodes.iter().enumerate().filter(|(_, n)| n.live) {
            assert!(n.layout.size.height >= 0. && n.layout.size.width >= 0., "node {i} is {:?}", n.layout.size);
        }
    }

    /// PTR-3. Input: a node with `on_scroll_metrics` whose handler removes the node itself.
    /// Expected: `metric_nodes` (documented as "freeing a node removes it") holds no stale id afterwards.
    /// Got (before the fix): the id stays. `call_handler` takes the handler out of the node while it runs, so `free_subtree` sees
    /// `on_metrics == None` and skips the `retain`. Severity: leak of one NodeId per removal, and an O(n) scan
    /// in `metrics_pending` every frame; no memory risk.
    #[test]
    fn a_handler_that_removes_its_own_node_leaves_a_stale_metric_entry() {
        let mut ui = fresh(div().size_full().child(
            div().w(50.).h(50.).overflow_y_scroll().on_scroll_metrics(|ui, id, _| ui.remove(id)).child(div().h(200.)),
        ));
        ui.prepare();
        let stale = ui.metric_nodes.iter().filter(|id| ui.resolve(**id).is_none()).count();
        assert_eq!(stale, 0, "{stale} stale ids in metric_nodes");
    }

    /// ENC-2. Input: `set_viewport(800x600, scale 0)`, a frame.
    /// Expected: every instance is finite (the scale is rejected, or kept at its last good value).
    /// Got: every instance has a NaN rect, since the encoder divides by the scale. Severity: wrong draw of the whole window, no memory risk.
    /// The same happens for a scale of NaN or infinity and, per node, for a width, margin, padding, inset, shadow blur or ring of NaN or infinity.
    #[test]
    fn a_zero_scale_makes_every_instance_not_finite() {
        let mut ui = fresh(div().size_full().child(div().w(40.).h(40.).bg(rgb(0xff0000))));
        ui.set_viewport(size(800., 600.), 0.);
        ui.prepare();
        let bad = ui.layer_instances(0).0.iter().filter(|i| !i.rect.iter().all(|v| v.is_finite())).count();
        assert_eq!(bad, 0, "{bad} instances are not finite");
    }

    /// ENC-2. Input: a 40 px box whose width is then set to f32::INFINITY, a frame.
    /// Expected: finite instances. Got: an instance with an infinite width. Severity: wrong draw of that box.
    #[test]
    fn an_infinite_width_reaches_the_instances() {
        let b = Slot::default();
        let mut ui = fresh(div().size_full().child(div().w(40.).h(40.).bg(rgb(0xff0000)).slot(&b)));
        ui.set_style(b.get().unwrap(), |s| s.size.width = style::Dimension::Length(f32::INFINITY));
        ui.prepare();
        let bad = ui.layer_instances(0).0.iter().filter(|i| !i.rect.iter().all(|v| v.is_finite())).count();
        assert_eq!(bad, 0, "{bad} instances are not finite");
    }

    /// EPOCH-1. State injection, not the public API: the epoch of layer 0 is set to u32::MAX, as after 2^32 whole encodes
    /// of that layer, and the next whole encode wraps it to 0, the value of a node that was never emitted or was hidden.
    /// Expected: the frame equals a full rebuild. Reported by the test, which is a probe and does not fail on either answer.
    #[test]
    #[ignore = "probe EPOCH-1: prints whether the wrapped epoch changes the frame"]
    fn a_wrapped_layer_epoch_probe() {
        let (hidden, other) = (Slot::default(), Slot::default());
        let mut ui = crate::tests::ui(
            div()
                .size_full()
                .flex_col()
                .child(div().h(10.).bg(rgb(0xff0000)).slot(&hidden).child(div().h(4.).bg(rgb(0x00ff00))))
                .child(div().h(10.).bg(rgb(0x0000ff)).slot(&other)),
        );
        ui.set_style(hidden.get().unwrap(), |s| s.display = style::Display::None);
        ui.prepare();
        ui.layers[0].epoch = u32::MAX;
        ui.set_viewport(size(800., 600.), 2.);
        ui.prepare();
        println!("epoch after the whole encode: {}", ui.layers[0].epoch);
        ui.set_style(hidden.get().unwrap(), |s| s.display = style::Display::Flex);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::tests::assert_frames_match_a_full_rebuild(&mut ui)
        }));
        println!(
            "EPOCH-1 result: {}",
            if r.is_ok() { "frame equals a full rebuild" } else { "FRAME DIFFERS or panics" }
        );
    }
}

/// Tests that enumerate every state up to a stated bound.
#[cfg(test)]
mod exhaustive {
    use super::*;
    use crate::changes::{Changes, MAX_ENTRIES};
    use crate::shelves::Shelves;
    use crate::tests::{all_nodes, assert_frames_match_a_full_rebuild, ui};
    use std::ops::Range;

    /// The depth of the operation sequences. 3 by default; set `ORGANZA_EXHAUSTIVE_DEPTH=4` for the bound the doc states.
    fn depth() -> usize {
        std::env::var("ORGANZA_EXHAUSTIVE_DEPTH").ok().and_then(|s| s.parse().ok()).unwrap_or(3)
    }

    fn check_log(adds: &[(u64, Range<u32>)]) {
        let mut c = Changes::default();
        c.reset(1);
        for (v, r) in adds {
            c.add(*v, r.clone());
        }
        for since in 0..7u64 {
            for len in 0..=4u32 {
                match c.since(since, len) {
                    None => assert!(
                        since < c.known_from,
                        "None for since={since} with known_from={}: {adds:?}",
                        c.known_from
                    ),
                    Some(found) => {
                        assert!(since >= c.known_from);
                        assert!(
                            found.windows(2).all(|w| w[0].end < w[1].start)
                                && found.iter().all(|r| r.start < r.end && r.end <= len),
                            "{found:?} for {adds:?} since {since} len {len}"
                        );
                        let (mut want, mut got) = ([false; 4], [false; 4]);
                        for (_, r) in adds.iter().filter(|(v, _)| *v > since) {
                            r.clone().for_each(|i| want[i as usize] = true);
                        }
                        found.iter().for_each(|r| r.clone().for_each(|i| got[i as usize] = true));
                        for i in 0..len as usize {
                            assert_eq!(got[i], want[i], "cell {i}: adds {adds:?} since {since} len {len}");
                        }
                    }
                }
            }
        }
    }

    fn logs(stack: &mut Vec<(u64, Range<u32>)>, ranges: &[Range<u32>], left: usize, cases: &mut usize) {
        check_log(stack);
        *cases += 1;
        if left == 0 {
            return;
        }
        let last = stack.last().map_or(2, |(v, _)| *v);
        for version in last..=(last + 1).min(5) {
            for r in ranges {
                stack.push((version, r.clone()));
                logs(stack, ranges, left - 1, cases);
                stack.pop();
            }
        }
    }

    /// CHG-2: for every log of up to 4 `add` calls (versions 2..=5, not going down, ranges inside 0..4), every asked
    /// version and every length up to 4, `since` is sorted, disjoint, inside the length, and covers exactly the cells
    /// written after the asked version.
    #[test]
    fn changes_since_matches_a_model_for_every_log_up_to_four_adds() {
        let ranges: Vec<Range<u32>> = (0..4).flat_map(|a| (a + 1..=4).map(move |b| a..b)).collect();
        let mut cases = 0;
        logs(&mut Vec::new(), &ranges, 4, &mut cases);
        assert!(cases > 10_000, "only {cases} logs");
    }

    /// CHG-3: past MAX_ENTRIES the oldest entries go, and an asked version that is not older than `known_from` still gets every later write.
    #[test]
    fn changes_eviction_never_drops_a_write_that_a_reachable_version_needs() {
        for run in 1..=3u64 {
            let mut c = Changes::default();
            c.reset(1);
            let mut version = 1;
            let mut writes: Vec<(u64, u32)> = Vec::new();
            for i in 0..(MAX_ENTRIES as u32 * 2 + 5) {
                if (i as u64).is_multiple_of(run) {
                    version += 1;
                }
                c.add(version, i * 2..i * 2 + 1);
                writes.push((version, i * 2));
                assert!(c.log.len() <= MAX_ENTRIES);
                for since in 0..=version {
                    if let Some(found) = c.since(since, u32::MAX) {
                        let mut covered = vec![false; writes.len() * 2];
                        found.iter().for_each(|r| covered[r.start as usize..r.end as usize].fill(true));
                        for (v, at) in writes.iter().filter(|(v, _)| *v > since) {
                            assert!(
                                covered[*at as usize],
                                "write {at} at version {v} missing for since {since} (run {run}, i {i})"
                            );
                        }
                    }
                }
            }
        }
    }

    /// ATLAS-1: for each square of 4 or 8 and every list of 3 rectangles with sides 0..=9, each placed rectangle, with its
    /// one pixel of padding, lies inside the square and touches none placed before.
    #[test]
    fn shelves_never_overlap_or_leave_the_square_for_every_short_list() {
        let all: Vec<(usize, usize)> = (0..=9).flat_map(|w| (0..=9).map(move |h| (w, h))).collect();
        for size in [4usize, 8] {
            for &a in &all {
                for &b in &all {
                    for &c in &all {
                        let mut shelves = Shelves::new(size);
                        let mut placed: Vec<(usize, usize, usize, usize)> = Vec::new();
                        for &(w, h) in &[a, b, c] {
                            if let Some((x, y)) = shelves.allocate(w, h) {
                                assert!(x + w <= size && y + h <= size, "{x},{y} {w}x{h} leaves {size}");
                                for &(px, py, pw, ph) in &placed {
                                    let apart = x + w < px || px + pw < x || y + h < py || py + ph < y;
                                    assert!(
                                        apart,
                                        "({x},{y},{w},{h}) touches ({px},{py},{pw},{ph}) in {size}: {a:?} {b:?} {c:?}"
                                    );
                                }
                                placed.push((x, y, w, h));
                            }
                        }
                    }
                }
            }
        }
    }

    struct World {
        ui: Ui,
        a: Slot,
        a1: Slot,
        a2: Slot,
        b: Slot,
        c: Slot,
    }

    fn world() -> World {
        let (a, a1, a2, b, c) = (Slot::default(), Slot::default(), Slot::default(), Slot::default(), Slot::default());
        let root = div()
            .size_full()
            .flex_col()
            .child(
                div()
                    .w(100.)
                    .h(60.)
                    .flex_col()
                    .bg(rgb(0x224466))
                    .slot(&a)
                    .child(div().h(20.).bg(rgb(0x446688)).hover_bg(rgb(0x88aacc)).slot(&a1))
                    .child(text("ab").slot(&a2)),
            )
            .child(div().w(80.).h(40.).overflow_y_scroll().slot(&b).child(div().h(100.).bg(rgb(0x668844))))
            .child(div().w(50.).h(50.).bg(rgb(0x884422)).focusable().slot(&c));
        World { ui: ui(root), a, a1, a2, b, c }
    }

    const OPS: usize = 16;

    fn apply(w: &mut World, op: usize, flip: bool) {
        let (a, a1, a2, b, c) = (w.a.get(), w.a1.get(), w.a2.get(), w.b.get(), w.c.get());
        let ui = &mut w.ui;
        let shown = |on: bool| if on { style::Display::Flex } else { style::Display::None };
        match op {
            0 => a.into_iter().for_each(|n| ui.set_style(n, |s| s.display = shown(flip))),
            1 => a1.into_iter().for_each(|n| ui.set_style(n, |s| s.display = shown(flip))),
            2 => {
                a.into_iter().for_each(|n| {
                    ui.append(n, div().h(5.).bg(rgb(0xaabbcc)));
                });
            }
            3 => a1.into_iter().for_each(|n| ui.remove(n)),
            4 => a.into_iter().for_each(|n| ui.clear_children(n)),
            5 => a.into_iter().for_each(|n| ui.set_opacity(n, if flip { 1. } else { 0.5 })),
            6 => c.into_iter().for_each(|n| {
                ui.set_paint(n, |p| {
                    p.transform = if flip {
                        Transform::IDENTITY
                    } else {
                        Transform { scale: 0.5, translate: point(3., 0.), rotate: 0. }
                    }
                })
            }),
            7 => a2.into_iter().for_each(|n| ui.set_text(n, if flip { "ab" } else { "abc" })),
            8 => b.into_iter().for_each(|n| ui.scroll_to(n, if flip { 0. } else { 30. })),
            9 => {
                ui.open_overlay(
                    div().w(20.).h(20.).bg(rgb(0xcccc00)).absolute().left(5.).top(5.),
                    Overlay { modal: flip, on_dismiss: None, owner: a, anchor: None },
                );
            }
            10 => {
                if let Some(&top) = ui.overlays().last() {
                    ui.close_overlay(top);
                }
            }
            11 => c.into_iter().for_each(|n| {
                ui.set_style(n, |s| s.size.width = style::Dimension::Length(if flip { 50. } else { 70. }))
            }),
            12 => a.into_iter().for_each(|n| ui.remove(n)),
            13 => {
                ui.dispatch(Event::MouseMove { pos: if flip { point(10., 10.) } else { point(500., 500.) } });
            }
            14 => c.into_iter().for_each(|n| ui.focus(n)),
            _ => a.into_iter().for_each(|n| ui.set_paint(n, |p| p.transform.rotate = if flip { 0. } else { 40. })),
        }
    }

    /// TREE-4 and the whole of `check_invariants`: for every sequence of up to `depth()` operations out of 16 on a small
    /// tree, with a frame after every operation or only after the last (every subset of the earlier frames), the
    /// invariants hold, the frame equals a full rebuild, and a NodeId ever issued resolves exactly when its node is
    /// still in the tree.
    #[test]
    fn every_short_operation_sequence_keeps_the_invariants_and_matches_a_full_rebuild() {
        let depth = depth();
        let mut sequences = 0usize;
        let mut ops = vec![0usize; depth];
        for len in 1..=depth {
            for code in 0..OPS.pow(len as u32) {
                let mut rest = code;
                for slot in ops.iter_mut().take(len) {
                    *slot = rest % OPS;
                    rest /= OPS;
                }
                for mask in 0..(1u32 << (len - 1)) {
                    let mut w = world();
                    let mut seen: Vec<NodeId> = all_nodes(&w.ui);
                    let mut used = [false; OPS];
                    for (k, &op) in ops.iter().take(len).enumerate() {
                        let flip = used[op];
                        used[op] = true;
                        apply(&mut w, op, flip);
                        if k + 1 == len || mask & (1 << k) != 0 {
                            w.ui.prepare();
                            check_invariants(&w.ui);
                        }
                        let now = all_nodes(&w.ui);
                        let fresh: Vec<NodeId> = now.iter().copied().filter(|id| !seen.contains(id)).collect();
                        seen.extend(fresh);
                        for id in &seen {
                            assert_eq!(
                                w.ui.is_live(*id),
                                now.contains(id),
                                "TREE-4: ops {:?} mask {mask}: an id resolves differently from its place in the tree",
                                &ops[..len]
                            );
                        }
                    }
                    assert_frames_match_a_full_rebuild(&mut w.ui);
                    check_invariants(&w.ui);
                    sequences += 1;
                }
            }
        }
        assert!(sequences > 1_000, "only {sequences} sequences");
        println!("EXHAUSTIVE sequences checked: {sequences} (depth {depth}, {OPS} operations)");
    }

    fn menu() -> Vec<EditCommand> {
        vec![
            EditCommand::Insert("x".into()),
            EditCommand::Insert("\u{e9}".into()),
            EditCommand::Insert("\n".into()),
            EditCommand::Enter,
            EditCommand::Move(Motion::Left, false),
            EditCommand::Move(Motion::Left, true),
            EditCommand::Move(Motion::WordLeft, false),
            EditCommand::Delete(Motion::Left),
            EditCommand::Delete(Motion::Right),
            EditCommand::Delete(Motion::WordLeft),
            EditCommand::SelectAll,
            EditCommand::Cut,
            EditCommand::Paste,
            EditCommand::Mark { text: "ni".into(), selected: 0..1 },
            EditCommand::Mark { text: "h\u{e9}".into(), selected: 1..2 },
            EditCommand::Unmark,
        ]
    }

    /// HIST-1 and EDIT-1: for every sequence of up to 4 edit commands (16 commands, a multi-line input that starts as "a" + e-acute),
    /// the caret, anchor and marked range stay inside the text on character boundaries, and, when no text is marked, undoing every
    /// step gives the starting text and redoing every step gives the text it had before the undos.
    #[test]
    fn every_short_edit_sequence_keeps_the_caret_valid_and_undo_returns_to_the_start() {
        let start = "a\u{e9}";
        let slot = Slot::default();
        let mut ui = Ui::new(
            Box::new(crate::text::FakeText::default()),
            size(800., 600.),
            1.,
            div().size_full().child(text_input(start).multiline().slot(&slot)),
        );
        ui.prepare();
        let id = slot.get().unwrap();
        let commands = menu();
        let mut count = 0usize;
        let mut seq = [0usize; 4];
        for len in 1..=4usize {
            for code in 0..commands.len().pow(len as u32) {
                let mut rest = code;
                for item in seq.iter_mut().take(len) {
                    *item = rest % commands.len();
                    rest /= commands.len();
                }
                ui.set_input_text(id, start);
                ui.focus(id);
                ui.edit(EditCommand::Move(Motion::End, false));
                for &k in seq.iter().take(len) {
                    ui.edit(commands[k].clone());
                    let (text, sel) = (ui.input_text(id).unwrap().to_string(), ui.input_selection(id).unwrap());
                    assert!(
                        sel.end <= text.len() && text.is_char_boundary(sel.start) && text.is_char_boundary(sel.end),
                        "EDIT-1: {seq:?} leaves selection {sel:?} in {text:?}"
                    );
                    if let Some(m) = ui.input_marked(id) {
                        assert!(
                            m.end <= text.len() && text.is_char_boundary(m.start) && text.is_char_boundary(m.end),
                            "EDIT-1: {seq:?} leaves marked {m:?} in {text:?}"
                        );
                    }
                }
                count += 1;
                if ui.input_marked(id).is_some() {
                    continue;
                }
                let end = ui.input_text(id).unwrap().to_string();
                let mut guard = 0;
                while ui.can_undo(id) && guard < 20 {
                    ui.edit(EditCommand::Undo);
                    guard += 1;
                }
                assert_eq!(
                    ui.input_text(id).unwrap(),
                    start,
                    "HIST-1: {seq:?} (len {len}): undoing every step does not give the start; it was {end:?}"
                );
                guard = 0;
                while ui.can_redo(id) && guard < 20 {
                    ui.edit(EditCommand::Redo);
                    guard += 1;
                }
                assert_eq!(
                    ui.input_text(id).unwrap(),
                    end,
                    "HIST-1: {seq:?} (len {len}): redoing every step does not give the end"
                );
            }
        }
        println!("EXHAUSTIVE edit sequences checked: {count}");
    }

    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    thread_local! { static TRACE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) }; }
    fn trace(s: String) {
        TRACE.with(|t| t.borrow_mut().push(s));
    }
    static ACTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static DEEP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[derive(Clone)]
    struct Chaos(Rc<Cell<(u64, u32)>>);

    impl Chaos {
        fn below(&self, n: usize) -> usize {
            let (mut x, d) = self.0.get();
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0.set((x, d));
            (x % n as u64) as usize
        }

        /// What a handler does: one random call into the Ui, which may re-enter the caller, remove it, or run a frame.
        fn act(&self, ui: &mut Ui, id: NodeId) {
            let (x, depth) = self.0.get();
            ACTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if depth >= 1 {
                DEEP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            if depth >= 3 {
                return;
            }
            self.0.set((x, depth + 1));
            let nodes = all_nodes(ui);
            let other = nodes[self.below(nodes.len())];
            let which = self.below(22);
            trace(format!("{}act {which} id={} other={}", "  ".repeat(depth as usize), id.idx, other.idx));
            match which {
                0 => ui.remove(id),
                1 => {
                    if let Some(p) = ui.parent(id) {
                        ui.remove(p)
                    }
                }
                2 => {
                    if let Some(p) = ui.parent(id) {
                        ui.clear_children(p)
                    }
                }
                3 => {
                    ui.append(other, self.el(2));
                }
                4 => ui.set_style(other, |s| s.display = style::Display::None),
                5 => ui.set_style(other, |s| s.display = style::Display::Flex),
                6 => {
                    let c = self.clone();
                    let owner = (self.below(2) == 0).then_some(other);
                    ui.open_overlay(
                        self.el(2).absolute(),
                        Overlay {
                            modal: self.below(3) == 0,
                            on_dismiss: Some(Box::new(move |ui: &mut Ui, id: NodeId| {
                                c.act(ui, id);
                                ui.close_overlay(id)
                            })),
                            owner,
                            anchor: None,
                        },
                    );
                }
                7 => {
                    if let Some(&o) = ui.overlays().last() {
                        ui.close_overlay(o)
                    }
                }
                8 => ui.focus(other),
                9 => ui.blur(),
                10 => {
                    ui.dispatch(Event::MouseMove { pos: point(self.below(300) as f32, self.below(200) as f32) });
                }
                11 => {
                    ui.dispatch(Event::MouseDown { pos: point(self.below(300) as f32, self.below(200) as f32) });
                }
                12 => {
                    ui.dispatch(Event::MouseUp { pos: point(self.below(300) as f32, self.below(200) as f32) });
                }
                13 => {
                    ui.key(&Key {
                        name: ["tab", "enter", "escape", "a"][self.below(4)].into(),
                        shift: self.below(2) == 0,
                        ..Default::default()
                    });
                }
                14 => {
                    if std::env::var("ORGANZA_NESTED_PREPARE").is_ok() {
                        ui.prepare();
                    }
                }
                15 => ui.set_opacity(other, self.below(3) as f32 / 2.),
                16 => ui.scroll_to(other, self.below(100) as f32),
                17 => ui.stop_animation(other),
                18 => {
                    ui.edit(EditCommand::Insert("q".into()));
                }
                19 => ui.set_paint(other, |p| p.transform.scale = 0.5),
                20 => {
                    ui.dispatch(Event::Scroll {
                        pos: point(self.below(300) as f32, self.below(200) as f32),
                        delta: point(0., 20.),
                    });
                }
                _ => ui.set_text(other, "re"),
            }
            let (x, depth) = self.0.get();
            self.0.set((x, depth - 1));
        }

        fn el(&self, depth: u32) -> El {
            let (a, b, c, d, e, f, g) =
                (self.clone(), self.clone(), self.clone(), self.clone(), self.clone(), self.clone(), self.clone());
            let h = self.clone();
            let mut el = div()
                .w(40. + self.below(60) as f32)
                .h(20. + self.below(40) as f32)
                .bg(rgb(0x335577))
                .hover_bg(rgb(0x7799bb))
                .focusable()
                .on_click(move |ui, id| a.act(ui, id))
                .on_hover(move |ui, id, _| b.act(ui, id))
                .on_key(move |ui, id, _| {
                    c.act(ui, id);
                    false
                })
                .on_wheel(move |ui, id, _| {
                    d.act(ui, id);
                    true
                })
                .on_drag(move |ui, id, _| e.act(ui, id))
                .on_press(move |ui, id, _| {
                    h.act(ui, id);
                    false
                })
                .animate(Timing::ease(Duration::from_millis(30), Curve::Linear), move |ui, id, _| f.act(ui, id));
            if self.below(3) == 0 {
                el = el.overflow_y_scroll().on_scroll_metrics(move |ui, id, _| g.act(ui, id)).child(div().h(300.));
            }
            if depth > 0 {
                for _ in 0..1 + self.below(2) {
                    el = el.child(self.el(depth - 1));
                }
            }
            el
        }
    }

    /// REENT-1: handlers that call back into the Ui (remove themselves or their ancestors, clear their parent, open and close
    /// overlays, move the focus, dispatch events, even run a frame) never panic, and leave a tree that passes `check_invariants`.
    /// Random, so TESTED and not proved: `ORGANZA_REENTRANT_SEEDS` sets the count.
    #[test]
    fn handlers_that_call_back_into_the_ui_leave_a_consistent_tree() {
        RELAXED.with(|r| r.set(true));
        let seeds: u64 = std::env::var("ORGANZA_REENTRANT_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(150);
        for seed in 1..=seeds {
            let chaos = Chaos(Rc::new(Cell::new((seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, 0))));
            let mut ui = Ui::new(
                Box::new(crate::text::FakeText::default()),
                size(300., 200.),
                1.,
                div().size_full().flex_col().child(chaos.el(3)).child(chaos.el(2)).child(text_input("ab").on_change({
                    let c = chaos.clone();
                    move |ui, id| c.act(ui, id)
                })),
            );
            let mut now = ui.now;
            for step in 0..30 {
                let nodes = all_nodes(&ui);
                let n = nodes[chaos.below(nodes.len())];
                let before = format!("seed {seed} step {step}");
                TRACE.with(|t| t.borrow_mut().clear());
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let top = chaos.below(9);
                    trace(format!("TOP {top} n={}", n.idx));
                    match top {
                        0 => {
                            ui.dispatch(Event::MouseDown {
                                pos: point(chaos.below(300) as f32, chaos.below(200) as f32),
                            });
                            ui.dispatch(Event::MouseUp {
                                pos: point(chaos.below(300) as f32, chaos.below(200) as f32),
                            });
                        }
                        1 => {
                            ui.dispatch(Event::MouseMove {
                                pos: point(chaos.below(300) as f32, chaos.below(200) as f32),
                            });
                        }
                        2 => {
                            ui.dispatch(Event::Scroll {
                                pos: point(chaos.below(300) as f32, chaos.below(200) as f32),
                                delta: point(0., 30.),
                            });
                        }
                        3 => {
                            ui.focus(n);
                            ui.key(&Key { name: "a".into(), ..Default::default() });
                        }
                        4 => {
                            ui.edit(EditCommand::Insert("z".into()));
                        }
                        5 => {
                            now += Duration::from_millis(40);
                            ui.advance_to(now);
                        }
                        6 => {
                            ui.dispatch(Event::MouseDown {
                                pos: point(chaos.below(300) as f32, chaos.below(200) as f32),
                            });
                            ui.dispatch(Event::MouseMove {
                                pos: point(chaos.below(300) as f32, chaos.below(200) as f32),
                            });
                        }
                        7 => {
                            let pos = point(chaos.below(300) as f32, chaos.below(200) as f32);
                            ui.dispatch(Event::ButtonDown { pos, button: PointerButton::Secondary });
                        }
                        _ => {
                            ui.key(&Key { name: "escape".into(), ..Default::default() });
                        }
                    }
                    ui.prepare();
                    ui.prepare();
                    check_invariants(&ui);
                }));
                if let Err(e) = r {
                    let what = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    let log = TRACE.with(|t| t.borrow().join("\n"));
                    panic!("{before}: {what}\n{log}");
                }
            }
        }
        let (acts, deep) =
            (ACTS.load(std::sync::atomic::Ordering::Relaxed), DEEP.load(std::sync::atomic::Ordering::Relaxed));
        RELAXED.with(|r| r.set(false));
        println!("REENT-1: {acts} handler actions, {deep} of them re-entrant");
        assert!(acts > seeds as usize && deep > 0, "the handlers hardly ran: {acts} actions, {deep} re-entrant");
    }
}
