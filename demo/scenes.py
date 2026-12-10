"""The README demo scenes for GPUI Playground (recorded by demo/record.py)."""

from record import App, Rec


def theme_transitions():
    """Showcases GPU-composited fullscreen & component-scoped shader ViewTransitions + accents."""
    import time
    from record import run

    app = App(page="blur", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "theme-transitions", show_cursor=True)
        # Scroll straight to Component-to-Component & Physical GPU Shader View Transitions.
        r.scroll_instant(r.lp(760, 420), 10)

        # Warm up the ViewTransition WGSL pipeline & snapshot textures off-camera (Cross-Fade
        # Light -> Dark -> Light) so the very first recorded Chromatic Warp runs with zero
        # cold shader-compilation stall on software Vulkan (Lavapipe).
        cf_x = app.win.x + int(1155 * app.win.w / 1300)
        cf_y = app.win.y + int(740 * app.win.h / 840)
        run("xdotool", "mousemove", str(cf_x), str(cf_y))
        for _ in range(2):
            run("xdotool", "click", "1")
            time.sleep(0.95)
        # Re-park pointer cleanly at neutral center before frame 0.
        r.mouse(r.lp(660, 460))
        time.sleep(0.25)

        r.caption("9 GPU shader ViewTransitions — 1-pass fullscreen compositor")
        r.pause(600)

        # 1. Chromatic Warp (Light -> Dark, 740ms)
        r.caption("Chromatic Warp — hyper-zoom spin with RGB aberration")
        r.click_and_burst(r.lp(390, 625), move_ms=300, burst_ms=1100, step_ms=35)
        r.pause(450)

        # 2. Page Curl (Dark -> Light, 680ms)
        r.caption("Page Curl — 3D cylindrical curl with specular ridge")
        r.click_and_burst(r.lp(405, 740), move_ms=280, burst_ms=1000, step_ms=35)
        r.pause(450)

        # 3. Shockwave (Light -> Dark, 620ms)
        r.caption("Shockwave — refractive optical ripple & caustic crest")
        r.click_and_burst(r.lp(1155, 625), move_ms=320, burst_ms=950, step_ms=35)
        r.pause(450)

        # 4. Liquid Dissolve (Dark -> Light, 660ms)
        r.caption("Liquid Dissolve — 3D glossy metaball droplets")
        r.click_and_burst(r.lp(645, 740), move_ms=300, burst_ms=1000, step_ms=35)
        r.pause(450)

        # 5. Radial Reveal (Light -> Dark, 420ms)
        r.caption("Radial Reveal — expands from exact pointer click origin")
        r.click_and_burst(r.lp(905, 740), move_ms=280, burst_ms=750, step_ms=35)
        r.pause(400)

        # 6. Component-scoped TransitionView + live navbar brand accents
        r.caption("Component-scoped TransitionView & live brand accents")
        r.click_and_burst(r.lp(1185, 100), move_ms=320, burst_ms=900, step_ms=35)
        r.click(r.lp(700, 27), ms=280, hold_ms=480)  # Emerald accent
        r.click(r.lp(750, 27), ms=220, hold_ms=650)  # Rose accent

        r.save(width=880)
    finally:
        app.close()


def liquid_glass_blur():
    """Showcases Composable LiquidGlass, Dual-Kawase BackdropBlur, Spinners, Drawer & CommandPalette."""
    app = App(page="blur", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "liquid-glass-blur", show_cursor=True)
        r.caption("Composable LiquidGlass — GPU Snell refraction & RGB prism")
        r.pause(600)

        # Drag the optical lens smoothly over subpixel text, badges, and colorful bars.
        r.drag_path(
            [
                r.lp(435, 595),
                r.lp(690, 525),
                r.lp(930, 585),
                r.lp(545, 650),
            ],
            move_ms=280,
            leg_ms=440,
            step_ms=42,
            end_hold_ms=260,
        )

        # Click inside the floating glass bar, then drag the bar itself.
        r.caption("Floating glass bar — live buttons inside refractive glass")
        r.click(r.lp(660, 675), ms=260, hold_ms=220)  # Pulse (0) -> Pulse (1)
        r.drag(r.lp(598, 675), r.lp(760, 595), move_ms=220, drag_ms=460, step_ms=42, end_hold_ms=260)

        # Open slide-over Drawer with GPU-blurred scrim & animate its spring slide-in.
        r.caption("Slide-over Drawer with GPU Dual-Kawase blurred scrim")
        r.click_and_burst(r.lp(1215, 132), move_ms=300, burst_ms=520, step_ms=55)
        r.pause(650)
        r.key("Escape", ms=300)

        # Open CommandPalette (⌘K) via its header button and fuzzy-filter pages.
        r.caption("CommandPalette (⌘K) — fuzzy jump across pages & actions")
        r.click(r.lp(1095, 132), ms=280, hold_ms=420)
        r.type("analyt", per_char=85)
        r.pause(750)
        r.key("Escape", ms=280)

        # Scroll to BlurContainer privacy shield & zero-relayout GPU Spinners / ProgressRing.
        r.caption("BlurContainer privacy shield & zero-relayout GPU spinners")
        r.scroll_instant(r.lp(760, 420), 24)
        r.pause(550)
        r.click(r.lp(775, 285), ms=280, hold_ms=650)  # Reveal Secret (unblur)
        r.burst(650, step_ms=60)  # Capture live spinner rotation

        r.save(width=880)
    finally:
        app.close()


def analytics_charts():
    """Showcases CartesianPlot, drag-brush range zoom, TimeRangePicker, FilterBar & BreakdownList."""
    app = App(page="analytics", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "analytics-charts", show_cursor=True)
        r.caption("Analytics dashboard: StatGroup, Sparklines & CartesianPlot")
        r.pause(550)

        # Scrub across the Area Sparkline + Baseline.
        r.hover_sweep([r.lp(325, 515), r.lp(435, 515), r.lp(545, 515)], leg_ms=240)
        r.pause(240)

        # Scroll down to StackedBar + Line CartesianPlot & BreakdownList.
        r.scroll_instant(r.lp(760, 420), 9)
        r.caption("Composable CartesianPlot — stacked bars, baselines & tooltips")
        r.hover_sweep(
            [r.lp(440, 155), r.lp(660, 155), r.lp(910, 155), r.lp(1100, 155)],
            leg_ms=240,
        )
        r.pause(250)

        # Scrub the smooth cumulative LineLayer chart.
        r.caption("Monotone spline LineLayer with dashed baseline & callouts")
        r.hover_sweep([r.lp(380, 520), r.lp(490, 495), r.lp(585, 470)], leg_ms=240)
        r.pause(300)

        # Drag-brush across the stacked bars to zoom the time range.
        r.caption("Drag-brush on bars to zoom range; click BreakdownList to filter")
        r.drag(r.lp(520, 155), r.lp(860, 155), move_ms=280, drag_ms=520, step_ms=42, end_hold_ms=550)

        # Click a model row in BreakdownList to add a live FilterBar chip.
        r.click(r.lp(790, 415), ms=300, hold_ms=550)

        # Scroll back to top to show synced TimeRangePicker + active FilterBar chip + updated KPIs.
        r.scroll_instant(r.lp(760, 420), -9)
        r.caption("Synced TimeRangePicker, faceted FilterBar & reactive KPIs")
        r.pause(550)
        r.click(r.lp(308, 165), ms=280, hold_ms=950)  # Open TimeRangePicker calendar popover

        r.save(width=880)
    finally:
        app.close()


def ai_components():
    """Showcases Build with AI live editor co-pilot (rig-agent + AppTools) & GFM Markdown widgets."""
    app = App(page="ai", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "ai-components", show_cursor=True)
        r.scroll_instant(r.lp(760, 420), 5)
        r.caption("Build with AI — non-blocking co-pilot over a live GPUI editor")
        r.pause(600)

        # Launch Build with AI overlay beside the live Freeform 2D Canvas.
        r.click(r.lp(385, 505), ms=320, hold_ms=600)

        # Click a prompt suggestion so the offline rig-agent runs multi-step foreground AppTools.
        r.caption("rig-agent streams reasoning & mutates the live canvas via AppTools")
        r.click(r.lp(1040, 575), ms=300, hold_ms=100)
        r.burst(3800, step_ms=65)
        r.pause(450)

        # Drag the floating Build with AI overlay slightly to prove it's movable & non-blocking.
        r.caption("Draggable floating overlay — live widgets updated behind it")
        r.drag(r.lp(990, 285), r.lp(1060, 325), move_ms=240, drag_ms=420, step_ms=42, end_hold_ms=600)

        # Close overlay cleanly via the page toggle button, then scroll to Markdown & Answer Components.
        r.click(r.lp(385, 505), ms=260, hold_ms=280)
        r.scroll_instant(r.lp(760, 420), 25)
        r.caption("Pure-GPUI GFM Markdown + extensible generative Answer Components")
        r.pause(1100)

        r.save(width=880)
    finally:
        app.close()


def freeform_canvas_dnd():
    """Showcases DragDropContainer live ghost preview & FreeformCanvas 2D drag/resize/snap/menu."""
    app = App(page="layout", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "freeform-canvas-dnd", show_cursor=True)
        r.scroll_instant(r.lp(760, 420), 26)
        r.caption("DragDropContainer — drag tiles with live-painted ghost preview")
        r.pause(550)

        # Drag Revenue tile from palette into Dashboard container.
        r.drag(r.lp(380, 175), r.lp(665, 465), move_ms=280, drag_ms=540, step_ms=42, end_hold_ms=420)
        # Drag P95 latency tile into Side column.
        r.drag(r.lp(560, 175), r.lp(1120, 555), move_ms=280, drag_ms=520, step_ms=42, end_hold_ms=480)

        # Scroll down to Freeform 2D Canvas.
        r.scroll_instant(r.lp(760, 420), 9)
        r.caption("Freeform 2D Canvas — drag widgets with magnetic snap guides")
        r.pause(450)

        # Drag a new KPI metric widget from the palette onto the canvas.
        r.drag(r.lp(360, 530), r.lp(630, 640), move_ms=280, drag_ms=540, step_ms=42, end_hold_ms=420)

        # Move Today's spend widget right to trigger magnetic sibling/center snap guides.
        r.caption("Magnetic snap guides, 8-way resize & marquee multi-select")
        r.drag(r.lp(755, 625), r.lp(820, 615), move_ms=240, drag_ms=440, step_ms=42, end_hold_ms=320)

        # Drag bottom-right resize handle of Hourly trend chart to demonstrate 8-way resize.
        r.click(r.lp(920, 645), ms=240, hold_ms=180)
        r.drag(r.lp(1018, 678), r.lp(985, 668), move_ms=200, drag_ms=360, step_ms=42, end_hold_ms=260)

        # Marquee rubber-band multi-select across widgets + open keyboard context menu (Shift+F10).
        r.drag(r.lp(660, 565), r.lp(880, 710), move_ms=240, drag_ms=460, step_ms=42, end_hold_ms=380)
        r.key("shift+F10", ms=900)

        r.save(width=880)
    finally:
        app.close()


def desktop_overlays():
    """Showcases GPU-blurred Dialog, ToastHost, 8-way FloatingWindow & standalone OS command popup."""
    app = App(page="overlays", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "desktop-overlays", show_cursor=True)
        r.caption("GPU-blurred in-window Dialog & stacked Toast notifications")
        r.pause(500)

        # Open standard in-window Dialog (GPU Dual-Kawase blur scrim).
        r.click(r.lp(392, 412), ms=280, hold_ms=750)
        # Click Confirm Publish (dismisses dialog and fires green Success toast!).
        r.click(r.lp(790, 488), ms=280, hold_ms=420)
        # Also trigger an Info toast to show clean toast stacking.
        r.click(r.lp(802, 412), ms=240, hold_ms=520)

        # Scroll to in-app FloatingWindow.
        r.scroll_instant(r.lp(760, 420), 12)
        r.caption("FloatingWindow — draggable header & 8-way perimeter resize")
        r.click(r.lp(392, 165), ms=280, hold_ms=450)
        # Drag header slightly left/up, then resize bottom-right corner.
        r.drag(r.lp(640, 282), r.lp(560, 235), move_ms=240, drag_ms=440, step_ms=42, end_hold_ms=250)
        r.drag(r.lp(780, 533), r.lp(890, 600), move_ms=240, drag_ms=440, step_ms=42, end_hold_ms=450)
        # Close the non-blocking FloatingWindow cleanly via the toggle button before switching pages.
        r.click(r.lp(392, 165), ms=240, hold_ms=260)

        # Switch to Desktop & Windows page, scroll to top, and open the standalone native OS popup launcher.
        r.caption("Native OS popup launcher — acronym fuzzy match & Tab actions")
        r.click(r.lp(110, 382), ms=320, hold_ms=260)
        r.scroll_instant(r.lp(760, 420), -14)
        r.frame(280)
        # Allow the new native X11 popup window + Vulkan swapchain to map and present cleanly.
        r.click_and_burst(r.lp(885, 355), move_ms=300, burst_ms=650, step_ms=65)
        r.type("nd", per_char=110)
        r.pause(450)
        r.key("Tab", ms=950)

        r.save(width=880)
    finally:
        app.close()


def pickers_trees_tables():
    """Showcases HSVA ColorPicker, FileDropzone, tri-state Tree & 10,000-row VirtualTable."""
    app = App(page="pickers", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "pickers-trees-tables", show_cursor=True)
        r.caption("HSVA ColorPicker — 2D spectrum, hue bar & live hex preview")
        r.pause(500)

        # Drag across 2D saturation/value spectrum.
        r.drag_path(
            [r.lp(468, 368), r.lp(380, 420), r.lp(495, 395)],
            move_ms=260,
            leg_ms=360,
            step_ms=42,
            end_hold_ms=260,
        )
        # Slide along rainbow hue bar & pick a preset swatch.
        r.drag(r.lp(465, 522), r.lp(355, 522), move_ms=220, drag_ms=420, step_ms=42, end_hold_ms=300)
        r.click(r.lp(435, 648), ms=240, hold_ms=350)

        # Add a simulated file to FileDropzone.
        r.caption("FileDropzone — native OS drag-and-drop & upload status")
        r.click(r.lp(1170, 265), ms=320, hold_ms=550)

        # Switch to Trees, Lists & Tables page.
        r.caption("Hierarchical Tree — cascading tri-state checkboxes & search")
        r.click(r.lp(110, 232), ms=320, hold_ms=480)
        r.click(r.lp(406, 474), ms=260, hold_ms=360)  # Check color_picker.rs
        r.click(r.lp(380, 290), ms=240, hold_ms=160)  # Focus Filter tree...
        r.type("scene", per_char=85)
        r.pause(750)
        r.key("ctrl+a", ms=80)
        r.key("BackSpace", ms=240)

        # Scroll down to 10,000-row VirtualTable & smoothly scroll rows.
        r.caption("VirtualTable (10,000 rows) & VirtualList via uniform_list")
        r.scroll_instant(r.lp(760, 420), 11)
        r.pause(350)
        r.scroll(r.lp(490, 540), 16, per_click_ms=55)
        r.pause(700)

        r.save(width=880)
    finally:
        app.close()


def icons_palette():
    """Showcases all 2,092 bundled Lucide SVGs with live search/spin/codegen & 242-token Palette."""
    app = App(page="icons", theme="light", accent="indigo")
    try:
        r = Rec(app.win, "icons-palette", show_cursor=True)
        r.caption("2,092 zero-copy bundled Lucide SVGs with live Rust codegen")
        r.pause(550)

        # Search icons and select one to inspect its generated snippet.
        r.click(r.lp(410, 378), ms=280, hold_ms=150)
        r.type("rocket", per_char=80)
        r.pause(350)
        r.click(r.lp(360, 575), ms=260, hold_ms=550)

        # Search bell & toggle GPU Ring animation + stroke width.
        r.caption("Live stroke width & GPU-animated Spin / Ring / Pulse modes")
        r.click(r.lp(410, 378), ms=240, hold_ms=100)
        r.key("ctrl+a", ms=60)
        r.key("BackSpace", ms=120)
        r.type("bell", per_char=80)
        r.pause(280)
        r.click(r.lp(360, 575), ms=240, hold_ms=260)
        r.click_and_burst(r.lp(1160, 378), move_ms=280, burst_ms=820, step_ms=50)  # Ring anim

        # Click Charts category chip.
        r.click(r.lp(410, 378), ms=240, hold_ms=80)
        r.key("ctrl+a", ms=60)
        r.key("BackSpace", ms=100)
        r.click(r.lp(755, 420), ms=240, hold_ms=520)  # Charts category

        # Switch to Color Palette (22 hues x 11 shades = 242 constants).
        r.caption("242 zero-cost palette tokens (22 hues × 11 shades 50–950)")
        r.click(r.lp(110, 725), ms=320, hold_ms=550)
        r.click(r.lp(795, 650), ms=280, hold_ms=420)  # Emerald 500
        r.click(r.lp(795, 795), ms=260, hold_ms=850)  # Sky 500

        r.save(width=880)
    finally:
        app.close()


ALL = {
    "theme-transitions": theme_transitions,
    "liquid-glass-blur": liquid_glass_blur,
    "analytics-charts": analytics_charts,
    "ai-components": ai_components,
    "freeform-canvas-dnd": freeform_canvas_dnd,
    "desktop-overlays": desktop_overlays,
    "pickers-trees-tables": pickers_trees_tables,
    "icons-palette": icons_palette,
}
