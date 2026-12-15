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

#[crate::test]
fn edge_back_outranks_nested_pager_only_at_the_edge(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(""));
    let signal = seen.clone();
    let cx = show(cx, move || {
        let a = signal.clone();
        let b = signal.clone();
        navigation_stack("stack", 1, move |_, _, _| a.set("stack"))
            .child(div())
            .child(
                swipe_pager("pages", 1, move |_, _, _| b.set("pager"))
                    .child(div())
                    .child(div()),
            )
            .into_any_element()
    });
    for (start, end, name) in [(60., 222., "pager"), (10., 180., "stack")] {
        seen.set("");
        touch(cx, Started, start, 120.);
        touch(cx, Moved, end, 120.);
        touch(cx, Ended, end, 120.);
        assert_eq!(seen.get(), name);
    }
}

#[crate::test]
fn pull_feedback_only_at_threshold_and_no_horizontal_steal(cx: &mut TestAppContext) {
    let hits = Rc::new(Cell::new(0));
    let feedback = hits.clone();
    let cx = show(cx, || {
        pull_to_refresh("r", false, |_, _, _| {})
            .size_full()
            .child(div().size_full())
            .into_any_element()
    });
    cx.update(|w, _| {
        w.set_haptic_handler(move |kind| {
            assert_eq!(kind, crate::HapticFeedback::Impact);
            feedback.set(feedback.get() + 1);
        })
    });
    touch(cx, Started, 10., 12.);
    touch(cx, Moved, 224., 160.);
    touch(cx, Cancelled, 224., 160.);
    assert_eq!(hits.get(), 0);
    touch(cx, Started, 50., 12.);
    for y in [45., 156., 170., 201.] {
        touch(cx, Moved, 50., y);
    }
    touch(cx, Ended, 50., 201.);
    assert_eq!(hits.get(), 1);
}

#[crate::test]
fn holding_near_bottom_reorders_beyond_visible_rows(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(None));
    let signal = seen.clone();
    let scroll = ScrollHandle::new();
    let handle = scroll.clone();
    let cx = show(cx, move || {
        let s = signal.clone();
        div()
            .id("scroller")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&handle)
            .child(
                reorderable_list("steps", px(48.), move |pair, _, _| s.set(Some(*pair)))
                    .auto_scroll(&handle)
                    .children((0..14).map(|i| i.to_string())),
            )
            .into_any_element()
    });
    touch(cx, Started, 50., 22.);
    cx.executor().advance_clock(Duration::from_millis(700));
    touch(cx, Moved, 50., 235.);
    for _ in 0..16 {
        cx.executor().advance_clock(Duration::from_millis(20));
        redraw(cx);
    }
    assert!(scroll.offset().y < px(-60.), "{:?}", scroll.offset());
    touch(cx, Ended, 50., 235.);
    assert!(matches!(seen.get(), Some((0, 5..))));
    let after = scroll.offset();
    cx.executor().advance_clock(Duration::from_millis(100));
    redraw(cx);
    assert_eq!(scroll.offset(), after);
}

#[crate::test]
fn touch_edit_uses_current_word_and_keeps_undo(cx: &mut TestAppContext) {
    use crate::components::{
        InputState, input,
        touch_text::{Edit, TouchText},
    };
    let f = cx.update(|cx| cx.new(|cx| InputState::new(cx).default_value("alpha beta")));
    let field = f.clone();
    let cx = show(cx, move || input(&field).w_full().into_any_element());
    let hold_at = cx.update(|_, cx| f.read(cx).caret(2, false).unwrap().center());
    let (x, y) = (f32::from(hold_at.x), f32::from(hold_at.y));
    touch(cx, Started, x, y);
    cx.executor().advance_clock(Duration::from_millis(700));
    touch(cx, Ended, x, y);
    assert_eq!(cx.update(|_, cx| f.read(cx).selected_range()), 0..5);
    let end = cx.update(|_, cx| f.read(cx).caret(5, true).unwrap());
    let to = cx.update(|_, cx| f.read(cx).caret(8, true).unwrap());
    let y = f32::from(end.bottom()) + 6.;
    touch(cx, Started, end.left().into(), y);
    touch(cx, Moved, to.left().into(), y);
    touch(cx, Ended, to.left().into(), y);
    assert_eq!(cx.update(|_, cx| f.read(cx).selected_range()), 0..8);
    cx.update(|w, cx| f.update(cx, |s, cx| s.edit(Edit::Cut, w, cx)));
    assert_eq!(cx.update(|_, cx| f.read(cx).value().to_owned()), "ta");
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(
        cx.update(|_, cx| f.read(cx).value().to_owned()),
        "alpha beta"
    );
}

#[crate::test]
fn hold_selects_in_multiline_and_read_only_text(cx: &mut TestAppContext) {
    use crate::components::{
        SelectableTextState, TextBoxState, selectable_text, text_box, touch_text::TouchText,
    };
    let f = cx.update(|cx| cx.new(|cx| TextBoxState::new(cx).rows(2).default_value("alpha\nbeta")));
    let r = cx.update(|cx| {
        cx.new(|cx| {
            SelectableTextState::new(cx)
                .default_value("green apple")
                .scrollable(false)
        })
    });
    let a = f.clone();
    let b = r.clone();
    let cx = show(cx, move || {
        div()
            .size_full()
            .child(text_box(&a))
            .child(selectable_text(&b))
            .into_any_element()
    });
    for (start, range) in [(true, 6..10), (false, 0..5)] {
        // Dismiss the first selection's floating toolbar before touching the next field.
        cx.update(|w, cx| w.blur(cx));
        redraw(cx);
        let p = cx
            .update(|_, cx| {
                if start {
                    f.read(cx).caret(7, false)
                } else {
                    r.read(cx).caret(2, false)
                }
            })
            .unwrap()
            .center();
        touch(cx, Started, p.x.into(), p.y.into());
        cx.executor().advance_clock(Duration::from_millis(700));
        touch(cx, Ended, p.x.into(), p.y.into());
        assert_eq!(
            cx.update(|_, cx| if start {
                f.read(cx).selected_range()
            } else {
                r.read(cx).selected_range()
            }),
            range
        );
    }
}

#[crate::test]
fn vertical_drag_inside_horizontal_strip_scrolls_parent(cx: &mut TestAppContext) {
    let horizontal = ScrollHandle::new();
    let vertical = ScrollHandle::new();
    let h = horizontal.clone();
    let v = vertical.clone();
    let cx = show(cx, move || {
        div()
            .id("outer")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&v)
            .child(
                div()
                    .id("strip")
                    .w_full()
                    .h(px(180.))
                    .overflow_x_scroll()
                    .track_scroll(&h)
                    .child(div().w(px(900.)).h_full()),
            )
            .child(div().h(px(800.)))
            .into_any_element()
    });
    for phase in [Started, Moved, Ended] {
        touch(cx, phase, 90., if phase == Started { 150. } else { 70. });
    }
    assert!(vertical.offset().y < px(-30.));
    assert_eq!(horizontal.offset().x, px(0.));
}

#[crate::test]
fn gallery_pans_while_zoomed_and_dismisses_only_at_fit(cx: &mut TestAppContext) {
    let page = Rc::new(Cell::new(0));
    let closed = Rc::new(Cell::new(false));
    let selected = page.clone();
    let dismissed = closed.clone();
    let cx = show(cx, move || {
        let (to, close) = (selected.clone(), dismissed.clone());
        swipeable_gallery(
            "prints",
            selected.get(),
            move |i, _, _| to.set(*i),
            move |_, _, _| close.set(true),
        )
        .child(
            div()
                .id("print")
                .debug_selector(|| "gallery-image".into())
                .size_full(),
        )
        .child(div().size_full())
        .into_any_element()
    });
    for zoomed in [true, false] {
        for _ in 0..2 {
            touch(cx, Started, 110., 100.);
            touch(cx, Ended, 110., 100.);
        }
        redraw(cx);
        assert_eq!(
            cx.debug_bounds("gallery-image").unwrap().size.width,
            px(if zoomed { 480. } else { 240. })
        );
        touch(cx, Started, 200., 100.);
        touch(cx, Moved, 20., 100.);
        // Pause before lifting so the next tap is not used to stop a fling.
        cx.executor().advance_clock(Duration::from_millis(60));
        touch(cx, Ended, 20., 100.);
        assert_eq!(page.get(), usize::from(!zoomed));
        redraw(cx);
        touch(cx, Started, 120., 65.);
        touch(cx, Moved, 120., 210.);
        cx.executor().advance_clock(Duration::from_millis(60));
        touch(cx, Ended, 120., 210.);
        assert_eq!(closed.get(), !zoomed);
    }
}

#[crate::test]
fn touch_controls_leave_passwords_and_ime_preedit_to_the_editor(cx: &mut TestAppContext) {
    use crate::EntityInputHandler;
    use crate::components::{InputState, input, touch_text::TouchText};
    let secret =
        cx.update(|cx| cx.new(|cx| InputState::new(cx).default_value("private").masked(true)));
    let ime = cx.update(|cx| cx.new(InputState::new));
    let first = secret.clone();
    let second = ime.clone();
    let cx = show(cx, move || {
        div()
            .size_full()
            .child(input(&first).w_full())
            .child(input(&second).w_full())
            .into_any_element()
    });
    cx.update(|w, cx| {
        ime.update(cx, |s, cx| {
            w.focus(s.focus(), cx);
            s.replace_and_mark_text_in_range(None, "中文", Some(2..2), w, cx);
        })
    });
    redraw(cx);
    for field in [&secret, &ime] {
        let at = cx.update(|_, cx| field.read(cx).bounds().center());
        touch(cx, Started, at.x.into(), at.y.into());
        cx.executor().advance_clock(Duration::from_millis(700));
        touch(cx, Ended, at.x.into(), at.y.into());
    }
    cx.update(|_, cx| {
        assert!(secret.read(cx).selected_range().is_empty());
        assert!(ime.read(cx).has_marked_text());
        assert_eq!(ime.read(cx).value(), "中文");
    });
}
