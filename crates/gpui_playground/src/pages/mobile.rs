//! A mouse on the desktop stage drives the same touch recognizer as a phone.
use std::time::Duration;

use gpui::components::{mobile::pull_to_refresh, *};
use gpui::icons::{Icon, LucideIcon};
use gpui::{
    App, Context, FontWeight, IntoElement, MouseButton, Pixels, PlatformInput, Point, TouchEvent,
    TouchId, TouchPhase, Window, div, prelude::*, px,
};

use crate::code_box::{code_snippet, preview_stage};
use crate::state::PlaygroundApp;

#[derive(Default)]
pub struct MobileDemo {
    dragging: bool,
    updates: usize,
    refreshing: bool,
}

fn refresh(app: &mut PlaygroundApp, window: &mut Window, cx: &mut Context<PlaygroundApp>) {
    if app.mobile.refreshing {
        return;
    }
    app.mobile.refreshing = true;
    app.log_event("PullToRefresh", "Requested an update", cx);

    // Give the spinner a full second on screen, even on a slow first frame.
    cx.on_next_frame(window, |_, _, cx| {
        cx.spawn(async move |app, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = app.update(cx, |app, cx| {
                app.mobile.updates += 1;
                app.mobile.refreshing = false;
                app.log_event("PullToRefresh", "New activity arrived", cx);
            });
        })
        .detach();
    });
}

// Defer until mouse dispatch has finished. GPUI also synthesizes mouse clicks
// for taps, so only start a simulated touch from a real mouse press.
fn touch(phase: TouchPhase, position: Point<Pixels>, window: &Window, cx: &mut App) {
    window.defer(cx, move |window, cx| {
        window.dispatch_event(
            PlatformInput::Touch(TouchEvent {
                id: TouchId(1),
                phase,
                position,
                ..Default::default()
            }),
            cx,
        );
    });
}

pub fn render(app: &PlaygroundApp, cx: &mut Context<PlaygroundApp>) -> impl IntoElement {
    let theme = cx.theme();
    let busy = app.mobile.refreshing;
    let list = div()
        .id("mobile-feed")
        .text_color(theme.foreground)
        .size_full()
        .overflow_y_scroll()
        .children((1..=12).rev().map(|index| {
            let number = index + app.mobile.updates;
            div()
                .flex()
                .items_center()
                .h(px(58.))
                .px(px(16.))
                .gap(px(12.))
                .border_b_1()
                .border_color(theme.border)
                .child(
                    Icon::new(LucideIcon::GitCommitHorizontal)
                        .size(px(20.))
                        .color(theme.muted_foreground),
                )
                .child(div().flex_1().child(format!("Build #{number}")))
                .child(if index == 12 && app.mobile.updates > 0 {
                    "Just now".into()
                } else {
                    format!("{}m ago", 13 - index)
                })
        }));

    let phone = div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(356.))
        .h(px(396.))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(px(20.))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .p(px(14.))
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Recent builds"),
                )
                .child(
                    button("refresh-builds")
                        .label("Refresh")
                        .leading_icon(LucideIcon::RefreshCw)
                        .outline()
                        .loading(busy)
                        .on_click(cx.listener(|app, _, window, cx| refresh(app, window, cx))),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .cursor_grab()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|app, e: &gpui::MouseDownEvent, window, cx| {
                        if !window.last_input_was_touch() {
                            app.mobile.dragging = true;
                            touch(TouchPhase::Started, e.position, window, cx);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(|app, e: &gpui::MouseMoveEvent, window, cx| {
                    if app.mobile.dragging {
                        touch(TouchPhase::Moved, e.position, window, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|app, e: &gpui::MouseUpEvent, window, cx| {
                        if std::mem::take(&mut app.mobile.dragging) {
                            touch(TouchPhase::Ended, e.position, window, cx);
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|app, e: &gpui::MouseUpEvent, window, cx| {
                        if std::mem::take(&mut app.mobile.dragging) {
                            touch(TouchPhase::Cancelled, e.position, window, cx);
                        }
                    }),
                )
                .child(
                    pull_to_refresh(
                        "feed",
                        busy,
                        cx.listener(|app, _, window, cx| refresh(app, window, cx)),
                    )
                    .size_full()
                    .text_color(theme.primary)
                    .child(list),
                ),
        );

    v_stack().spacing(px(16.))
        .child(page_header("Mobile").description("Touch controls for phones and tablets. Use a mouse to try the gestures here."))
        .child(card()
            .child(card_header().child(card_title("Pull to refresh"))
                .child(card_description("Drag down from the top of the list. Release when the arrow turns up to add a build, or drag back to cancel.")))
            .child(card_content().child(preview_stage(phone, cx))))
        .child(code_snippet("mobile-code", "PullToRefresh", r#"use gpui::components::mobile::pull_to_refresh;

pull_to_refresh("feed", self.refreshing, cx.listener(|view, _, _, cx| view.refresh(cx)))
    .flex_1().min_h_0()
    .child(list)"#.into(), cx.listener(|app, _, _, cx| app.log_event("Mobile", "Copied example", cx)), cx))
}
