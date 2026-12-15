use super::motion::Handler;
use crate::components::{ActiveTheme, MenuEntry, popup_menu};
use crate::{
    AnyElement, App, Bounds, DispatchPhase, ElementId, Entity, HitboxBehavior, IntoElement,
    LongPressEvent, MouseButton, ParentElement, Pixels, RenderOnce, TouchPhase, Window, canvas,
    div, prelude::*, px,
};
use std::rc::Rc;

// A hold belongs to the innermost hit target. Once captured, finish even if
// the finger leaves the element. Short taps and ordinary scrolls pass through.
fn hold<T: 'static>(
    owner: Entity<T>,
    listener: impl Fn(&LongPressEvent, Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |b, w, _| w.insert_hitbox(b, HitboxBehavior::Normal),
        move |bounds, hit, w, _| {
            w.on_mouse_event(move |e: &LongPressEvent, phase, w, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                if e.phase == TouchPhase::Started {
                    if w.default_prevented() || !hit.is_hovered_at(e.start_position, w) {
                        return;
                    }
                    w.capture_long_press(&owner);
                } else if !w.has_long_press_capture(&owner) {
                    return;
                }
                w.prevent_default();
                cx.stop_propagation();
                listener(e, bounds, w, cx);
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// A context menu opened by holding its child or pressing the secondary button.
#[derive(IntoElement)]
pub struct LongPressMenu {
    id: ElementId,
    child: AnyElement,
    entries: Vec<MenuEntry>,
}
/// Use the same entries and focus handling as the desktop popup menu.
pub fn long_press_menu(id: impl Into<ElementId>, child: impl IntoElement) -> LongPressMenu {
    LongPressMenu {
        id: id.into(),
        child: child.into_any_element(),
        entries: Vec::new(),
    }
}
impl LongPressMenu {
    /// Add a command, separator or other menu entry.
    pub fn entry(mut self, entry: MenuEntry) -> Self {
        self.entries.push(entry);
        self
    }
    /// Append a group of menu entries.
    pub fn entries(mut self, entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        self.entries.extend(entries);
        self
    }
}
impl RenderOnce for LongPressMenu {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let el = div().id(self.id.clone()).relative().child(self.child);
        if self.entries.is_empty() {
            return el;
        }
        let state = w.use_keyed_state((self.id, "hold"), cx, |_, _| None);
        let owner = state.clone();
        let position = *state.read(cx);
        let set = move |p, cx: &mut App| {
            state.update(cx, |pos, cx| {
                *pos = p;
                cx.notify();
            })
        };
        let right = set.clone();
        let touch = set.clone();
        el.on_mouse_down(MouseButton::Right, move |e, _, cx| {
            right(Some(e.position), cx);
            cx.stop_propagation();
        })
        .child(hold(owner, move |e, _, _, cx| {
            if e.phase == TouchPhase::Started {
                touch(Some(e.position), cx)
            }
        }))
        .child(
            popup_menu("menu", position)
                .entries(self.entries)
                .on_close(move |_, _, cx| set(None, cx)),
        )
    }
}

#[derive(Clone, Copy)]
struct Drag {
    from: usize,
    to: usize,
    delta: Pixels,
}

/// A list of fixed-height rows. Hold any row, then drag it to a new slot.
/// Put the list in a scroll container when there are more rows than fit.
#[derive(IntoElement)]
pub struct ReorderableList {
    id: ElementId,
    height: Pixels,
    children: Vec<AnyElement>,
    on_move: Handler<(usize, usize)>,
}
/// On release, the owner removes the item at the first index and inserts it at the second.
pub fn reorderable_list(
    id: impl Into<ElementId>,
    row_height: Pixels,
    on_move: impl Fn(&(usize, usize), &mut Window, &mut App) + 'static,
) -> ReorderableList {
    ReorderableList {
        id: id.into(),
        height: row_height.max(px(1.)),
        children: Vec::new(),
        on_move: Rc::new(on_move),
    }
}
impl ParentElement for ReorderableList {
    fn extend(&mut self, c: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(c)
    }
}
impl RenderOnce for ReorderableList {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let len = self.children.len();
        let h = self.height;
        let drag = w.use_keyed_state((self.id.clone(), "reordering"), cx, |_, _| None::<Drag>);
        let active = drag.read(cx).filter(|a| a.from < len && a.to < len);
        let mut el = div().id(self.id).relative().w_full().h(h * len as f32);
        if len == 0 {
            return el;
        }
        let mut raised = None;
        for (i, child) in self.children.into_iter().enumerate() {
            let mut y = h * i as f32;
            let mut row = div()
                .id(("row", i))
                .absolute()
                .left_0()
                .w_full()
                .h(h)
                .child(child);
            if let Some(d) = active {
                if d.from == i {
                    row = row
                        .top(y + d.delta)
                        .bg(cx.theme().surface)
                        .shadow_md()
                        .opacity(0.95);
                    raised = Some(row);
                    continue;
                } else if i > d.from && i <= d.to {
                    y -= h;
                } else if i < d.from && i >= d.to {
                    y += h;
                }
            }
            el = el.child(row.top(y));
        }
        el.children(raised)
            .child(hold(drag.clone(), move |e, b, w, cx| {
                let moved = drag.update(cx, |slot, cx| {
                    let from = (((e.start_position.y - b.top()) / h).floor() as usize).min(len - 1);
                    let from = slot.map_or(from, |d| d.from);
                    let delta = e.position.y - e.start_position.y;
                    let to =
                        (from as f32 + (delta / h).round()).clamp(0., (len - 1) as f32) as usize;
                    *slot = matches!(e.phase, TouchPhase::Started | TouchPhase::Moved)
                        .then_some(Drag { from, to, delta });
                    cx.notify();
                    (e.phase == TouchPhase::Ended && from < len && from != to).then_some((from, to))
                });
                if let Some(pair) = moved {
                    (self.on_move)(&pair, w, cx);
                }
            }))
    }
}
