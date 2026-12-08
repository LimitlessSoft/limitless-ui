use limitless_ui::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let window = Window::new("limitless-ui")
        .decorations(Decorations::Custom(TitleBar::new()))
        .icon(app_icon());
    let layout = DockPanel::new();

    // Right: tabs docked on top, the example's code docked at the bottom,
    // and the preview filling what's left. Both docked parts can be resized
    // by dragging the gaps. No padding: the outer DockPanel already has it.
    let right = DockPanel::new().padding(0.0);
    let tabs = TabPanel::new().collapsible(true).height(Sizing::Fit);
    // Theme tab: the theme (others come from their own packages) and
    // overrides on top of it. Window tab: title bar and border. All of it
    // switchable while running.
    let appearance = Flow::new();
    let window_options = Flow::new();
    // Theme picker: dark is built in, the others come from their own packages.
    let themes: Vec<(&str, fn() -> Theme)> = [
        ("Dark", Theme::dark as fn() -> Theme),
        ("Light", limitless_theme_light::theme),
    ]
    .into_iter()
    .chain(limitless_themes::ALL.iter().copied())
    .collect();
    let theme = ComboBox::new(themes.iter().map(|(name, _)| *name)).selected(0);
    theme.on_change(move |combo| {
        if let Some(i) = combo.selected_index() {
            set_theme(themes[i].1());
        }
    });
    appearance.add(&theme);
    // A runtime override on top of whichever theme is picked; it stays
    // when the theme changes.
    let corner_sizes: [(&str, Icon, Option<f32>); 4] = [
        ("Theme corners", Icon::CornerMedium, None),
        ("Square corners", Icon::CornerSquare, Some(0.0)),
        ("Slightly rounded", Icon::CornerSmall, Some(4.0)),
        ("Very rounded", Icon::CornerLarge, Some(14.0)),
    ];
    let corners = ComboBox::new(corner_sizes.iter().map(|(name, _, _)| *name))
        .icons(corner_sizes.iter().map(|(_, icon, _)| *icon))
        .selected(0);
    let corner_id = std::cell::Cell::new(None);
    corners.on_change(move |combo| {
        if let Some(id) = corner_id.take() {
            remove_override(id);
        }
        if let Some(radius) = combo.selected_index().and_then(|i| corner_sizes[i].2) {
            corner_id.set(Some(override_theme(move |t| t.radius = radius)));
        }
    });
    appearance.add(&corners);
    // Gaps between children and around container edges, in every container
    // that uses the theme's spacing and padding (including the window's).
    let gap_sizes: [(&str, Icon, Option<f32>); 4] = [
        ("Theme gaps", Icon::GapMedium, None),
        ("No gaps", Icon::GapNone, Some(0.0)),
        ("Small gaps", Icon::GapSmall, Some(4.0)),
        ("Large gaps", Icon::GapLarge, Some(16.0)),
    ];
    let gaps = ComboBox::new(gap_sizes.iter().map(|(name, _, _)| *name))
        .icons(gap_sizes.iter().map(|(_, icon, _)| *icon))
        .selected(0);
    let gap_id = std::cell::Cell::new(None);
    gaps.on_change(move |combo| {
        if let Some(id) = gap_id.take() {
            remove_override(id);
        }
        if let Some(gap) = combo.selected_index().and_then(|i| gap_sizes[i].2) {
            gap_id.set(Some(override_theme(move |t| {
                t.spacing = gap;
                t.padding = gap;
            })));
        }
    });
    appearance.add(&gaps);

    let custom = Switch::new("Custom title bar").on(true);
    let centered = Switch::new("Center title");
    let border = Switch::new("Window border").on(true);
    let buttons = Switch::new("Min/max buttons").on(true);
    let resizable = Switch::new("Resizable").on(true);
    for switch in [&custom, &centered, &border, &buttons, &resizable] {
        window_options.add(switch);
    }
    // Applies the switches to the window, and hides the title bar options
    // while the custom title bar is off (they do nothing then).
    let apply_chrome: std::rc::Rc<dyn Fn()> = {
        let window = window.clone();
        let (custom, centered, border, buttons) =
            (custom.clone(), centered.clone(), border.clone(), buttons.clone());
        std::rc::Rc::new(move || {
            let on = custom.is_on();
            for option in [&centered, &border, &buttons] {
                option.set_visible(on);
            }
            if !on {
                window.set_decorations(Decorations::System);
                return;
            }
            let mut bar = TitleBar::new()
                .center_title(centered.is_on())
                .minimize(buttons.is_on())
                .maximize(buttons.is_on());
            if !border.is_on() {
                bar = bar.no_border();
            }
            window.set_decorations(Decorations::Custom(bar));
        })
    };
    for switch in [&custom, &centered, &border, &buttons] {
        let apply = apply_chrome.clone();
        switch.on_change(move |_, _| apply());
    }
    let win = window.clone();
    resizable.on_change(move |_, on| win.set_resizable(on));
    tabs.add_tab("Theme", &appearance);
    tabs.add_tab("Window", &window_options);
    // Hosts for the picked example: its preview and its code, either alone
    // or, for examples with several variants, as matching tab panels.
    let preview = DockPanel::new().padding(0.0);
    preview.add(&Panel::new().surface());
    let code = DockPanel::new().padding(0.0);
    code.add(&code_area().placeholder("Pick an example on the left"));
    right.add_docked(&tabs, Dock::Top);
    // No set_size: the tabs fit their content (more lines when the switches
    // wrap); dragging the gap still fixes a height.
    right.add_docked(&code, Dock::Bottom);
    right.set_fraction(&code, 0.5); // half the height; drag to change
    right.add(&preview);

    // Left: the examples, grouped in an accordion.
    let menu = Accordion::new()
        .collapsible(true)
        .width(Sizing::Fixed(150.0))
        .min_width(200.0)
        .indent(12.0)
        .height(Sizing::Fill);
    // The example buttons act as one group: turning one on turns the others off.
    let picked: Group = Default::default();
    let labels = Stack::vertical().content_width(Sizing::Fill);
    labels.add(&example_button("Simple Label", &[("", simple_label)], &preview, &code, &picked));
    labels.add(&example_button("Image", &[("", image)], &preview, &code, &picked));
    menu.add_section("Labels", &labels);
    menu.set_open(&labels, true);
    let containers = Stack::vertical().content_width(Sizing::Fill);
    containers.add(&example_button("Tabs", &[("", tab_panel)], &preview, &code, &picked));
    containers.add(&example_button("Accordions", ACCORDIONS, &preview, &code, &picked));
    containers.add(&example_button("Scroll View", &[("", scroll_view)], &preview, &code, &picked));
    containers.add(&example_button("Separators", &[("", separators)], &preview, &code, &picked));
    menu.add_section("Containers", &containers);
    let inputs = Stack::vertical().content_width(Sizing::Fill);
    inputs.add(&example_button("Buttons", BUTTONS, &preview, &code, &picked));
    inputs.add(&example_button("Switches", &[("", switches)], &preview, &code, &picked));
    inputs.add(&example_button("Choices", &[("", choices)], &preview, &code, &picked));
    inputs.add(&example_button("Numbers", &[("", numbers)], &preview, &code, &picked));
    inputs.add(&example_button("Code Colors", CODE_COLORS, &preview, &code, &picked));
    inputs.add(&example_button("Lists", &[("", lists)], &preview, &code, &picked));
    menu.add_section("Inputs", &inputs);
    let overlays = Stack::vertical().content_width(Sizing::Fill);
    overlays.add(&example_button("Tooltips", &[("", tooltips)], &preview, &code, &picked));
    overlays.add(&example_button("Menus", &[("", menus)], &preview, &code, &picked));
    overlays.add(&example_button("Dialogs", &[("", dialogs)], &preview, &code, &picked));
    overlays.add(&example_button("Toasts", &[("", toasts)], &preview, &code, &picked));
    menu.add_section("Overlays", &overlays);
    let charts = Stack::vertical().content_width(Sizing::Fill);
    charts.add(&example_button("Charts", CHARTS, &preview, &code, &picked));
    menu.add_section("Charts", &charts);
    let windows = Stack::vertical().content_width(Sizing::Fill);
    windows.add(&example_button("New Window", &[("", new_window)], &preview, &code, &picked));
    windows.add(&example_button("Custom Title Bar", &[("", custom_title_bar)], &preview, &code, &picked));
    windows.add(&example_button("No Decorations", &[("", no_decorations)], &preview, &code, &picked));
    menu.add_section("Windows", &windows);

    // Bottom bar (docked first, so it spans the full width): UI scale,
    // at its right end.
    let bottom = Stack::horizontal()
        .width(Sizing::Fill)
        .content_align(Align::Center)
        .main_align(Align::End);
    const SCALES: [f32; 11] = [0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
    let current = SCALES.iter().position(|&s| s == scale::scale()).unwrap_or(3);
    let zoom = ComboBox::new(SCALES.map(|s| format!("{}%", (s * 100.0).round())))
        .selected(current);
    zoom.on_change(|combo| {
        if let Some(i) = combo.selected_index() {
            set_scale(SCALES[i]);
        }
    });
    // Overlays: a tooltip, a dialog that reports back with a toast, and a
    // right-click menu.
    let about = Button::new("About");
    Tooltip::attach(&about, "Click for a dialog, right-click for a menu");
    about.on_click(|b| {
        let dialog = Dialog::new("limitless-ui").text("Every pixel drawn by hand.").buttons(["Close", "Nice"]);
        let window = b.window();
        dialog.on_result(move |_, r| {
            Toast::new(format!("Dialog result: {r:?}")).kind(ToastKind::Success).show(&window);
        });
        dialog.show(&b.window());
    });
    Menu::new()
        .item(MenuItem::new("Say hi").shortcut("Ctrl+H").on_click(|| println!("hi")))
        .separator()
        .item(MenuItem::new("Disabled").enabled(false))
        .item(MenuItem::new("More").submenu(Menu::new().item(MenuItem::new("Deeper"))))
        .attach(&about);
    bottom.add(&about);
    bottom.add(&Label::new("Scale"));
    bottom.add(&zoom);
    layout.add_docked(&bottom, Dock::Bottom);

    layout.add_docked(&menu, Dock::Left);

    // Far right: a strip of tool buttons (an accordion that is always
    // collapsed). Each button shows or hides a panel docked beside it.
    let tools = Accordion::new().collapsed(true).height(Sizing::Fill);
    layout.add_docked(&tools, Dock::Right);
    let inspector = Panel::new().surface();
    inspector.add(&ScrollView::new(&resources())); // scrolls when the window is short
    inspector.set_visible(false);
    layout.add_docked(&inspector, Dock::Right);
    layout.set_size(&inspector, 240.0);
    layout.set_min_size(&inspector, 200.0); // can't be dragged narrower
    let toggle = Button::new("Inspector").with_icon(Icon::Info).toggle(true);
    toggle.on_click(move |b| inspector.set_visible(b.is_on()));
    tools.add_button(&toggle);

    layout.add(&right);
    window.add(&layout);

    run(window)
}

/// How many one-second samples the resource charts keep.
const HISTORY: usize = 60;

/// What this demo uses (memory, CPU, threads) over the last minute, as
/// charts refreshed every second; the legends show the current values.
/// Read from /proc, so Linux only; elsewhere the charts stay empty.
fn resources() -> Stack {
    // Spans the inspector (it scrolls vertically); every child spans its width.
    let list = Stack::vertical()
        .width(Sizing::Fill)
        .content_width(Sizing::Fill)
        .padding(12.0);
    list.add(&Label::new("Resources"));
    list.add(&Separator::horizontal());
    let chart = || Chart::new().height(Sizing::Fixed(120.0));
    let (memory, cpu, threads) = (chart(), chart(), chart());
    for chart in [&memory, &cpu, &threads] {
        list.add(chart);
    }

    /// One sample: memory and peak (MiB), user and system CPU (%), threads.
    #[derive(Clone, Copy)]
    struct Sample {
        uptime: u64,
        rss: f32,
        peak: f32,
        user: f32,
        system: f32,
        threads: f32,
    }
    let mut history: std::collections::VecDeque<Sample> = Default::default();

    let start = std::time::Instant::now();
    let mut last = (start, cpu_ticks());
    let mut refresh = move || {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let field = |name: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(name))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f32>().ok())
                .unwrap_or(f32::NAN)
        };

        // CPU: process time used since the last refresh, over wall time.
        let now = std::time::Instant::now();
        let ticks = cpu_ticks();
        let (user, system) = match (ticks, last.1) {
            (Some(t), Some(before)) => {
                // Linux counts in 1/100 s ticks.
                let wall = (now - last.0).as_secs_f32().max(0.001);
                let percent = |a: u64, b: u64| (a - b) as f32 / 100.0 / wall * 100.0;
                (percent(t.0, before.0), percent(t.1, before.1))
            }
            _ => (f32::NAN, f32::NAN),
        };
        last = (now, ticks);

        if history.len() == HISTORY {
            history.pop_front();
        }
        history.push_back(Sample {
            uptime: start.elapsed().as_secs(),
            rss: field("VmRSS:") / 1024.0,
            peak: field("VmHWM:") / 1024.0,
            user,
            system,
            threads: field("Threads:"),
        });

        let column = |f: fn(&Sample) -> f32| history.iter().map(f).collect::<Vec<f32>>();
        let current = |f: fn(&Sample) -> f32, unit: &str| match history.back().map(f) {
            Some(v) if v.is_finite() => format!("{v:.1}{unit}"),
            _ => "n/a".into(),
        };
        let labels: Vec<String> = history.iter().map(|s| format!("{}s", s.uptime)).collect();

        memory.clear_series();
        memory.add_series(Series::line(format!("RSS {}", current(|s| s.rss, " MiB")), column(|s| s.rss)));
        memory.add_series(Series::line(format!("Peak {}", current(|s| s.peak, "")), column(|s| s.peak)));
        cpu.clear_series();
        cpu.add_series(Series::stacked_bars(format!("User {}", current(|s| s.user, "%")), column(|s| s.user)));
        cpu.add_series(Series::stacked_bars(format!("Sys {}", current(|s| s.system, "%")), column(|s| s.system)));
        threads.clear_series();
        threads.add_series(Series::bars(
            format!("Threads {}", current(|s| s.threads, "").trim_end_matches(".0")),
            column(|s| s.threads),
        ));
        for chart in [&memory, &cpu, &threads] {
            chart.set_labels(labels.clone());
        }
    };
    refresh();
    every(std::time::Duration::from_secs(1), refresh);
    list
}

/// User and system CPU time this process has used, in ticks.
fn cpu_ticks() -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // Fields after the command name (which may contain spaces) in "(...)".
    let rest = &stat[stat.rfind(')')? + 2..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    Some((fields.get(11)?.parse().ok()?, fields.get(12)?.parse().ok()?))
}

/// One variant of an example: its tab title, and a function that adds its
/// widgets to a panel and returns its own code.
type Variant = (&'static str, fn(&Panel) -> &'static str);

/// The code view used for every example.
fn code_area() -> TextArea {
    TextArea::new().syntax(Syntax::rust())
}

/// A button that, when clicked, shows `variants` in `preview` and their
/// code in `code`. One variant is shown on its own; several get a tab panel
/// each in the preview and the code, kept on the same tab.
/// The menu's example buttons; at most one is on.
type Group = std::rc::Rc<std::cell::RefCell<Vec<Button>>>;

/// A toggle button in the left menu; turning it on shows the example (and
/// turns the group's other buttons off). Clicking the shown one keeps it on.
fn example_button(
    name: &str,
    variants: &'static [Variant],
    preview: &DockPanel,
    code: &DockPanel,
    group: &Group,
) -> Button {
    let button = Button::new(name).toggle(true);
    group.borrow_mut().push(button.clone());
    let (preview, code, group) = (preview.clone(), code.clone(), group.clone());
    button.on_click(move |this| {
        if !this.is_on() {
            // Clicked while showing: keep it on, nothing to change.
            this.set_on(true);
            return;
        }
        for other in group.borrow().iter() {
            if !std::ptr::eq(other.base(), this.base()) {
                other.set_on(false);
            }
        }
        preview.clear();
        code.clear();
        if let [(_, build)] = variants {
            let panel = Panel::new().surface();
            let text = code_area();
            text.set_text(build(&panel));
            preview.add(&panel);
            code.add(&text);
            return;
        }
        let (preview_tabs, code_tabs) = (TabPanel::new(), TabPanel::new());
        for (title, build) in variants {
            let panel = Panel::new();
            let text = code_area();
            text.set_text(build(&panel));
            preview_tabs.add_tab(*title, &panel);
            // A dock panel stretches the code view over the whole tab.
            let holder = DockPanel::new().padding(0.0);
            holder.add(&text);
            code_tabs.add_tab(*title, &holder);
        }
        let other = code_tabs.clone();
        preview_tabs.on_change(move |_, i| other.select_index(i));
        let other = preview_tabs.clone();
        code_tabs.on_change(move |_, i| other.select_index(i));
        preview.add(&preview_tabs);
        code.add(&code_tabs);
    });
    button
}

// ---- examples: each adds its widgets to `panel` and returns its own code ----

fn simple_label(panel: &Panel) -> &'static str {
    let label = Label::new("Hello, world!");
    panel.add(&label);

    r#"let label = Label::new("Hello, world!");
panel.add(&label);"#
}

fn image(panel: &Panel) -> &'static str {
    let gradient = Image::from_fn(64, 64, |x, y| Color::rgb(((x * 4) << 16 | (y * 4) << 8 | 0xC0) as u32))
        .width(Sizing::Fixed(160.0))
        .radius(12.0);
    panel.add(&gradient);

    r#"let gradient = Image::from_fn(64, 64, |x, y| Color::rgb(((x * 4) << 16 | (y * 4) << 8 | 0xC0) as u32))
    .width(Sizing::Fixed(160.0))
    .radius(12.0);
panel.add(&gradient);"#
}

fn tab_panel(panel: &Panel) -> &'static str {
    let tabs = TabPanel::new()
        .width(Sizing::Fixed(320.0))
        .height(Sizing::Fixed(160.0));
    tabs.add_tab("General", &Label::new("General settings go here."));
    tabs.add_tab("Advanced", &Button::new("Reset everything"));
    tabs.add_tab("About", &Label::new("limitless-ui"));
    panel.add(&tabs);

    r#"let tabs = TabPanel::new().width(Sizing::Fixed(320.0)).height(Sizing::Fixed(160.0));
tabs.add_tab("General", &Label::new("General settings go here."));
tabs.add_tab("Advanced", &Button::new("Reset everything"));
tabs.add_tab("About", &Label::new("limitless-ui"));
panel.add(&tabs);"#
}

const ACCORDIONS: &[Variant] = &[
    ("Basic", accordion_basic),
    ("One at a time", accordion_single),
    ("Collapsible", accordion_collapsible),
    ("Nested", accordion_nested),
];

fn accordion_basic(panel: &Panel) -> &'static str {
    let accordion = Accordion::new().width(Sizing::Fixed(260.0));
    let general = Stack::vertical();
    general.add(&Switch::new("Notifications").on(true));
    general.add(&Switch::new("Auto-save"));
    accordion.add_section("General", &general);
    accordion.add_section("Advanced", &Button::new("Reset everything"));
    accordion.add_section("About", &Label::new("limitless-ui"));
    accordion.set_open(&general, true);
    panel.add_at(&accordion, 16.0, 16.0);

    r#"let accordion = Accordion::new().width(Sizing::Fixed(260.0));
let general = Stack::vertical();
general.add(&Switch::new("Notifications").on(true));
general.add(&Switch::new("Auto-save"));
accordion.add_section("General", &general);
accordion.add_section("Advanced", &Button::new("Reset everything"));
accordion.add_section("About", &Label::new("limitless-ui"));
accordion.set_open(&general, true);
panel.add_at(&accordion, 16.0, 16.0);"#
}

fn accordion_single(panel: &Panel) -> &'static str {
    // Opening one section closes the others.
    let accordion = Accordion::new().width(Sizing::Fixed(260.0)).allow_multiple(false);
    accordion.add_section("Step 1", &Label::new("Pick a project."));
    accordion.add_section("Step 2", &Label::new("Choose a template."));
    accordion.add_section("Step 3", &Button::new("Create"));
    panel.add_at(&accordion, 16.0, 16.0);

    r#"// Opening one section closes the others.
let accordion = Accordion::new().width(Sizing::Fixed(260.0)).allow_multiple(false);
accordion.add_section("Step 1", &Label::new("Pick a project."));
accordion.add_section("Step 2", &Label::new("Choose a template."));
accordion.add_section("Step 3", &Button::new("Create"));
panel.add_at(&accordion, 16.0, 16.0);"#
}

fn accordion_collapsible(panel: &Panel) -> &'static str {
    // The hamburger button collapses it to a strip; collapsed, a section
    // opens in a popup and a button is clicked directly.
    let accordion = Accordion::new()
        .collapsible(true)
        .width(Sizing::Fixed(200.0))
        .height(Sizing::Fixed(240.0));
    accordion.add_section("Files", &Label::new("main.rs"));
    accordion.add_section("Search", &Label::new("Nothing found."));
    accordion.add_button(&Button::new("Settings").with_icon(Icon::Info));
    panel.add_at(&accordion, 16.0, 16.0);

    r#"// The hamburger button collapses it to a strip; collapsed, a section
// opens in a popup and a button is clicked directly.
let accordion = Accordion::new()
    .collapsible(true)
    .width(Sizing::Fixed(200.0))
    .height(Sizing::Fixed(240.0));
accordion.add_section("Files", &Label::new("main.rs"));
accordion.add_section("Search", &Label::new("Nothing found."));
accordion.add_button(&Button::new("Settings").with_icon(Icon::Info));
panel.add_at(&accordion, 16.0, 16.0);"#
}

fn accordion_nested(panel: &Panel) -> &'static str {
    // A section's content can be another accordion. Inner ones skip the
    // background and indent their content, so the levels read as a tree.
    let accordion = Accordion::new().width(Sizing::Fixed(280.0)).indent(12.0);

    let src = Accordion::new().no_background().indent(12.0);
    let ui = Stack::vertical();
    ui.add(&Label::new("button.rs"));
    ui.add(&Label::new("label.rs"));
    src.add_section("ui", &ui);
    let render = Stack::vertical();
    render.add(&Label::new("canvas.rs"));
    render.add(&Label::new("text.rs"));
    src.add_section("render", &render);
    src.set_open(&ui, true);
    accordion.add_section("src", &src);

    let demos = Accordion::new().no_background().indent(12.0);
    demos.add_section("general", &Label::new("main.rs"));
    accordion.add_section("demos", &demos);

    accordion.set_open(&src, true);
    panel.add_at(&accordion, 16.0, 16.0);

    r#"// A section's content can be another accordion. Inner ones skip the
// background and indent their content, so the levels read as a tree.
let accordion = Accordion::new().width(Sizing::Fixed(280.0)).indent(12.0);

let src = Accordion::new().no_background().indent(12.0);
let ui = Stack::vertical();
ui.add(&Label::new("button.rs"));
ui.add(&Label::new("label.rs"));
src.add_section("ui", &ui);
let render = Stack::vertical();
render.add(&Label::new("canvas.rs"));
render.add(&Label::new("text.rs"));
src.add_section("render", &render);
src.set_open(&ui, true);
accordion.add_section("src", &src);

let demos = Accordion::new().no_background().indent(12.0);
demos.add_section("general", &Label::new("main.rs"));
accordion.add_section("demos", &demos);

accordion.set_open(&src, true);
panel.add_at(&accordion, 16.0, 16.0);"#
}

const BUTTONS: &[Variant] = &[
    ("Click", button_click),
    ("Toggle", button_toggle),
    ("Icons", button_icons),
];

fn button_click(panel: &Panel) -> &'static str {
    let count = std::cell::Cell::new(0);
    let button = Button::new("Click me");
    button.on_click(move |b| {
        count.set(count.get() + 1);
        b.set_text(format!("Clicked {} times", count.get()));
    });
    panel.add_at(&button, 16.0, 16.0);

    r#"let count = std::cell::Cell::new(0);
let button = Button::new("Click me");
button.on_click(move |b| {
    count.set(count.get() + 1);
    b.set_text(format!("Clicked {} times", count.get()));
});
panel.add_at(&button, 16.0, 16.0);"#
}

fn button_toggle(panel: &Panel) -> &'static str {
    // Each click flips it on or off; it looks raised only while on.
    let row = Stack::horizontal();
    let status = Label::new("Bold: off");
    let bold = Button::new("Bold").toggle(true);
    let shown = status.clone();
    bold.on_click(move |b| {
        shown.set_text(if b.is_on() { "Bold: on" } else { "Bold: off" });
    });
    row.add(&bold);
    row.add(&Button::new("Italic").toggle(true));
    let underline = Button::new("Underline").toggle(true);
    underline.set_on(true);
    row.add(&underline);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"// Each click flips it on or off; it looks raised only while on.
let row = Stack::horizontal();
let status = Label::new("Bold: off");
let bold = Button::new("Bold").toggle(true);
let shown = status.clone();
bold.on_click(move |b| {
    shown.set_text(if b.is_on() { "Bold: on" } else { "Bold: off" });
});
row.add(&bold);
row.add(&Button::new("Italic").toggle(true));
let underline = Button::new("Underline").toggle(true);
underline.set_on(true);
row.add(&underline);
row.add(&status);
panel.add_at(&row, 16.0, 16.0);"#
}

fn button_icons(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    row.add(&Button::new("Left").with_icon(Icon::Sun));
    row.add(&Button::new("Right").with_icon(Icon::Moon).icon_position(IconPosition::Right));
    row.add(&Button::new("Top").with_icon(Icon::Info).icon_position(IconPosition::Top));
    row.add(&Button::new("Bottom").with_icon(Icon::Info).icon_position(IconPosition::Bottom));
    row.add(&Button::new("").with_icon(Icon::Menu)); // icon only
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
row.add(&Button::new("Left").with_icon(Icon::Sun));
row.add(&Button::new("Right").with_icon(Icon::Moon).icon_position(IconPosition::Right));
row.add(&Button::new("Top").with_icon(Icon::Info).icon_position(IconPosition::Top));
row.add(&Button::new("Bottom").with_icon(Icon::Info).icon_position(IconPosition::Bottom));
row.add(&Button::new("").with_icon(Icon::Menu)); // icon only
panel.add_at(&row, 16.0, 16.0);"#
}

fn switches(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    list.add(&Switch::new("Notifications"));
    list.add(&Switch::new("").sides(Icon::Sun, Icon::Moon));
    list.add(&Switch::new("").sides("Off", "On").on(true));
    list.add(&Switch::new("View").sides("List", "Grid"));
    list.add(&Switch::new("Night mode").knob_icons(Icon::Sun, Icon::Moon));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
list.add(&Switch::new("Notifications"));
list.add(&Switch::new("").sides(Icon::Sun, Icon::Moon));
list.add(&Switch::new("").sides("Off", "On").on(true));
list.add(&Switch::new("View").sides("List", "Grid"));
list.add(&Switch::new("Night mode").knob_icons(Icon::Sun, Icon::Moon));
panel.add_at(&list, 16.0, 16.0);"#
}

fn scroll_view(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    for i in 1..=50 {
        list.add(&Label::new(format!("Line {i}")));
    }
    let view = ScrollView::new(&list).width(Sizing::Fixed(220.0)).height(Sizing::Fixed(240.0));
    panel.add_at(&view, 16.0, 16.0);

    r#"let list = Stack::vertical();
for i in 1..=50 {
    list.add(&Label::new(format!("Line {i}")));
}
let view = ScrollView::new(&list).width(Sizing::Fixed(220.0)).height(Sizing::Fixed(240.0));
panel.add_at(&view, 16.0, 16.0);"#
}

fn separators(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let list = Stack::vertical();
    list.add(&Label::new("Above"));
    list.add(&Separator::horizontal().length(200.0));
    list.add(&Label::new("Below"));
    row.add(&list);
    row.add(&Separator::vertical().length(80.0));
    row.add(&Label::new("Beside"));
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let list = Stack::vertical();
list.add(&Label::new("Above"));
list.add(&Separator::horizontal().length(200.0));
list.add(&Label::new("Below"));
row.add(&list);
row.add(&Separator::vertical().length(80.0));
row.add(&Label::new("Beside"));
panel.add_at(&row, 16.0, 16.0);"#
}

fn choices(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    list.add(&CheckBox::new("Remember me").checked(true));
    list.add(&CheckBox::new("Send reports"));
    let partial = CheckBox::new("Some files");
    partial.set_indeterminate(true);
    list.add(&partial);
    list.add(&RadioGroup::horizontal(["Small", "Medium", "Large"]).selected(1));
    let size = RadioGroup::vertical(["Light", "Dark", "System"]).selected(2);
    size.on_change(|group, _| println!("theme: {:?}", group.selected_text()));
    list.add(&size);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
list.add(&CheckBox::new("Remember me").checked(true));
list.add(&CheckBox::new("Send reports"));
let partial = CheckBox::new("Some files");
partial.set_indeterminate(true);
list.add(&partial);
list.add(&RadioGroup::horizontal(["Small", "Medium", "Large"]).selected(1));
let size = RadioGroup::vertical(["Light", "Dark", "System"]).selected(2);
size.on_change(|group, _| println!("theme: {:?}", group.selected_text()));
list.add(&size);
panel.add_at(&list, 16.0, 16.0);"#
}

fn tooltips(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let save = Button::new("Save");
    Tooltip::attach(&save, "Save the file (Ctrl+S)");
    let info = Button::new("").with_icon(Icon::Info);
    Tooltip::attach(&info, "Tooltips can span\nseveral lines");
    row.add(&save);
    row.add(&info);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let save = Button::new("Save");
Tooltip::attach(&save, "Save the file (Ctrl+S)");
let info = Button::new("").with_icon(Icon::Info);
Tooltip::attach(&info, "Tooltips can span\nseveral lines");
row.add(&save);
row.add(&info);
panel.add_at(&row, 16.0, 16.0);"#
}

fn menus(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let file = Button::new("File");
    let menu = Menu::new()
        .item(MenuItem::new("New").shortcut("Ctrl+N").on_click(|| println!("new")))
        .item(MenuItem::new("Open").icon(Icon::Menu).shortcut("Ctrl+O"))
        .separator()
        .item(MenuItem::new("Recent").submenu(Menu::new().item(MenuItem::new("main.rs")).item(MenuItem::new("lib.rs"))))
        .item(MenuItem::new("Close").enabled(false));
    file.on_click(move |b| menu.open_below(b));
    row.add(&file);
    let target = Label::new("Right-click me");
    Menu::new()
        .item(MenuItem::new("Copy").on_click(|| println!("copy")))
        .item(MenuItem::new("Paste").on_click(|| println!("paste")))
        .attach(&target);
    row.add(&target);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let file = Button::new("File");
let menu = Menu::new()
    .item(MenuItem::new("New").shortcut("Ctrl+N").on_click(|| println!("new")))
    .item(MenuItem::new("Open").icon(Icon::Menu).shortcut("Ctrl+O"))
    .separator()
    .item(MenuItem::new("Recent").submenu(Menu::new().item(MenuItem::new("main.rs")).item(MenuItem::new("lib.rs"))))
    .item(MenuItem::new("Close").enabled(false));
file.on_click(move |b| menu.open_below(b));
row.add(&file);
let target = Label::new("Right-click me");
Menu::new()
    .item(MenuItem::new("Copy").on_click(|| println!("copy")))
    .item(MenuItem::new("Paste").on_click(|| println!("paste")))
    .attach(&target);
row.add(&target);
panel.add_at(&row, 16.0, 16.0);"#
}

fn dialogs(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let status = Label::new("");
    let open = Button::new("Delete file...");
    let s = status.clone();
    open.on_click(move |b| {
        let dialog = Dialog::new("Delete file?")
            .text("This cannot be undone.")
            .buttons(["Cancel", "Delete"])
            .default_button(0);
        let s = s.clone();
        dialog.on_result(move |_, r| s.set_text(match r {
            Some(1) => "Deleted",
            _ => "Kept",
        }));
        dialog.show(&b.window());
    });
    row.add(&open);
    row.add(&status);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let status = Label::new("");
let open = Button::new("Delete file...");
let s = status.clone();
open.on_click(move |b| {
    let dialog = Dialog::new("Delete file?")
        .text("This cannot be undone.")
        .buttons(["Cancel", "Delete"])
        .default_button(0);
    let s = s.clone();
    dialog.on_result(move |_, r| s.set_text(match r {
        Some(1) => "Deleted",
        _ => "Kept",
    }));
    dialog.show(&b.window());
});
row.add(&open);
row.add(&status);
panel.add_at(&row, 16.0, 16.0);"#
}

fn toasts(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    for (name, kind) in [
        ("Info", ToastKind::Info),
        ("Success", ToastKind::Success),
        ("Warning", ToastKind::Warning),
        ("Error", ToastKind::Error),
    ] {
        let button = Button::new(name);
        button.on_click(move |b| {
            Toast::new(format!("{name} toast")).kind(kind).show(&b.window());
        });
        row.add(&button);
    }
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
for (name, kind) in [
    ("Info", ToastKind::Info),
    ("Success", ToastKind::Success),
    ("Warning", ToastKind::Warning),
    ("Error", ToastKind::Error),
] {
    let button = Button::new(name);
    button.on_click(move |b| {
        Toast::new(format!("{name} toast")).kind(kind).show(&b.window());
    });
    row.add(&button);
}
panel.add_at(&row, 16.0, 16.0);"#
}

fn numbers(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let slider = Slider::new(0.0, 100.0).step(5.0).value(40.0);
    let number = NumberBox::new().range(0.0, 100.0).step(5.0).value(40.0);
    let progress = ProgressBar::new().value(0.4);
    let (n, p) = (number.clone(), progress.clone());
    slider.on_change(move |_, v| {
        n.set_value(v);
        p.set_value(v as f32 / 100.0);
    });
    let s = slider.clone();
    number.on_change(move |_, v| s.set_value(v));
    for w in [&slider as &dyn Widget, &number, &progress, &ProgressBar::new().indeterminate(true)] {
        list.add(w);
    }
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let slider = Slider::new(0.0, 100.0).step(5.0).value(40.0);
let number = NumberBox::new().range(0.0, 100.0).step(5.0).value(40.0);
let progress = ProgressBar::new().value(0.4);
let (n, p) = (number.clone(), progress.clone());
slider.on_change(move |_, v| {
    n.set_value(v);
    p.set_value(v as f32 / 100.0);
});
let s = slider.clone();
number.on_change(move |_, v| s.set_value(v));
for w in [&slider as &dyn Widget, &number, &progress, &ProgressBar::new().indeterminate(true)] {
    list.add(w);
}
panel.add_at(&list, 16.0, 16.0);"#
}

fn lists(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let items = (1..=1000).map(|i| format!("Item {i}"));
    row.add(&ListView::new(items).selection_mode(SelectionMode::Multiple).width(Sizing::Fixed(160.0)).height(Sizing::Fixed(240.0)));
    let table = Table::new(["Name", "Size"]).rows([["main.rs", "12"], ["lib.rs", "3"], ["window.rs", "40"]]);
    row.add(&table.width(Sizing::Fixed(240.0)).height(Sizing::Fixed(240.0)));
    let tree = TreeView::new().width(Sizing::Fixed(180.0)).height(Sizing::Fixed(240.0));
    tree.add(TreeItem::new("src").expanded(true).child(TreeItem::new("ui").children(["widget.rs", "theme.rs"])).child("lib.rs"));
    row.add(&tree);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let items = (1..=1000).map(|i| format!("Item {i}"));
row.add(&ListView::new(items).selection_mode(SelectionMode::Multiple).width(Sizing::Fixed(160.0)).height(Sizing::Fixed(240.0)));
let table = Table::new(["Name", "Size"]).rows([["main.rs", "12"], ["lib.rs", "3"], ["window.rs", "40"]]);
row.add(&table.width(Sizing::Fixed(240.0)).height(Sizing::Fixed(240.0)));
let tree = TreeView::new().width(Sizing::Fixed(180.0)).height(Sizing::Fixed(240.0));
tree.add(TreeItem::new("src").expanded(true).child(TreeItem::new("ui").children(["widget.rs", "theme.rs"])).child("lib.rs"));
row.add(&tree);
panel.add_at(&row, 16.0, 16.0);"#
}

fn new_window(panel: &Panel) -> &'static str {
    let open = Button::new("Open window");
    open.on_click(|_| {
        let window = Window::new("Second window").size(320.0, 200.0);
        let list = Stack::vertical().spacing(8.0).padding(16.0);
        list.add(&Label::new("A window opened with show()."));
        let close = Button::new("Close");
        close.on_click(|button| {
            button.window().close();
        });
        list.add(&close);
        window.add(&list);
        show(window);
    });
    panel.add_at(&open, 16.0, 16.0);

    r#"let open = Button::new("Open window");
open.on_click(|_| {
    let window = Window::new("Second window").size(320.0, 200.0);
    let list = Stack::vertical().spacing(8.0).padding(16.0);
    list.add(&Label::new("A window opened with show()."));
    let close = Button::new("Close");
    close.on_click(|button| {
        button.window().close();
    });
    list.add(&close);
    window.add(&list);
    show(window);
});
panel.add_at(&open, 16.0, 16.0);"#
}

fn custom_title_bar(panel: &Panel) -> &'static str {
    let open = Button::new("Open window");
    open.on_click(|_| {
        let bar = TitleBar::new().center_title(true).minimize(false).maximize(false);
        let window = Window::new("Custom title bar")
            .size(320.0, 200.0)
            .decorations(Decorations::Custom(bar))
            .resizable(false);
        window.add_at(&Label::new("Drawn by limitless-ui, not the OS."), 16.0, 16.0);
        show(window);
    });
    panel.add_at(&open, 16.0, 16.0);

    r#"let open = Button::new("Open window");
open.on_click(|_| {
    let bar = TitleBar::new().center_title(true).minimize(false).maximize(false);
    let window = Window::new("Custom title bar")
        .size(320.0, 200.0)
        .decorations(Decorations::Custom(bar))
        .resizable(false);
    window.add_at(&Label::new("Drawn by limitless-ui, not the OS."), 16.0, 16.0);
    show(window);
});
panel.add_at(&open, 16.0, 16.0);"#
}

fn no_decorations(panel: &Panel) -> &'static str {
    let open = Button::new("Open window");
    open.on_click(|_| {
        let window = Window::new("Popup")
            .size(240.0, 120.0)
            .decorations(Decorations::None);
        let list = Stack::vertical().spacing(8.0).padding(16.0);
        list.add(&Label::new("No title bar, no border."));
        let close = Button::new("Close");
        close.on_click(|button| {
            button.window().close();
        });
        list.add(&close);
        window.add(&list);
        show(window);
    });
    panel.add_at(&open, 16.0, 16.0);

    r#"let open = Button::new("Open window");
open.on_click(|_| {
    let window = Window::new("Popup")
        .size(240.0, 120.0)
        .decorations(Decorations::None);
    let list = Stack::vertical().spacing(8.0).padding(16.0);
    list.add(&Label::new("No title bar, no border."));
    let close = Button::new("Close");
    close.on_click(|button| {
        button.window().close();
    });
    list.add(&close);
    window.add(&list);
    show(window);
});
panel.add_at(&open, 16.0, 16.0);"#
}

const CODE_COLORS: &[Variant] = &[
    ("Rust", colors_rust),
    ("C#", colors_csharp),
    ("JavaScript", colors_javascript),
    ("Python", colors_python),
    ("Custom", colors_custom),
];

/// Adds a code editor showing `sample` in `syntax`'s colors.
fn show_code(panel: &Panel, syntax: Syntax, sample: &str) {
    let editor = TextArea::new().width(420.0).rows(7).syntax(syntax);
    editor.set_text(sample);
    panel.add_at(&editor, 16.0, 16.0);
}

fn colors_rust(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::rust(), "// Rust\nfn main() {\n    let n: i32 = 42;\n    println!(\"{n}\");\n}");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::rust());
editor.set_text("// Rust\nfn main() {\n    let n: i32 = 42;\n    println!(\"{n}\");\n}");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_csharp(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::csharp(), "// C#\npublic class Hello {\n    static void Main() {\n        Console.WriteLine(\"Hi\");\n    }\n}");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::csharp());
editor.set_text("// C#\npublic class Hello {\n    static void Main() {\n        Console.WriteLine(\"Hi\");\n    }\n}");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_javascript(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::javascript(), "/* JS */\nconst greet = (name) => {\n    return `Hello, ${name}`;\n};\nconsole.log(greet('world'), 3.14);");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::javascript());
editor.set_text("/* JS */\nconst greet = (name) => {\n    return `Hello, ${name}`;\n};\nconsole.log(greet('world'), 3.14);");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_python(panel: &Panel) -> &'static str {
    show_code(panel, Syntax::python(), "# Python\ndef greet(name: str) -> None:\n    print(f\"Hello, {name}\")\n\ngreet('world')");

    r##"let editor = TextArea::new().width(420.0).rows(7).syntax(Syntax::python());
editor.set_text("# Python\ndef greet(name: str) -> None:\n    print(f\"Hello, {name}\")\n\ngreet('world')");
panel.add_at(&editor, 16.0, 16.0);"##
}

fn colors_custom(panel: &Panel) -> &'static str {
    let lua = Syntax::new("Lua")
        .keywords(&["local", "function", "end", "return"])
        .line_comment("--")
        .string('"');
    show_code(panel, lua, "-- Lua\nlocal function greet(name)\n    return \"Hello, \" .. name\nend");

    r##"// Describe any other language:
let lua = Syntax::new("Lua")
    .keywords(&["local", "function", "end", "return"])
    .line_comment("--")
    .string('"');
let editor = TextArea::new().width(420.0).rows(7).syntax(lua);
editor.set_text("-- Lua\nlocal function greet(name)\n    return \"Hello, \" .. name\nend");
panel.add_at(&editor, 16.0, 16.0);

// Switch language at any time:
editor.set_syntax(Some(Syntax::rust()));"##
}

const CHARTS: &[Variant] = &[
    ("Lines", chart_lines),
    ("Bars", chart_bars),
    ("Stacked", chart_stacked),
    ("Candles", chart_candles),
    ("Mixed", chart_mixed),
];

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Every chart example is this size.
fn chart() -> Chart {
    Chart::new().width(Sizing::Fixed(560.0)).height(Sizing::Fixed(300.0))
}

fn chart_lines(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(MONTHS)
        .series(Series::line("Visitors", [42.0, 48.0, 51.0, 47.0, 60.0, 72.0, 80.0, 77.0, 69.0, 64.0, 58.0, 66.0]))
        .series(Series::line("Signups", [12.0, 15.0, 14.0, 18.0, 22.0, 30.0, 34.0, 31.0, 27.0, 25.0, 21.0, 26.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Jan", "Feb", "Mar", /* ... */ "Dec"])
    .series(Series::line("Visitors", [42.0, 48.0, 51.0, /* ... */ 66.0]))
    .series(Series::line("Signups", [12.0, 15.0, 14.0, /* ... */ 26.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn chart_bars(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(["Q1", "Q2", "Q3", "Q4"])
        .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
        .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Several bar series stand side by side.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Q1", "Q2", "Q3", "Q4"])
    .series(Series::bars("2025", [120.0, 135.0, 128.0, 160.0]))
    .series(Series::bars("2026", [140.0, 150.0, 171.0, 185.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn chart_stacked(panel: &Panel) -> &'static str {
    let chart = chart()
        .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
        .series(Series::stacked_bars("Web", [30.0, 34.0, 29.0, 41.0, 45.0, 22.0, 18.0]))
        .series(Series::stacked_bars("Mobile", [22.0, 25.0, 28.0, 24.0, 30.0, 38.0, 35.0]))
        .series(Series::stacked_bars("Refunds", [-4.0, -2.0, -5.0, -3.0, -6.0, -2.0, -1.0]));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Stacked series pile up: positive values upwards, negative downwards.
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .labels(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])
    .series(Series::stacked_bars("Web", [30.0, 34.0, 29.0, 41.0, 45.0, 22.0, 18.0]))
    .series(Series::stacked_bars("Mobile", [22.0, 25.0, 28.0, 24.0, 30.0, 38.0, 35.0]))
    .series(Series::stacked_bars("Refunds", [-4.0, -2.0, -5.0, -3.0, -6.0, -2.0, -1.0]));
panel.add_at(&chart, 16.0, 16.0);"#
}

/// A made-up but repeatable price history.
fn prices() -> Vec<Candle> {
    let mut price = 100.0;
    (0..40)
        .map(|i| {
            let t = i as f32;
            let open = price;
            let close = open + (t * 1.7).sin() * 4.0 + 0.4;
            let high = open.max(close) + 0.5 + (t * 0.9).cos().abs() * 2.0;
            let low = open.min(close) - 0.5 - (t * 1.3).sin().abs() * 2.0;
            price = close;
            Candle::new(open, high, low, close)
        })
        .collect()
}

fn chart_candles(panel: &Panel) -> &'static str {
    let chart = chart().series(Series::candles("ACME", prices()));
    panel.add_at(&chart, 16.0, 16.0);

    r#"let mut price = 100.0;
let candles: Vec<Candle> = (0..40)
    .map(|i| {
        let t = i as f32;
        let open = price;
        let close = open + (t * 1.7).sin() * 4.0 + 0.4;
        let high = open.max(close) + 0.5 + (t * 0.9).cos().abs() * 2.0;
        let low = open.min(close) - 0.5 - (t * 1.3).sin().abs() * 2.0;
        price = close;
        Candle::new(open, high, low, close)
    })
    .collect();
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .series(Series::candles("ACME", candles));
panel.add_at(&chart, 16.0, 16.0);"#
}

fn chart_mixed(panel: &Panel) -> &'static str {
    let candles = prices();
    // 5-step moving average of the closes.
    let average: Vec<f32> = (0..candles.len())
        .map(|i| {
            let from = i.saturating_sub(4);
            let window = &candles[from..=i];
            window.iter().map(|c| c.close).sum::<f32>() / window.len() as f32
        })
        .collect();
    let chart = chart()
        .series(Series::candles("ACME", candles))
        .series(Series::line("Average (5)", average).color(Color::rgb(0xF2A33A)));
    panel.add_at(&chart, 16.0, 16.0);

    r#"// Any kinds can share one chart, e.g. candles with a moving average.
let candles = prices();
let average: Vec<f32> = (0..candles.len())
    .map(|i| {
        let window = &candles[i.saturating_sub(4)..=i];
        window.iter().map(|c| c.close).sum::<f32>() / window.len() as f32
    })
    .collect();
let chart = Chart::new()
    .width(Sizing::Fixed(560.0))
    .height(Sizing::Fixed(300.0))
    .series(Series::candles("ACME", candles))
    .series(Series::line("Average (5)", average).color(Color::rgb(0xF2A33A)));
panel.add_at(&chart, 16.0, 16.0);"#
}

/// A 64x64 blue disc with a lighter ring, drawn by hand (no image files).
fn app_icon() -> WindowIcon {
    const N: u32 = 64;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    let c = (N as f32 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            // Antialiased edge of the disc.
            let alpha = (c + 0.5 - d).clamp(0.0, 1.0);
            let ring = (d - c * 0.55).abs() < 4.0;
            let (r, g, b) = if ring { (150, 200, 255) } else { (40, 110, 220) };
            rgba.extend_from_slice(&[r, g, b, (alpha * 255.0) as u8]);
        }
    }
    WindowIcon::from_rgba(rgba, N, N).expect("icon size matches its pixels")
}
