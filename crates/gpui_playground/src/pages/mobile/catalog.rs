use gpui::icons::LucideIcon;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sample {
    #[default]
    Refresh,
    Sheet,
    Swipe,
    Navigation,
    Keyboard,
    Hold,
    Grouped,
    Actions,
    Search,
    Wheel,
    Zoom,
    Reorder,
    Pager,
    Floating,
    Snack,
}

pub(super) struct Example {
    pub sample: Sample,
    pub icon: LucideIcon,
    pub name: &'static str,
    pub guide: &'static str,
    pub code: &'static str,
}

pub(super) const EXAMPLES: &[Example] = &[
    Example {
        sample: Sample::Refresh,
        icon: LucideIcon::RefreshCw,
        name: "Pull to refresh",
        guide: "Pull down at the top of the feed, then release. A new build arrives after one second.",
        code: r#"pull_to_refresh("feed", self.refreshing, cx.listener(|app, _, _, cx| app.refresh(cx)))
    .size_full().child(list)"#,
    },
    Example {
        sample: Sample::Sheet,
        icon: LucideIcon::PanelBottom,
        name: "Bottom sheet",
        guide: "Open the sheet, then drag the handle up to expand. Scroll the contents or drag down to dismiss.",
        code: r#"bottom_sheet("details", self.open, on_dismiss)
    .title("Build details").snap_points([0.45, 0.72, 1.0]).child(content)"#,
    },
    Example {
        sample: Sample::Swipe,
        icon: LucideIcon::Inbox,
        name: "Swipe actions",
        guide: "Swipe a row in either direction. Open another row to close the first. Try enabling full swipe.",
        code: r#"swipe_actions("inbox-row").group(&self.group)
    .leading(pin).trailing(archive).full_swipe(self.full_swipe).child(row)"#,
    },
    Example {
        sample: Sample::Navigation,
        icon: LucideIcon::SquareStack,
        name: "Navigation stack",
        guide: "Open a folder. Drag from the left edge, then release to go back or slide back to cancel.",
        code: r#"navigation_stack("folders", self.depth, on_change)
    .child(root).child(folder).child(details)"#,
    },
    Example {
        sample: Sample::Keyboard,
        icon: LucideIcon::Keyboard,
        name: "Keyboard avoidance",
        guide: "Focus a field near the bottom, then show the simulated keyboard. Type using your computer keyboard.",
        code: r#"keyboard_avoiding_view("account")
    .field(&name_focus, name_input).field(&email_focus, email_input)"#,
    },
    Example {
        sample: Sample::Hold,
        icon: LucideIcon::Hand,
        name: "Long press menu",
        guide: "Hold a file or right-click it to open its menu. Select a command or tap outside to dismiss.",
        code: r#"long_press_menu("file", row)
    .entry(MenuEntry::item_with_icon("Bookmark", LucideIcon::Bookmark, on_bookmark))"#,
    },
    Example {
        sample: Sample::Grouped,
        icon: LucideIcon::LayoutList,
        name: "Grouped list",
        guide: "Change a setting. The trailing switch and the description can update independently.",
        code: r#"grouped_list().title("Notifications")
    .child(grouped_row("Build alerts").icon(LucideIcon::Bell).accessory(toggle))"#,
    },
    Example {
        sample: Sample::Actions,
        icon: LucideIcon::ListChecks,
        name: "Action sheet",
        guide: "Open the menu and choose a command. Use Cancel, the backdrop or a downward drag to close it.",
        code: r#"action_sheet("commands", self.open, on_dismiss)
    .title("Release notes").action(share).action(remove.destructive())"#,
    },
    Example {
        sample: Sample::Search,
        icon: LucideIcon::ListFilter,
        name: "Searchable picker",
        guide: "Filter 1,000 stations by name or number, then select one. Clear the query to return to the full list.",
        code: r#"searchable_picker("station", stations, self.selected,
    cx.listener(|app, index, _, cx| app.choose(*index, cx)))"#,
    },
    Example {
        sample: Sample::Wheel,
        icon: LucideIcon::Timer,
        name: "Wheel picker",
        guide: "Drag or flick the wheel, tap a value, or use the mouse wheel. The chosen interval snaps to the center.",
        code: r#"wheel_picker("interval", intervals, self.index, on_change)"#,
    },
    Example {
        sample: Sample::Zoom,
        icon: LucideIcon::Scan,
        name: "Zoomable view",
        guide: "Double-tap a detail or use the zoom buttons, then drag to explore. A supported trackpad can pinch.",
        code: r#"zoomable_view("photo").max_zoom(4.0).controls(true)
    .child(img(source).size_full())"#,
    },
    Example {
        sample: Sample::Reorder,
        icon: LucideIcon::ListOrdered,
        name: "Reorderable list",
        guide: "Hold a step until it lifts. Drag it above or below another step and release to move it.",
        code: r#"reorderable_list("steps", px(56.), cx.listener(|app, &(from, to), _, cx| {
    let row = app.rows.remove(from);
    app.rows.insert(to, row);
    cx.notify();
})).children(rows)"#,
    },
    Example {
        sample: Sample::Pager,
        icon: LucideIcon::GalleryHorizontal,
        name: "Swipe pager",
        guide: "Swipe left or right to change cards. Use the dots to jump to a specific page.",
        code: r#"swipe_pager("tour", self.page, on_change)
    .child(welcome).child(sync).child(ready)"#,
    },
    Example {
        sample: Sample::Floating,
        icon: LucideIcon::CirclePlus,
        name: "Floating action",
        guide: "Tap + to see creation shortcuts. Choose one to add an item, or tap outside to close.",
        code: r#"floating_action_button("create", new_file)
    .action(new_folder).action(new_note)"#,
    },
    Example {
        sample: Sample::Snack,
        icon: LucideIcon::MessageSquare,
        name: "Snackbar",
        guide: "Archive the message, then try Undo before the notification expires after five seconds.",
        code: r#"snackbar("notice", ToastItem::new(id, "Archived").success().action("Undo", undo), on_dismiss)
    .duration(Duration::from_secs(5))"#,
    },
];
