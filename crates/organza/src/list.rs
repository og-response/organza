//! A virtual list: of `count` items, only those that meet the scrolled
//! viewport exist as nodes. The items above them are replaced by a spacer as
//! tall as they measured, so the content under the pointer does not move when
//! they go; the items below them by a spacer of their measured or estimated
//! height.

use std::collections::VecDeque;

use crate::style;
use crate::{El, NodeId, Ui, div};

/// A list of `count` items of which only those near the viewport exist as nodes.
/// Build it with [`VirtualList::new`] and call [`VirtualList::update`] after each scroll.
/// Without it, every item is a node: a huge list costs memory and layout on each change.
pub struct VirtualList {
    container: NodeId,
    /// The spacers; None when the container is gone.
    top: Option<NodeId>,
    bottom: Option<NodeId>,
    count: usize,
    first: usize,
    items: VecDeque<NodeId>,
    /// Each item's height when it was last laid out; NaN when it never was.
    heights: Vec<f32>,
    estimate: f32,
    overscan: f32,
    /// The height of the items before `first`. A sum of so many heights goes thousands of pixels off in an `f32`.
    top_h: f64,
    /// How many items at the front were built above the ones in view and are not laid out yet.
    above: usize,
}

impl VirtualList {
    /// Takes over the children of `container`, which scrolls in y.
    /// `estimate` stands in for the height of an item never laid out.
    pub fn new(ui: &mut Ui, container: NodeId, count: usize, estimate: f32) -> Self {
        ui.clear_children(container);
        let top = ui.append(container, div().h(0.));
        let bottom = ui.append(container, div().h((count as f64 * f64::from(estimate)) as f32));
        VirtualList {
            container,
            top,
            bottom,
            count,
            first: 0,
            items: VecDeque::new(),
            heights: vec![f32::NAN; count],
            estimate,
            overscan: 0.,
            top_h: 0.,
            above: 0,
        }
    }

    /// Builds this many pixels of items past each edge of the viewport.
    pub fn with_overscan(mut self, px: f32) -> Self {
        self.overscan = px;
        self
    }

    /// The node that holds the items. It scrolls in y.
    pub fn container(&self) -> NodeId {
        self.container
    }

    /// The items that exist, with their indices.
    pub fn items(&self) -> impl Iterator<Item = (usize, NodeId)> + '_ {
        self.items.iter().enumerate().map(|(i, &n)| (self.first + i, n))
    }

    /// The node of the item at `index`, or None when that item is not built.
    pub fn item(&self, index: usize) -> Option<NodeId> {
        index.checked_sub(self.first).and_then(|i| self.items.get(i)).copied()
    }

    fn height(&self, index: usize) -> f32 {
        let h = self.heights[index];
        if h.is_nan() { self.estimate } else { h }
    }

    /// The same, for a sum of heights.
    fn space(&self, index: usize) -> f64 {
        f64::from(self.height(index))
    }

    /// Builds the items that came into view and removes those that left it.
    /// Call after scrolling and before [`Ui::prepare`]. Returns whether any
    /// item was built or removed.
    pub fn update(&mut self, ui: &mut Ui, build: &mut dyn FnMut(&mut Ui, usize) -> El) -> bool {
        let mut changed = false;
        let mut at_end = false;
        for round in 0..32 {
            // The layout clamps the scroll to the content, so it is read before.
            let before = ui.scroll_y(self.container).unwrap_or(0.);
            ui.layout();
            self.measure(ui, before);
            if round == 0 {
                at_end = self.is_at_end(ui);
            } else if at_end {
                // The rows built for the end are not as high as estimated: the end is elsewhere now.
                ui.scroll_to(self.container, f32::MAX);
            }
            let Some(view) = ui.layout_size(self.container) else { return changed };
            let scroll = ui.scroll_y(self.container).unwrap_or(0.);
            let lo = f64::from((scroll - self.overscan).max(0.));
            let hi = f64::from(scroll + view.h + self.overscan);
            if !self.step(ui, build, lo, hi) {
                break;
            }
            changed = true;
            self.sync_spacers(ui);
        }
        changed
    }

    /// Takes the heights of the built items from the layout. Where an item above
    /// the view is not as high as it was taken to be, the scroll moves by the
    /// difference, so what is in view stays where it is. `scroll` is the
    /// offset from before the layout.
    fn measure(&mut self, ui: &mut Ui, scroll: f32) {
        let above = std::mem::take(&mut self.above);
        let mut bottom = self.top_h;
        let mut moved = 0f32;
        for (i, &n) in self.items.iter().enumerate() {
            let index = self.first + i;
            let taken = self.height(index);
            bottom += f64::from(taken);
            let Some(size) = ui.layout_size(n) else { continue };
            self.heights[index] = size.h;
            if i < above || bottom <= f64::from(scroll) {
                moved += size.h - taken;
            }
        }
        if moved != 0. && scroll > 0. {
            ui.scroll_to(self.container, scroll + moved);
        }
    }

    /// Whether the list has more than fits in the view, and shows its end.
    fn is_at_end(&self, ui: &Ui) -> bool {
        ui.scroll_metrics(self.container).is_some_and(|m| {
            let max = m.content.h - m.view.h;
            max > 0.5 && m.offset.y >= max - 0.5
        })
    }

    fn step(&mut self, ui: &mut Ui, build: &mut dyn FnMut(&mut Ui, usize) -> El, lo: f64, hi: f64) -> bool {
        let mut stepped = false;
        while let Some(&front) = self.items.front() {
            let h = f64::from(self.heights[self.first]);
            if h.is_nan() || self.top_h + h > lo {
                break;
            }
            ui.remove(front);
            self.items.pop_front();
            self.top_h += h;
            self.first += 1;
            stepped = true;
        }
        // After a jump nothing that is built is in view: the items between are passed over, not built.
        if self.first > 0 && self.top_h >= hi {
            for item in self.items.drain(..) {
                ui.remove(item);
            }
            self.above = 0;
            while self.first > 0 && self.top_h > lo {
                self.first -= 1;
                self.top_h = (self.top_h - self.space(self.first)).max(0.);
            }
            stepped = true;
        }
        if self.items.is_empty() {
            while self.first < self.count && self.top_h + self.space(self.first) <= lo {
                self.top_h += self.space(self.first);
                self.first += 1;
            }
        }
        let mut y = self.top_h;
        let mut keep = 0;
        for i in 0..self.items.len() {
            if i > 0 && y >= hi {
                break;
            }
            y += self.space(self.first + i);
            keep = i + 1;
        }
        while self.items.len() > keep {
            let back = self.items.pop_back().unwrap();
            ui.remove(back);
            stepped = true;
        }
        let mut next = self.first + self.items.len();
        while y < hi && next < self.count {
            let el = build(ui, next);
            let Some(n) = ui.insert(self.container, 1 + self.items.len(), el) else { break };
            self.items.push_back(n);
            y += self.space(next);
            next += 1;
            stepped = true;
        }
        while self.top_h > lo && self.first > 0 {
            self.first -= 1;
            self.top_h = (self.top_h - self.space(self.first)).max(0.);
            let el = build(ui, self.first);
            let Some(n) = ui.insert(self.container, 1, el) else { break };
            self.items.push_front(n);
            self.above += 1;
            stepped = true;
        }
        stepped
    }

    /// Changes the number of items. The built items and measured heights
    /// below the new count stay, so the rows that stay do not move. The next
    /// [`VirtualList::update`] builds what is in view.
    pub fn set_count(&mut self, ui: &mut Ui, count: usize) {
        self.count = count;
        self.heights.resize(count, f32::NAN);
        let keep = count.saturating_sub(self.first);
        while self.items.len() > keep {
            let back = self.items.pop_back().unwrap();
            ui.remove(back);
        }
        if self.first > count {
            self.first = count;
            self.top_h = (0..count).map(|i| self.space(i)).sum();
        }
        self.sync_spacers(ui);
    }

    fn sync_spacers(&mut self, ui: &mut Ui) {
        let after = self.first + self.items.len();
        let rest = (after..self.count).map(|i| self.space(i)).sum::<f64>() as f32;
        let top_h = self.top_h as f32;
        let (Some(top), Some(bottom)) = (self.top, self.bottom) else { return };
        ui.set_style(top, |s| s.size.height = style::Dimension::Length(top_h));
        ui.set_style(bottom, |s| s.size.height = style::Dimension::Length(rest));
    }
}
