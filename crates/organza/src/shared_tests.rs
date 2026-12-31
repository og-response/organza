use crate::shared::{Look, Pool, Shared};
use crate::style::*;
use crate::text::FakeText;
use crate::tree::{Gradient, Node, Ring, Transform};
use crate::*;

fn page(el: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., el);
    ui.prepare();
    ui
}

fn node(ui: &Ui, id: NodeId) -> &Node {
    &ui.nodes[ui.resolve(id).unwrap() as usize]
}

fn cell() -> El {
    div().w(20.).h(10.).px(4.).bg(rgb(0x334455))
}

#[test]
fn nodes_that_look_alike_hold_one_style_and_one_paint() {
    let ids: [Slot; 3] = Default::default();
    let ui = page(div().children(ids.iter().map(|slot| cell().slot(slot))));
    let [a, b, c] = ids.map(|slot| slot.get().unwrap());
    for other in [b, c] {
        assert!(node(&ui, a).style.is(&node(&ui, other).style));
        assert!(node(&ui, a).paint.is(&node(&ui, other).paint));
    }
}

#[test]
fn a_node_that_changes_leaves_the_others_as_they_are() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = page(div().child(cell().slot(&a)).child(cell().slot(&b)));
    let (a, b) = (a.get().unwrap(), b.get().unwrap());
    ui.set_paint(a, |p| p.opacity = 0.5);
    ui.set_style(a, |s| s.size.width = Dimension::Length(70.));
    ui.prepare();
    assert_eq!((ui.paint(a).unwrap().opacity, ui.paint(b).unwrap().opacity), (0.5, 1.));
    assert_eq!((ui.layout_size(a).unwrap().w, ui.layout_size(b).unwrap().w), (70., 20.));
    // From then on the values are its own, and a change of one makes no other.
    let at = |ui: &Ui| (&raw const *node(ui, a).paint, &raw const *node(ui, a).style);
    let before = at(&ui);
    ui.set_paint(a, |p| p.opacity = 0.6);
    ui.set_style(a, |s| s.size.width = Dimension::Length(80.));
    assert_eq!(at(&ui), before);
    assert_eq!(ui.paint(a).unwrap().opacity, 0.6);
    // The next one like the first two takes no part of it.
    let c = ui.append(ui.root(), cell()).unwrap();
    assert!(node(&ui, c).paint.is(&node(&ui, b).paint) && node(&ui, c).style.is(&node(&ui, b).style));
}

#[test]
fn a_node_that_says_nothing_holds_nothing() {
    let slot = Slot::default();
    let ui = page(div().child(div().slot(&slot)));
    let n = node(&ui, slot.get().unwrap());
    assert!(n.style.is(&Shared::default()) && n.paint.is(&Shared::default()));
    assert_eq!((&*n.style, &*n.paint), (Style::base(), &Paint::default()));
    assert_eq!(*Style::base(), Style { display: Display::Block, position: Position::Relative, ..Style::DEFAULT });
}

#[test]
fn a_removed_node_and_a_trimmed_page_keep_no_values() {
    let mut ui = page(div());
    let before = (ui.styles.len(), ui.paints.len());
    let id = ui.append(ui.root(), cell()).unwrap();
    let n = ui.resolve(id).unwrap() as usize;
    assert_eq!((ui.styles.len(), ui.paints.len()), (before.0 + 1, before.1 + 1));
    ui.remove(id);
    assert!(ui.nodes[n].style.is(&Shared::default()) && ui.nodes[n].paint.is(&Shared::default()));
    ui.trim_memory(Trim::Idle);
    assert_eq!((ui.styles.len(), ui.paints.len()), (0, 0));
}

#[test]
fn a_pool_stays_small_and_keeps_zero_and_minus_zero_apart() {
    let mut pool = Pool::<Paint>::default();
    let with = |opacity: f32| {
        let mut paint = Shared::<Paint>::default();
        paint.opacity = opacity;
        paint
    };
    for i in 0..1000 {
        let shared = pool.share(with(i as f32 / 1000.));
        assert_eq!(shared.opacity, i as f32 / 1000.);
    }
    assert!((32..=64).contains(&pool.len()), "{} of 1000", pool.len());
    let (zero, minus) = (pool.share(with(0.)), pool.share(with(-0.)));
    assert!(minus.opacity.is_sign_negative() && zero.opacity.is_sign_positive());
}

/// Two values that differ in one field only have two prints, whatever the field is.
fn prints_differ<T: Look>(changes: &[fn(&mut T)]) {
    let mut prints = vec![T::base().print()];
    for change in changes {
        let mut value = T::base().clone();
        change(&mut value);
        prints.push(value.print());
    }
    for (i, print) in prints.iter().enumerate() {
        assert!(!prints[..i].contains(print), "change {i} has the print of another");
    }
}

#[test]
fn every_field_of_a_style_is_in_its_print() {
    const LEN: LengthPercentage = LengthPercentage::Length(3.);
    const AUTO: LengthPercentageAuto = LengthPercentageAuto::Length(3.);
    prints_differ::<Style>(&[
        |s| s.display = Display::Flex,
        |s| s.item_is_table = true,
        |s| s.item_is_replaced = true,
        |s| s.item_is_compressible_replaced = true,
        |s| s.box_sizing = BoxSizing::ContentBox,
        |s| s.direction = Direction::Rtl,
        |s| s.overflow.x = Overflow::Hidden,
        |s| s.overflow.y = Overflow::Hidden,
        |s| s.scrollbar_width = 3.,
        |s| s.contain = Contain::PAINT,
        |s| s.position = Position::Absolute,
        |s| s.inset.left = AUTO,
        |s| s.inset.right = AUTO,
        |s| s.inset.top = AUTO,
        |s| s.inset.bottom = AUTO,
        |s| s.size.width = Dimension::Length(3.),
        |s| s.size.width = Dimension::Percent(3.),
        |s| s.size.width = Dimension::FitContentPx(3.),
        |s| s.size.width = Dimension::FitContentPercent(3.),
        |s| s.size.width = Dimension::MinContent,
        |s| s.size.width = Dimension::MaxContent,
        |s| s.size.width = Dimension::FitContent,
        |s| s.size.width = Dimension::Stretch,
        |s| s.size.height = Dimension::Length(3.),
        |s| s.min_size.width = AUTO,
        |s| s.min_size.height = AUTO,
        |s| s.max_size.width = AUTO,
        |s| s.max_size.height = AUTO,
        |s| s.aspect_ratio = Some(3.),
        |s| s.margin.left = AUTO,
        |s| s.margin.right = AUTO,
        |s| s.margin.top = AUTO,
        |s| s.margin.bottom = AUTO,
        |s| s.padding.left = LEN,
        |s| s.padding.right = LEN,
        |s| s.padding.top = LEN,
        |s| s.padding.bottom = LEN,
        |s| s.border.left = LEN,
        |s| s.border.right = LEN,
        |s| s.border.top = LEN,
        |s| s.border.bottom = LEN,
        |s| s.align_items = AlignItems::CENTER,
        |s| s.align_self = Some(AlignItems::CENTER),
        |s| s.justify_items = AlignItems::CENTER,
        |s| s.justify_self = Some(AlignItems::CENTER),
        |s| s.align_content = AlignContent::CENTER,
        |s| s.justify_content = AlignContent::CENTER,
        |s| s.gap.width = LEN,
        |s| s.gap.height = LEN,
        |s| s.gap.height = LengthPercentage::Percent(3.),
        |s| s.text_align = TextAlign::LegacyCenter,
        |s| s.flex_direction = FlexDirection::Column,
        |s| s.flex_wrap = FlexWrap::Wrap,
        |s| s.flex_basis = Dimension::Length(3.),
        |s| s.flex_grow = 3.,
        |s| s.flex_shrink = 3.,
    ]);
}

#[test]
fn every_field_of_a_paint_is_in_its_print() {
    const RED: Color = Color { r: 1., g: 0., b: 0., a: 1. };
    let mut ui = page(div());
    let id = ui.add_image(Image::new(1, 1, vec![255; 4]).unwrap());
    prints_differ::<Paint>(&[
        |p| p.bg = RED,
        |p| p.border_color = RED,
        |p| p.radius.tl = 3.,
        |p| p.radius.tr = 3.,
        |p| p.radius.br = 3.,
        |p| p.radius.bl = 3.,
        |p| p.shadows = Shadow { color: RED, ..Default::default() }.into(),
        |p| p.shadows = Shadow { color: RED, inset: true, ..Default::default() }.into(),
        |p| p.ring = Some(Ring { color: RED, width: 3., gap: 0. }),
        |p| p.ring = Some(Ring { color: RED, width: 0., gap: 3. }),
        |p| p.gradient = Some(Gradient { angle: 3., from: RED, to: RED }),
        |p| p.gradient = Some(Gradient { angle: 0., from: RED, to: RED }),
        |p| p.text_gradient = Some(Gradient { angle: 3., from: RED, to: RED }),
        |p| p.text_gradient = Some(Gradient { angle: 0., from: RED, to: RED }),
        |p| p.backdrop_blur = 3.,
        |p| p.text_color = Some(RED),
        |p| p.text_color = Some(Color::TRANSPARENT),
        |p| p.opacity = 0.5,
        |p| p.transform = Transform { scale: 3., ..Transform::IDENTITY },
        |p| p.transform.translate.x = 3.,
        |p| p.transform.translate.y = 3.,
        |p| p.transform.rotate = 3.,
    ]);
    let holed = |fit, hole| Paint { image: Some(ImageFill { id, fit, hole }), ..Paint::default() }.print();
    let with = |fit| holed(fit, None);
    assert_ne!(with(Fit::Fill), with(Fit::Cover));
    assert_ne!(with(Fit::Fill), Paint::default().print());
    let hole = |x, radius| holed(Fit::Fill, Some(crate::Hole { centre: point(x, 2.), radius }));
    assert_ne!(hole(1., 5.), with(Fit::Fill));
    assert_ne!(hole(1., 5.), hole(1., 6.));
    assert_ne!(hole(1., 5.), hole(3., 5.));
}
