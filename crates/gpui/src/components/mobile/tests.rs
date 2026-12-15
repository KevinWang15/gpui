//! Run through the window's recognizer and scroll routing, including cancellation.
use super::*;
use crate::{
    AnyElement, Context, IntoElement, Render, ScrollHandle, TestAppContext, TouchEvent, TouchId,
    TouchPhase::{self, *},
    VisualTestContext, Window, div,
    icons::LucideIcon,
    point,
    prelude::*,
    px,
};
use std::{cell::Cell, rc::Rc, time::Duration};

struct Surface(Box<dyn Fn() -> AnyElement>);
impl Render for Surface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().relative().size(px(240.)).child((self.0)())
    }
}

fn show(
    cx: &mut TestAppContext,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        crate::components::init_components(cx);
        cx.set_reduce_motion(true);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Surface(Box::new(build)));
    cx.run_until_parked();
    redraw(cx);
    cx
}
fn redraw(cx: &mut VisualTestContext) {
    cx.update(|w, _| w.refresh());
    cx.run_until_parked();
}
fn touch(cx: &mut VisualTestContext, phase: TouchPhase, x: f32, y: f32) {
    cx.simulate_event(TouchEvent {
        id: TouchId(1),
        phase,
        position: point(px(x), px(y)),
        ..Default::default()
    });
    cx.run_until_parked();
}

#[crate::test]
fn horizontal_swipe_and_vertical_list_share_a_row(cx: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let handle = scroll.clone();
    let seen = Rc::new(Cell::new(0));
    let count = seen.clone();
    let cx = show(cx, move || {
        let count = count.clone();
        div()
            .id("list")
            .size_full()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&handle)
            .child(
                swipe_actions("message")
                    .trailing(MobileAction::new(
                        "Save",
                        LucideIcon::Check,
                        move |_, _, _| count.set(count.get() + 1),
                    ))
                    .child(div().h(px(80.))),
            )
            .child(div().h(px(540.)))
            .into_any_element()
    });
    touch(cx, Started, 220., 30.);
    touch(cx, Moved, 10., 30.);
    touch(cx, Ended, 10., 30.);
    assert_eq!(seen.get(), 0, "full swipe must be opt-in");
    assert_eq!(scroll.offset().y, px(0.));
    touch(cx, Started, 206., 30.);
    touch(cx, Ended, 206., 30.);
    assert_eq!(seen.get(), 1);
    touch(cx, Started, 100., 70.);
    touch(cx, Moved, 98., 10.);
    touch(cx, Ended, 98., 10.);
    assert!(scroll.offset().y < px(0.));
}

#[crate::test]
fn cancelled_or_short_swipes_never_execute(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    let cx = show(cx, move || {
        let seen = seen.clone();
        swipe_actions("file")
            .leading(MobileAction::new("Pin", LucideIcon::Pin, move |_, _, _| {
                seen.set(seen.get() + 1)
            }))
            .full_swipe(true)
            .child(div().h(px(60.)))
            .into_any_element()
    });
    for (phase, x, expected) in [(Cancelled, 229., 0), (Ended, 35., 0), (Ended, 229., 1)] {
        touch(cx, Started, 12., 24.);
        touch(cx, Moved, x, 24.);
        touch(cx, phase, x, 24.);
        assert_eq!(count.get(), expected);
    }
}

#[crate::test]
fn stack_only_pops_after_a_committed_edge_pan(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(None));
    let change = seen.clone();
    let cx = show(cx, move || {
        let change = change.clone();
        navigation_stack("nav", 1, move |i, _, _| change.set(Some(*i)))
            .child("Root")
            .child("Child")
            .into_any_element()
    });
    for (x, end, phase) in [
        (70., 230., Ended),
        (10., 205., Cancelled),
        (10., 51., Ended),
    ] {
        touch(cx, Started, x, 100.);
        touch(cx, Moved, end, 100.);
        touch(cx, phase, end, 100.);
        assert_eq!(seen.get(), None);
    }
    touch(cx, Started, 10., 100.);
    touch(cx, Moved, 210., 100.);
    touch(cx, Ended, 210., 100.);
    assert_eq!(seen.get(), Some(0));
}

#[crate::test]
fn sheet_drag_cancels_or_dismisses_without_firing_backdrop(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    let cx = show(cx, move || {
        let seen = seen.clone();
        bottom_sheet("details", true, move |_, _, _| seen.set(seen.get() + 1))
            .snap_points([0.5, 1.])
            .child(div().h(px(400.)))
            .into_any_element()
    });
    for (phase, expected) in [(Cancelled, 0), (Ended, 1)] {
        touch(cx, Started, 120., 132.);
        touch(cx, Moved, 120., 223.);
        touch(cx, phase, 120., 223.);
        assert_eq!(count.get(), expected);
    }
}

#[crate::test]
fn reorder_requires_hold_and_only_commits_on_release(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(None));
    let result = seen.clone();
    let cx = show(cx, move || {
        let result = result.clone();
        reorderable_list("rows", px(48.), move |indices, _, _| {
            result.set(Some(*indices))
        })
        .children(["A", "B", "C"])
        .into_any_element()
    });
    for (delay, phase) in [(0, Ended), (700, Cancelled), (700, Ended)] {
        touch(cx, Started, 45., 24.);
        cx.executor().advance_clock(Duration::from_millis(delay));
        touch(cx, Moved, 45., 118.);
        assert_eq!(seen.get(), None);
        touch(cx, phase, 45., 118.);
    }
    assert_eq!(seen.get(), Some((0, 2)));
}

#[crate::test]
fn replacing_a_snackbar_cancels_the_previous_timer(cx: &mut TestAppContext) {
    let id = Rc::new(Cell::new(1));
    let current = id.clone();
    let seen = Rc::new(Cell::new(None));
    let dismiss = seen.clone();
    let cx = show(cx, move || {
        let dismiss = dismiss.clone();
        snackbar(
            "notice",
            crate::components::ToastItem::new(current.get(), "Saved"),
            move |i, _, _| dismiss.set(Some(*i)),
        )
        .duration(Duration::from_secs(2))
        .into_any_element()
    });
    cx.executor().advance_clock(Duration::from_millis(1500));
    id.set(2);
    redraw(cx);
    cx.executor().advance_clock(Duration::from_millis(800));
    assert_eq!(seen.get(), None);
    cx.executor().advance_clock(Duration::from_millis(1500));
    assert_eq!(seen.get(), Some(2));
}

#[crate::test]
fn raw_pinch_scales_the_canvas_without_clicking_and_accepts_the_next_pan(cx: &mut TestAppContext) {
    let taps = Rc::new(Cell::new(0));
    let clicks = taps.clone();
    let cx = show(cx, move || {
        let clicks = clicks.clone();
        zoomable_view("photo")
            .child(
                div()
                    .id("image")
                    .debug_selector(|| "photo".into())
                    .size_full()
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .into_any_element()
    });
    let finger = |id, phase, x| TouchEvent {
        id: TouchId(id),
        phase,
        position: point(px(x), px(120.)),
        ..Default::default()
    };
    cx.simulate_event(finger(1, Started, 80.));
    cx.simulate_event(finger(2, Started, 160.));
    cx.simulate_event(finger(2, Moved, 240.));
    cx.simulate_event(finger(2, Ended, 240.));
    cx.simulate_event(finger(1, Ended, 80.));
    assert_eq!(taps.get(), 0);
    redraw(cx);
    let zoomed = cx.debug_bounds("photo").unwrap();
    assert_eq!(zoomed.size.width, px(480.));
    touch(cx, Started, 80., 120.);
    touch(cx, Moved, 135., 120.);
    touch(cx, Ended, 135., 120.);
    redraw(cx);
    assert!(cx.debug_bounds("photo").unwrap().left() > zoomed.left());
}

#[crate::test]
fn unclaimed_second_touch_leaves_existing_scroll_alone(cx: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let handle = scroll.clone();
    let cx = show(cx, move || {
        div()
            .id("scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&handle)
            .child(div().h(px(600.)))
            .into_any_element()
    });
    touch(cx, Started, 55., 190.);
    touch(cx, Moved, 55., 160.);
    let before = scroll.offset().y;
    for phase in [Started, Moved, Ended] {
        cx.simulate_event(TouchEvent {
            id: TouchId(2),
            phase,
            position: point(px(162.), px(115.)),
            ..Default::default()
        });
    }
    touch(cx, Moved, 55., 60.);
    touch(cx, Ended, 55., 60.);
    assert!(scroll.offset().y < before);
}

#[crate::test]
fn filtered_picker_reports_original_indices_and_uses_the_whole_row(cx: &mut TestAppContext) {
    let picked = Rc::new(Cell::new(None));
    let output = picked.clone();
    let cx = show(cx, move || {
        let output = output.clone();
        searchable_picker(
            "stations",
            ["Central", "Park", "South", "Park"],
            None,
            move |i, _, _| output.set(Some(*i)),
        )
        .into_any_element()
    });
    touch(cx, Started, 60., 23.);
    touch(cx, Ended, 60., 23.);
    cx.simulate_input("pArK");
    redraw(cx);
    touch(cx, Started, 212., 125.);
    touch(cx, Ended, 212., 125.);
    assert_eq!(picked.get(), Some(3));
}

#[crate::test]
fn keyboard_inset_reveals_a_focused_field(cx: &mut TestAppContext) {
    let focus = cx.update(|cx| cx.focus_handle());
    let field = focus.clone();
    let keyboard = Rc::new(Cell::new(px(0.)));
    let inset = keyboard.clone();
    let cx = show(cx, move || {
        keyboard_avoiding_view("form")
            .bottom_inset(inset.get())
            .child(div().h(px(170.)))
            .field(
                &field,
                div()
                    .id("edit")
                    .debug_selector(|| "edit".into())
                    .track_focus(&field)
                    .h(px(44.)),
            )
            .into_any_element()
    });
    cx.update(|w, cx| focus.focus(w, cx));
    redraw(cx);
    assert_eq!(cx.debug_bounds("edit").unwrap().top(), px(170.));
    keyboard.set(px(100.));
    redraw(cx);
    let bounds = cx.debug_bounds("edit").unwrap();
    assert!(
        bounds.top() >= px(0.) && bounds.bottom() <= px(140.),
        "{bounds:?}"
    );
}

#[crate::test]
fn a_second_finger_cancels_the_swipe_beneath_a_zoomable_view(cx: &mut TestAppContext) {
    let executed = Rc::new(Cell::new(false));
    let result = executed.clone();
    let cx = show(cx, move || {
        let result = result.clone();
        swipe_actions("row")
            .full_swipe(true)
            .leading(MobileAction::new(
                "Save",
                LucideIcon::Check,
                move |_, _, _| result.set(true),
            ))
            .child(
                div()
                    .h(px(120.))
                    .child(zoomable_view("preview").child("Photo")),
            )
            .into_any_element()
    });
    touch(cx, Started, 10., 50.);
    touch(cx, Moved, 182., 50.);
    // Both fingers are on the revealed part of the image.
    for phase in [Started, Moved, Ended] {
        cx.simulate_event(TouchEvent {
            id: TouchId(2),
            phase,
            position: point(px(226.), px(70.)),
            ..Default::default()
        });
    }
    touch(cx, Ended, 182., 50.);
    assert!(!executed.get());
}
