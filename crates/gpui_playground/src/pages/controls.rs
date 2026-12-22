//! Interactive Toggle/Switch, Indeterminate Checkbox Tree, RadioGroup Cards & Slider page.

use gpui::components::*;
use gpui::{Context, IntoElement, div, prelude::*, px};

use crate::code_box::{preview_stage, prop_chip_row};
use crate::state::PlaygroundApp;

pub fn render(app: &PlaygroundApp, cx: &mut Context<PlaygroundApp>) -> impl IntoElement {
    let parent_state = app.parent_check_state();

    v_stack()
        .spacing(px(20.))
        .child(
            page_header("Toggles, Checkboxes, Radio Groups & Sliders")
                .description(
                    "Boolean switches with thumb icons, tri-state indeterminate checkboxes, Radio Cards, and range sliders.",
                ),
        )
        .child(
            grid(2)
                .spacing(px(16.))
                // Toggle / Switch Workbench
                .child(
                    card()
                        .child(
                            card_header()
                                .bordered()
                                .child(card_title("Toggle / Switch Workbench"))
                                .child(card_description(format!(
                                    "Current state: {}",
                                    if app.switch_on { "ON" } else { "OFF" }
                                ))),
                        )
                        .child(
                            card_content()
                                .child(preview_stage(
                                    div().w_full().max_w(px(360.)).child(
                                        toggle("wb-switch", app.switch_on)
                                            .size(app.switch_size)
                                            .with_icons(app.switch_icons)
                                            .label_left(app.switch_label_left)
                                            .disabled(app.switch_disabled)
                                            .label("Automatic deployments")
                                            .description("Trigger builds whenever commits land on main.")
                                            .on_change(cx.listener(|this, v, _, cx| {
                                                this.switch_on = *v;
                                                this.log_event("Toggle", format!("checked -> {v}"), cx);
                                            })),
                                    ),
                                    cx,
                                ))
                                .child(
                                    h_stack()
                                        .justify_between()
                                        .child(label("Size"))
                                        .child(
                                            h_stack().spacing(px(6.)).children(
                                                [
                                                    (ComponentSize::Sm, "Sm"),
                                                    (ComponentSize::Md, "Md"),
                                                    (ComponentSize::Lg, "Lg"),
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                .map(|(i, (sz, name))| {
                                                    button(("sw-sz", i))
                                                        .size(ComponentSize::Xs)
                                                        .outline()
                                                        .selected(app.switch_size == sz)
                                                        .label(name)
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.switch_size = sz;
                                                                cx.notify();
                                                            },
                                                        ))
                                                }),
                                            ),
                                        ),
                                )
                                .child(prop_chip_row(
                                    "Icons inside thumb",
                                    toggle("sw-ico", app.switch_icons)
                                        .size(ComponentSize::Sm)
                                        .on_change(cx.listener(|this, v, _, cx| {
                                            this.switch_icons = *v;
                                            cx.notify();
                                        })),
                                    cx,
                                ))
                                .child(prop_chip_row(
                                    "Label on left (space-between)",
                                    toggle("sw-left", app.switch_label_left)
                                        .size(ComponentSize::Sm)
                                        .on_change(cx.listener(|this, v, _, cx| {
                                            this.switch_label_left = *v;
                                            cx.notify();
                                        })),
                                    cx,
                                ))
                                .child(prop_chip_row(
                                    "Disabled",
                                    toggle("sw-dis", app.switch_disabled)
                                        .size(ComponentSize::Sm)
                                        .on_change(cx.listener(|this, v, _, cx| {
                                            this.switch_disabled = *v;
                                            cx.notify();
                                        })),
                                    cx,
                                )),
                        ),
                )
                // Indeterminate Checkbox Tree + Slider synced to ProgressBar
                .child(
                    v_stack()
                        .spacing(px(16.))
                        .child(
                            card()
                                .child(
                                    card_header()
                                        .bordered()
                                        .child(card_title("Tri-state Checkbox Tree"))
                                        .child(card_description(format!(
                                            "Parent automatically updates to {parent_state:?}"
                                        ))),
                                )
                                .child(
                                    card_content().child(
                                        checkbox_group()
                                            .child(
                                                checkbox("chk-parent", parent_state)
                                                    .label("Select all notification channels")
                                                    .on_change(cx.listener(|this, checked, _, cx| {
                                                        this.child_checks = [*checked; 3];
                                                        this.log_event(
                                                            "Checkbox(All)",
                                                            format!("all -> {checked}"),
                                                            cx,
                                                        );
                                                    })),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(24.))
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(8.))
                                                    .child(
                                                        checkbox("chk-c0", app.child_checks[0])
                                                            .label("Email summaries")
                                                            .description("Daily digest at 09:00 UTC")
                                                            .on_change(cx.listener(
                                                                |this, v, _, cx| {
                                                                    this.child_checks[0] = *v;
                                                                    cx.notify();
                                                                },
                                                            )),
                                                    )
                                                    .child(
                                                        checkbox("chk-c1", app.child_checks[1])
                                                            .label("Desktop push notifications")
                                                            .on_change(cx.listener(
                                                                |this, v, _, cx| {
                                                                    this.child_checks[1] = *v;
                                                                    cx.notify();
                                                                },
                                                            )),
                                                    )
                                                    .child(
                                                        checkbox("chk-c2", app.child_checks[2])
                                                            .label("SMS security alerts")
                                                            .on_change(cx.listener(
                                                                |this, v, _, cx| {
                                                                    this.child_checks[2] = *v;
                                                                    cx.notify();
                                                                },
                                                            )),
                                                    ),
                                            ),
                                    ),
                                ),
                        )
                        .child(
                            card()
                                .child(
                                    card_header()
                                        .bordered()
                                        .child(card_title("Slider Linked to ProgressBar")),
                                )
                                .child(
                                    card_content()
                                        .child(slider(&app.demo_slider))
                                        .child(
                                            h_stack()
                                                .spacing(px(12.))
                                                .flex_wrap()
                                                .child(
                                                    toggle("pg-pb-shimmer", app.progress_shimmer)
                                                        .size(ComponentSize::Xs)
                                                        .label("Active shimmer")
                                                        .on_change(cx.listener(|this, v, _, cx| {
                                                            this.progress_shimmer = *v;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    toggle("pg-pb-indet", app.progress_indeterminate)
                                                        .size(ComponentSize::Xs)
                                                        .label("Indeterminate")
                                                        .on_change(cx.listener(|this, v, _, cx| {
                                                            this.progress_indeterminate = *v;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    toggle("pg-pb-inside", app.progress_label_inside)
                                                        .size(ComponentSize::Xs)
                                                        .label("Inside label")
                                                        .on_change(cx.listener(|this, v, _, cx| {
                                                            this.progress_label_inside = *v;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    toggle("pg-pb-steps", app.progress_steps)
                                                        .size(ComponentSize::Xs)
                                                        .label("Notched steps")
                                                        .on_change(cx.listener(|this, v, _, cx| {
                                                            this.progress_steps = *v;
                                                            cx.notify();
                                                        })),
                                                ),
                                        )
                                        .child(
                                            h_stack()
                                                .spacing(px(6.))
                                                .flex_wrap()
                                                .children(
                                                    [0.0_f32, 10.0, 50.0, 90.0, 100.0]
                                                        .into_iter()
                                                        .enumerate()
                                                        .map(|(idx, val)| {
                                                            let active = (app.synced_progress - val).abs() < 0.5;
                                                            let btn = button(("pg-pb-jump", idx))
                                                                .size(ComponentSize::Xs)
                                                                .label(format!("{val:.0}%"))
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    this.synced_progress = val;
                                                                    this.demo_slider.update(cx, |s, cx| {
                                                                        s.set_value(val, cx);
                                                                    });
                                                                    cx.notify();
                                                                }));
                                                            if active { btn.secondary() } else { btn.ghost() }
                                                        }),
                                                ),
                                        )
                                        .child(
                                            h_stack().spacing(px(6.)).flex_wrap().children(
                                                [
                                                    (ProgressTone::Primary, "Primary"),
                                                    (ProgressTone::Success, "Success"),
                                                    (ProgressTone::Info, "Info"),
                                                    (ProgressTone::Warning, "Warning"),
                                                    (ProgressTone::Destructive, "Destructive"),
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                .map(|(idx, (tone, lbl))| {
                                                    let active = app.progress_tone == tone;
                                                    let btn = button(("pg-pb-tone", idx))
                                                        .size(ComponentSize::Xs)
                                                        .label(lbl)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.progress_tone = tone;
                                                            cx.notify();
                                                        }));
                                                    if active { btn.primary() } else { btn.outline() }
                                                }),
                                            ),
                                        )
                                        .child({
                                            let mut pb = progress_bar(app.synced_progress)
                                                .animated("controls-synced-progress")
                                                .tone(app.progress_tone)
                                                .size(if app.progress_label_inside {
                                                    ComponentSize::Xl
                                                } else {
                                                    ComponentSize::Lg
                                                })
                                                .label("Mirrored ProgressBar (spring + GPU shimmer)")
                                                .value_text(format!(
                                                    "{:.0} / 100 units",
                                                    app.synced_progress
                                                ))
                                                .description("Drag slider above or toggle shimmer, indeterminate, notched steps, and tones.")
                                                .show_percentage(true)
                                                .precision(1)
                                                .label_inside(app.progress_label_inside)
                                                .indeterminate(app.progress_indeterminate)
                                                .shimmer(app.progress_shimmer);
                                            if app.progress_steps {
                                                pb = pb.steps(10);
                                            }
                                            pb
                                        }),
                                ),
                        ),
                ),
        )
        // ProgressBar Modes Gallery
        .child(
            card()
                .child(
                    card_header().bordered().child(
                        v_stack()
                            .spacing(px(2.))
                            .child(card_title("ProgressBar Variants (Stacked, Steps, Inside Label & Indeterminate)"))
                            .child(card_description("Luminous gradient fills, top specular highlight, zero-relayout GPU shimmer, tabular precision, and multi-segment legends.")),
                    ),
                )
                .child(
                    card_content().child(
                        grid(2)
                            .gap(px(20.))
                            .child(
                                v_stack()
                                    .spacing(px(14.))
                                    .child(
                                        progress_bar(0.0)
                                            .size(ComponentSize::Lg)
                                            .label("Multi-Segment Job Progress")
                                            .value_text("14,820,000 / 20,000,000")
                                            .description("182 batches/s · ETA 14m · Live concurrency: 80")
                                            .shimmer(true)
                                            .show_percentage(true)
                                            .precision(2)
                                            .show_legend(true)
                                            .segments([
                                                ProgressSegment::new(56.4).success().label("Done"),
                                                ProgressSegment::new(15.2).info().label("Skipped"),
                                                ProgressSegment::new(2.5).destructive().label("Failed"),
                                            ]),
                                    )
                                    .child(
                                        progress_bar(70.0)
                                            .size(ComponentSize::Md)
                                            .success()
                                            .steps(10)
                                            .label("Notched 10-Step Verification")
                                            .show_percentage(true),
                                    ),
                            )
                            .child(
                                v_stack()
                                    .spacing(px(14.))
                                    .child(
                                        progress_bar(app.synced_progress)
                                            .animated("controls-inside-pb")
                                            .size(ComponentSize::Xl)
                                            .tone(app.progress_tone)
                                            .shimmer(true)
                                            .label("XL Pill With Centered Inside Label")
                                            .label_inside(true)
                                            .precision(1),
                                    )
                                    .child(
                                        progress_bar(84.0)
                                            .size(ComponentSize::Sm)
                                            .warning()
                                            .label("Storage Quota Warning")
                                            .value_text("840 GB / 1 TB")
                                            .show_percentage(true),
                                    )
                                    .child(
                                        progress_bar(0.0)
                                            .size(ComponentSize::Md)
                                            .info()
                                            .indeterminate(true)
                                            .label("Indeterminate Planning Pass"),
                                    ),
                            ),
                    ),
                ),
        )
        // RadioGroup List vs Cards
        .child(
            card()
                .child(
                    card_header()
                        .bordered()
                        .child(
                            h_stack()
                                .justify_between()
                                .child(
                                    v_stack()
                                        .spacing(px(2.))
                                        .child(card_title("RadioGroup (List & Cards)"))
                                        .child(card_description(format!(
                                            "Selected plan: \"{}\"",
                                            app.selected_plan
                                        ))),
                                )
                                .child(
                                    h_stack()
                                        .spacing(px(14.))
                                        .child(
                                            toggle("rg-cards", app.radio_cards_mode)
                                                .size(ComponentSize::Sm)
                                                .label("Cards style")
                                                .on_change(cx.listener(|this, v, _, cx| {
                                                    this.radio_cards_mode = *v;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            toggle("rg-horiz", app.radio_horizontal)
                                                .size(ComponentSize::Sm)
                                                .label("Horizontal")
                                                .on_change(cx.listener(|this, v, _, cx| {
                                                    this.radio_horizontal = *v;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
                .child(
                    card_content().child(
                        radio_group(
                            "wb-radio-plan",
                            vec![
                                RadioOption::new("hobby", "Hobby")
                                    .description("Great for side projects and local prototypes.")
                                    .meta("Free forever"),
                                RadioOption::new("pro", "Pro Team")
                                    .description("Unlimited workspaces, GPU profiling & SSO.")
                                    .meta("$29 / seat / month"),
                                RadioOption::new("enterprise", "Enterprise")
                                    .description("Dedicated support, SLA, and custom security controls.")
                                    .meta("Custom pricing"),
                            ],
                        )
                        .variant(if app.radio_cards_mode {
                            RadioVariant::Cards
                        } else {
                            RadioVariant::List
                        })
                        .horizontal(app.radio_horizontal)
                        .selected(Some(app.selected_plan))
                        .on_change(cx.listener(|this, v, _, cx| {
                            this.selected_plan = *v;
                            this.log_event("RadioGroup", format!("plan -> {v}"), cx);
                        })),
                    ),
                ),
        )
}
