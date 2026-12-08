use limitless_ui::prelude::*;

mod apps_pages;
mod buttons_pages;
mod chart_pages;
mod overlay_pages;
mod display_pages;
use display_pages::portrait;
mod layout_pages;
mod dates_pages;
mod list_pages;
mod tabs_pages;
mod range_pages;
mod power_pages;
mod table_pages;
mod text_pages;
use chart_pages::CHART_PAGES;
use power_pages::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Draw with the GPU when there is one (Vulkan, then Metal or DX12,
    // then OpenGL), else with the CPU. LIMITLESS_UI_BACKEND=cpu overrides.
    run(main_window(), &[Backend::Vulkan, Backend::Metal, Backend::Dx12, Backend::Gl, Backend::Cpu])
}

/// Build the demo's main window with all its content.
fn main_window() -> Window {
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
    // Renderer: pick another while the demo runs. A single choice falls
    // back to the CPU when it doesn't work here.
    let renderers: [(&str, &[Backend]); 6] = [
        ("Auto (GPU first)", &[]),
        ("Vulkan", &[Backend::Vulkan, Backend::Cpu]),
        ("Metal", &[Backend::Metal, Backend::Cpu]),
        ("DirectX 12", &[Backend::Dx12, Backend::Cpu]),
        ("OpenGL", &[Backend::Gl, Backend::Cpu]),
        ("CPU", &[Backend::Cpu]),
    ];
    let renderer = ComboBox::new(renderers.iter().map(|(name, _)| *name)).selected(0);
    let drawing = Label::new("Drawing with: …").muted(true);
    let show_active = {
        let drawing = drawing.clone();
        move || {
            let name = active_backend().map_or("…".to_string(), |b| b.to_string());
            drawing.set_text(format!("Drawing with: {name}"));
        }
    };
    // The first window picks its backend once it opens; the label follows.
    after(std::time::Duration::from_millis(200), show_active.clone());
    let show_after_pick = show_active.clone();
    renderer.on_change(move |combo| {
        if let Some(i) = combo.selected_index() {
            set_backends(renderers[i].1);
            after(std::time::Duration::from_millis(50), show_after_pick.clone());
        }
    });
    // Vsync: off draws as fast as possible (see the FPS on Charts > Live Chart).
    let vsync_switch = Switch::new("VSync").on(vsync());
    vsync_switch.on_change(|_, on| set_vsync(on));
    let rendering = Flow::new();
    rendering.add(&renderer);
    rendering.add(&vsync_switch);
    rendering.add(&drawing);
    // Pretend the GPU died (a driver reset): the windows move to the next
    // backend, or the CPU.
    let lose = Button::new("Simulate GPU loss");
    {
        let show_active = show_active.clone();
        lose.on_click(move |_| {
            simulate_gpu_loss();
            after(std::time::Duration::from_millis(100), show_active.clone());
        });
    }
    rendering.add(&lose);
    tabs.add_tab("Rendering", &rendering);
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
    labels.add(&example_button("Labels", display_pages::LABELS, &preview, &code, &picked).with_icon(Icon::Text));
    labels.add(&example_button("Image", display_pages::IMAGES, &preview, &code, &picked).with_icon(Icon::Image));
    labels.add(&example_button("Avatars", display_pages::AVATARS, &preview, &code, &picked).with_icon(Icon::Image));
    labels.add(&example_button("Badges", display_pages::BADGES, &preview, &code, &picked).with_icon(Icon::Bell));
    labels.add(&example_button("Alerts", display_pages::ALERTS, &preview, &code, &picked).with_icon(Icon::Warning));
    labels.add(&example_button("Code Blocks", display_pages::CODE_BLOCKS, &preview, &code, &picked).with_icon(Icon::Code));
    labels.add(&example_button("Keyboard Keys", display_pages::KBDS, &preview, &code, &picked).with_icon(Icon::Input));
    labels.add(&example_button("Stats", display_pages::STATS, &preview, &code, &picked).with_icon(Icon::Chart));
    labels.add(&example_button("Empty State", display_pages::EMPTY_STATES, &preview, &code, &picked).with_icon(Icon::Layers));
    labels.add(&example_button("Breadcrumbs", display_pages::BREADCRUMBS, &preview, &code, &picked).with_icon(Icon::ChevronRight));
    menu.add_section("Labels", &labels);
    menu.set_icon(&labels, Some(Icon::Text));
    menu.set_open(&labels, true);
    let containers = Stack::vertical().content_width(Sizing::Fill);
    containers.add(&example_button("Tabs", tabs_pages::TABS, &preview, &code, &picked).with_icon(Icon::Tabs));
    containers.add(&example_button("Accordions", tabs_pages::ACCORDIONS, &preview, &code, &picked).with_icon(Icon::Rows));
    for &(name, icon, variants) in layout_pages::LAYOUT_PAGES {
        containers.add(&example_button(name, variants, &preview, &code, &picked).with_icon(icon));
    }
    containers.add(&example_button("Separators", display_pages::SEPARATORS, &preview, &code, &picked).with_icon(Icon::Separator));
    menu.add_section("Containers", &containers);
    menu.set_icon(&containers, Some(Icon::Layout));
    let inputs = Stack::vertical().content_width(Sizing::Fill);
    inputs.add(&example_button("Buttons", buttons_pages::BUTTONS, &preview, &code, &picked).with_icon(Icon::Button));
    inputs.add(&example_button("Button Groups", buttons_pages::BUTTON_GROUPS, &preview, &code, &picked).with_icon(Icon::Layout));
    inputs.add(&example_button("Switches", buttons_pages::SWITCHES, &preview, &code, &picked).with_icon(Icon::Toggle));
    inputs.add(&example_button("Choices", buttons_pages::CHOICES, &preview, &code, &picked).with_icon(Icon::Radio));
    inputs.add(&example_button("Text Boxes", text_pages::TEXT_BOXES, &preview, &code, &picked).with_icon(Icon::Input));
    inputs.add(&example_button("Numbers", text_pages::NUMBERS, &preview, &code, &picked).with_icon(Icon::Hash));
    inputs.add(&example_button("Combo Boxes", text_pages::COMBO_BOXES, &preview, &code, &picked).with_icon(Icon::ChevronDown));
    inputs.add(&example_button("Autocomplete", text_pages::AUTOCOMPLETES, &preview, &code, &picked).with_icon(Icon::Search));
    inputs.add(&example_button("Sliders", range_pages::SLIDERS, &preview, &code, &picked).with_icon(Icon::Separator));
    inputs.add(&example_button("Progress", range_pages::PROGRESS, &preview, &code, &picked).with_icon(Icon::BarSegment));
    inputs.add(&example_button("Loaders", range_pages::LOADERS, &preview, &code, &picked).with_icon(Icon::Loader));
    inputs.add(&example_button("Ratings", range_pages::RATINGS, &preview, &code, &picked).with_icon(Icon::Star));
    inputs.add(&example_button("Calendar", dates_pages::CALENDARS, &preview, &code, &picked).with_icon(Icon::Calendar));
    inputs.add(&example_button("Date Picker", dates_pages::DATE_PICKERS, &preview, &code, &picked).with_icon(Icon::Calendar));
    inputs.add(&example_button("Time Picker", dates_pages::TIME_PICKERS, &preview, &code, &picked).with_icon(Icon::Input));
    inputs.add(&example_button("Color Picker", COLOR_PICKERS, &preview, &code, &picked).with_icon(Icon::Input));
    inputs.add(&example_button("Text Area", text_pages::TEXT_AREAS, &preview, &code, &picked).with_icon(Icon::Text));
    inputs.add(&example_button("Code Colors", text_pages::CODE_COLORS, &preview, &code, &picked).with_icon(Icon::Code));
    inputs.add(&example_button("Lists", list_pages::LIST_PAGES, &preview, &code, &picked).with_icon(Icon::List));
    inputs.add(&example_button("Trees", list_pages::TREE_PAGES, &preview, &code, &picked).with_icon(Icon::Folder));
    inputs.add(&example_button("Tables", TABLES, &preview, &code, &picked).with_icon(Icon::Table));
    inputs.add(&example_button("Data Grid", table_pages::DATA_GRID, &preview, &code, &picked).with_icon(Icon::Table));
    menu.add_section("Inputs", &inputs);
    menu.set_icon(&inputs, Some(Icon::Input));
    let overlays = Stack::vertical().content_width(Sizing::Fill);
    overlays.add(&example_button("Tooltips", overlay_pages::TOOLTIPS, &preview, &code, &picked).with_icon(Icon::Tooltip));
    overlays.add(&example_button("Menus", overlay_pages::MENUS, &preview, &code, &picked).with_icon(Icon::Menu));
    overlays.add(&example_button("Dialogs", overlay_pages::DIALOGS, &preview, &code, &picked).with_icon(Icon::Dialog));
    overlays.add(&example_button("Toasts", overlay_pages::TOASTS, &preview, &code, &picked).with_icon(Icon::Bell));
    overlays.add(&example_button("Popovers", overlay_pages::POPOVERS, &preview, &code, &picked).with_icon(Icon::Layers));
    overlays.add(&example_button("Drawers", overlay_pages::DRAWERS, &preview, &code, &picked).with_icon(Icon::Layout));
    menu.add_section("Overlays", &overlays);
    menu.set_icon(&overlays, Some(Icon::Layers));
    let charts = Stack::vertical().content_width(Sizing::Fill);
    for &(name, icon, variants) in CHART_PAGES {
        charts.add(&example_button(name, variants, &preview, &code, &picked).with_icon(icon));
    }
    menu.add_section("Charts", &charts);
    menu.set_icon(&charts, Some(Icon::Chart));
    let windows = Stack::vertical().content_width(Sizing::Fill);
    windows.add(&example_button("New Window", &[("", new_window)], &preview, &code, &picked).with_icon(Icon::Plus));
    windows.add(&example_button("Custom Title Bar", &[("", custom_title_bar)], &preview, &code, &picked).with_icon(Icon::Window));
    windows.add(&example_button("No Decorations", &[("", no_decorations)], &preview, &code, &picked).with_icon(Icon::Frame));
    windows.add(&example_button("Power Window", POWER_WINDOWS, &preview, &code, &picked).with_icon(Icon::Layout));
    menu.add_section("Windows", &windows);
    menu.set_icon(&windows, Some(Icon::Window));
    let apps = Stack::vertical().content_width(Sizing::Fill);
    // Full apps open in windows of their own: no preview, no code.
    let calculator = Button::new("Calculator").content_align(Align::Start).with_icon(Icon::Hash);
    calculator.on_click(|_| apps_pages::open_calculator());
    apps.add(&calculator);
    menu.add_section("Full Apps", &apps);
    menu.set_icon(&apps, Some(Icon::Star));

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
    // `general "Live Chart"` opens that example right away.
    if let Some(name) = std::env::args().nth(1) {
        match picked.borrow().iter().find(|b| b.text().eq_ignore_ascii_case(&name)) {
            Some(button) => button.click(),
            None => eprintln!("no example called {name:?}"),
        }
    }
    window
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

thread_local! {
    /// Timers of the example on screen, stopped when another is picked.
    static PAGE_TIMERS: std::cell::RefCell<Vec<Timer>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keep `timer` running only while its example is shown.
fn page_timer(timer: Timer) {
    PAGE_TIMERS.with(|t| t.borrow_mut().push(timer));
}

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
    let button = Button::new(name).toggle(true).content_align(Align::Start);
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
        PAGE_TIMERS.with(|t| t.borrow_mut().drain(..).for_each(|t| t.stop()));
        if let [(_, build)] = variants {
            // The example scrolls when it is taller than the preview.
            let (host, panel) = (Panel::new().surface(), Panel::new());
            let text = code_area();
            text.set_text(build(&panel));
            host.add(&ScrollView::new(&panel));
            preview.add(&host);
            code.add(&text);
            return;
        }
        let (preview_tabs, code_tabs) = (TabPanel::new(), TabPanel::new());
        for (title, build) in variants {
            let panel = Panel::new();
            let text = code_area();
            text.set_text(build(&panel));
            preview_tabs.add_tab(*title, &ScrollView::new(&panel));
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

fn accordion_drag(panel: &Panel) -> &'static str {
    let row = Stack::horizontal().spacing(16.0);
    let (todo, done) = (
        Accordion::new().width(Sizing::Fixed(200.0)).drag_group("tasks"),
        Accordion::new().width(Sizing::Fixed(200.0)).drag_group("tasks"),
    );
    for task in ["Write docs", "Fix layout", "Add tests"] {
        todo.add_button(&Button::new(task));
    }
    done.add_section("Release notes", &Label::new("Drag me back, too."));
    done.add_button(&Button::new("Set up CI"));
    let status = Label::new("Drag items by their header.");
    for list in [&todo, &done] {
        let status = status.clone();
        list.on_drop(move |list, _| status.set_text(format!("Dropped: {} items there now", list.count())));
    }
    row.add(&todo);
    row.add(&done);
    let list = Stack::vertical().spacing(8.0);
    list.add(&status);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Accordions with the same drag group swap items; dragging within
// one reorders it.
let todo = Accordion::new().width(Sizing::Fixed(200.0)).drag_group("tasks");
let done = Accordion::new().width(Sizing::Fixed(200.0)).drag_group("tasks");
for task in ["Write docs", "Fix layout", "Add tests"] {
    todo.add_button(&Button::new(task));
}
done.add_section("Release notes", &Label::new("Drag me back, too."));
done.add_button(&Button::new("Set up CI"));
let status = Label::new("Drag items by their header.");
for list in [&todo, &done] {
    let status = status.clone();
    list.on_drop(move |list, _| status.set_text(format!("Dropped: {} items there now", list.count())));
}
let row = Stack::horizontal().spacing(16.0);
row.add(&todo);
row.add(&done);
let list = Stack::vertical().spacing(8.0);
list.add(&status);
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
}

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

fn tooltips(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(12.0);

    // Plain text; `\n` starts a new line.
    let row = Stack::horizontal();
    let save = Button::new("Save");
    Tooltip::attach(&save, "Save the file (Ctrl+S)");
    let info = Button::new("").with_icon(Icon::Info);
    Tooltip::attach(&info, "Tooltips can span\nseveral lines");
    row.add(&save);
    row.add(&info);
    list.add(&row);

    // Any widget can be the tooltip: an alert as a warning...
    let row = Stack::horizontal();
    let delete = Button::new("Delete project");
    Tooltip::attach_widget(
        &delete,
        &Alert::new("This removes every file in the project. It cannot be undone.")
            .title("Careful")
            .kind(AlertKind::Error),
    );
    row.add(&delete);

    // ...a status card built from labels, a progress bar and a badge...
    let build = Button::new("Build #412");
    let card = Stack::vertical().spacing(6.0).content_width(Sizing::Fill);
    let head = Stack::horizontal();
    head.add(&Label::new("Building release"));
    head.add(&Badge::new("Running").kind(BadgeKind::Accent).subtle(true));
    card.add(&head);
    card.add(&ProgressBar::new().value(0.64).width(220.0));
    card.add(&Label::new("64%  ·  about 2 min left").size(12.0));
    Tooltip::attach_widget(&build, &card);
    row.add(&build);

    // ...or a profile preview with a picture and a rating.
    let ada = Label::new("@ada");
    let profile = Stack::horizontal().spacing(10.0);
    profile.add(&portrait(0x3A3F4B, 0xC9CED8).width(Sizing::Fixed(48.0)).circle());
    let about = Stack::vertical().spacing(2.0);
    about.add(&Label::new("Ada Lovelace"));
    about.add(&Label::new("Analyst, first programmer").size(12.0));
    about.add(&Rating::new().value(4.5).half(true).read_only(true).star_size(14.0));
    profile.add(&about);
    Tooltip::attach_widget(&ada, &profile);
    row.add(&ada);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(12.0);

// Plain text; `\n` starts a new line.
let row = Stack::horizontal();
let save = Button::new("Save");
Tooltip::attach(&save, "Save the file (Ctrl+S)");
let info = Button::new("").with_icon(Icon::Info);
Tooltip::attach(&info, "Tooltips can span\nseveral lines");
row.add(&save);
row.add(&info);
list.add(&row);

// Any widget can be the tooltip: an alert as a warning...
let row = Stack::horizontal();
let delete = Button::new("Delete project");
Tooltip::attach_widget(
    &delete,
    &Alert::new("This removes every file in the project. It cannot be undone.")
        .title("Careful")
        .kind(AlertKind::Error),
);
row.add(&delete);

// ...a status card built from labels, a progress bar and a badge...
let build = Button::new("Build #412");
let card = Stack::vertical().spacing(6.0).content_width(Sizing::Fill);
let head = Stack::horizontal();
head.add(&Label::new("Building release"));
head.add(&Badge::new("Running").kind(BadgeKind::Accent).subtle(true));
card.add(&head);
card.add(&ProgressBar::new().value(0.64).width(220.0));
card.add(&Label::new("64%  ·  about 2 min left").size(12.0));
Tooltip::attach_widget(&build, &card);
row.add(&build);

// ...or a profile preview with a picture and a rating.
let ada = Label::new("@ada");
let profile = Stack::horizontal().spacing(10.0);
profile.add(&portrait(0x3A3F4B, 0xC9CED8).width(Sizing::Fixed(48.0)).circle());
let about = Stack::vertical().spacing(2.0);
about.add(&Label::new("Ada Lovelace"));
about.add(&Label::new("Analyst, first programmer").size(12.0));
about.add(&Rating::new().value(4.5).half(true).read_only(true).star_size(14.0));
profile.add(&about);
Tooltip::attach_widget(&ada, &profile);
row.add(&ada);
list.add(&row);
panel.add_at(&list, 16.0, 16.0);"#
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
    let list = Stack::vertical();
    let positions = [
        ToastPosition::TopLeft,
        ToastPosition::TopCenter,
        ToastPosition::TopRight,
        ToastPosition::BottomLeft,
        ToastPosition::BottomCenter,
        ToastPosition::BottomRight,
    ];
    let position = ComboBox::new([
        "Top left", "Top center", "Top right", "Bottom left", "Bottom center", "Bottom right",
    ])
    .selected(5);
    let scale = Slider::new(0.5, 2.0).step(0.25).value(1.0);
    let row = Stack::horizontal();
    for (name, kind) in [
        ("Info", ToastKind::Info),
        ("Success", ToastKind::Success),
        ("Warning", ToastKind::Warning),
        ("Error", ToastKind::Error),
    ] {
        let button = Button::new(name);
        let (position, scale) = (position.clone(), scale.clone());
        button.on_click(move |b| {
            let at = positions[position.selected_index().unwrap_or(5)];
            Toast::new(format!("{name} toast"))
                .kind(kind)
                .position(at)
                .scale(scale.get() as f32)
                .show(&b.window());
        });
        row.add(&button);
    }
    list.add(&row);
    list.add(&position);
    list.add(&scale);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let positions = [
    ToastPosition::TopLeft,
    ToastPosition::TopCenter,
    ToastPosition::TopRight,
    ToastPosition::BottomLeft,
    ToastPosition::BottomCenter,
    ToastPosition::BottomRight,
];
let position = ComboBox::new([
    "Top left", "Top center", "Top right", "Bottom left", "Bottom center", "Bottom right",
])
.selected(5);
let scale = Slider::new(0.5, 2.0).step(0.25).value(1.0);
let row = Stack::horizontal();
for (name, kind) in [
    ("Info", ToastKind::Info),
    ("Success", ToastKind::Success),
    ("Warning", ToastKind::Warning),
    ("Error", ToastKind::Error),
] {
    let button = Button::new(name);
    let (position, scale) = (position.clone(), scale.clone());
    button.on_click(move |b| {
        let at = positions[position.selected_index().unwrap_or(5)];
        Toast::new(format!("{name} toast"))
            .kind(kind)
            .position(at)
            .scale(scale.get() as f32)
            .show(&b.window());
    });
    row.add(&button);
}
list.add(&row);
list.add(&position);
list.add(&scale);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_basic(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let picked = Label::new("Pick a day");
    let calendar = Calendar::new().selected(Date::today());
    let p = picked.clone();
    calendar.on_change(move |_, date| p.set_text(format!("Picked {date} ({:?})", date.weekday())));
    list.add(&calendar);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let picked = Label::new("Pick a day");
let calendar = Calendar::new().selected(Date::today());
let p = picked.clone();
calendar.on_change(move |_, date| p.set_text(format!("Picked {date} ({:?})", date.weekday())));
list.add(&calendar);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_range(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let picked = Label::new("Click a first and a last day");
    let calendar = Calendar::new().pick_range();
    let p = picked.clone();
    calendar.on_range_change(move |_, from, to| {
        let nights = to.days() - from.days();
        p.set_text(format!("{from} to {to} ({nights} nights)"));
    });
    list.add(&calendar);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let picked = Label::new("Click a first and a last day");
let calendar = Calendar::new().pick_range();
let p = picked.clone();
calendar.on_range_change(move |_, from, to| {
    let nights = to.days() - from.days();
    p.set_text(format!("{from} to {to} ({nights} nights)"));
});
list.add(&calendar);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn calendar_bounds(panel: &Panel) -> &'static str {
    // Only the next 60 days can be picked; weeks start on Sunday.
    let calendar = Calendar::new()
        .first_weekday(Weekday::Sunday)
        .bounds(Date::today(), Date::today().add_days(60));
    panel.add_at(&calendar, 16.0, 16.0);

    r#"// Only the next 60 days can be picked; weeks start on Sunday.
let calendar = Calendar::new()
    .first_weekday(Weekday::Sunday)
    .bounds(Date::today(), Date::today().add_days(60));
panel.add_at(&calendar, 16.0, 16.0);"#
}

fn date_picker(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let formats = ["%Y-%m-%d", "%d.%m.%Y", "%m/%d/%Y", "%a, %b %-d %Y", "%A, %-d %B %Y"];
    let picker = DatePicker::new().selected(Date::today()).width(240.0);
    let format = ComboBox::new(formats).selected(0).width(240.0);
    let p = picker.clone();
    format.on_change(move |combo| p.set_format(combo.selected_text().unwrap_or_default()));
    let picked = Label::new("");
    let l = picked.clone();
    picker.on_change(move |_, date| l.set_text(format!("Picked {date}")));
    list.add(&picker);
    list.add(&format);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let formats = ["%Y-%m-%d", "%d.%m.%Y", "%m/%d/%Y", "%a, %b %-d %Y", "%A, %-d %B %Y"];
let picker = DatePicker::new().selected(Date::today()).width(240.0);
let format = ComboBox::new(formats).selected(0).width(240.0);
let p = picker.clone();
format.on_change(move |combo| p.set_format(combo.selected_text().unwrap_or_default()));
let picked = Label::new("");
let l = picked.clone();
picker.on_change(move |_, date| l.set_text(format!("Picked {date}")));
list.add(&picker);
list.add(&format);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn date_range_picker(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    // Check-in and check-out, from today on.
    let stay = DatePicker::new()
        .pick_range()
        .format("%a, %b %-d")
        .separator(" - ")
        .placeholder("Check-in - check-out")
        .bounds(Date::today(), Date::today().add_days(365));
    let nights = Label::new("");
    let n = nights.clone();
    stay.on_range_change(move |_, from, to| n.set_text(format!("{} nights", to.days() - from.days())));
    list.add(&stay);
    list.add(&nights);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
// Check-in and check-out, from today on.
let stay = DatePicker::new()
    .pick_range()
    .format("%a, %b %-d")
    .separator(" - ")
    .placeholder("Check-in - check-out")
    .bounds(Date::today(), Date::today().add_days(365));
let nights = Label::new("");
let n = nights.clone();
stay.on_range_change(move |_, from, to| n.set_text(format!("{} nights", to.days() - from.days())));
list.add(&stay);
list.add(&nights);
panel.add_at(&list, 16.0, 16.0);"#
}

const COLOR_PICKERS: &[Variant] = &[("Color", color_picker), ("Opacity", color_picker_alpha)];

fn color_picker(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let picker = ColorPicker::new().color(Color::rgb(0x3B82F6));
    let picked = Label::new("");
    let l = picked.clone();
    picker.on_change(move |_, c| l.set_text(format!("Picked {}", ColorPicker::hex(c, false))));
    list.add(&picker);
    list.add(&picked);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let picker = ColorPicker::new().color(Color::rgb(0x3B82F6));
let picked = Label::new("");
let l = picked.clone();
picker.on_change(move |_, c| l.set_text(format!("Picked {}", ColorPicker::hex(c, false))));
list.add(&picker);
list.add(&picked);
panel.add_at(&list, 16.0, 16.0);"#
}

fn color_picker_alpha(panel: &Panel) -> &'static str {
    // An opacity bar, and our own presets.
    let picker = ColorPicker::new()
        .alpha()
        .color(Color::rgba(0x8B5CF6, 0xC0))
        .swatches([0x0F172A, 0x334155, 0x64748B, 0xCBD5E1, 0xF8FAFC].map(Color::rgb));
    panel.add_at(&picker, 16.0, 16.0);

    r#"// An opacity bar, and our own presets.
let picker = ColorPicker::new()
    .alpha()
    .color(Color::rgba(0x8B5CF6, 0xC0))
    .swatches([0x0F172A, 0x334155, 0x64748B, 0xCBD5E1, 0xF8FAFC].map(Color::rgb));
panel.add_at(&picker, 16.0, 16.0);"#
}

const TABLES: &[Variant] = &[
    ("Basic", table_basic),
    ("Sorting", table_sorting),
    ("Selection", table_selection),
    ("Editing", table_editing),
    ("Live Data", table_live),
    ("Columns", table_columns),
    ("Look", table_look),
    ("Cells", table_cells),
    ("Filter & Group", table_filter_group),
    ("Tree", table_tree),
    ("Million Rows", table_million),
];

fn table_basic(panel: &Panel) -> &'static str {
    let table = Table::new(["Name", "Kind", "Size"])
        .rows([["main.rs", "Rust", "12"], ["lib.rs", "Rust", "3"], ["README.md", "Markdown", "8"], ["Cargo.toml", "TOML", "1"]])
        .column_width(0, 140.0)
        .width(Sizing::Fixed(340.0))
        .height(Sizing::Fixed(200.0));
    panel.add_at(&table, 16.0, 16.0);

    r#"let table = Table::new(["Name", "Kind", "Size"])
    .rows([["main.rs", "Rust", "12"], ["lib.rs", "Rust", "3"], ["README.md", "Markdown", "8"], ["Cargo.toml", "TOML", "1"]])
    .column_width(0, 140.0)
    .width(Sizing::Fixed(340.0))
    .height(Sizing::Fixed(200.0));
panel.add_at(&table, 16.0, 16.0);"#
}

fn table_sorting(panel: &Panel) -> &'static str {
    // Click a header to sort; numbers sort as numbers. Starts sorted by
    // population, largest first.
    let list = Stack::vertical();
    let table = Table::new(["City", "Country", "Population (k)"])
        .rows([
            ["Tokyo", "Japan", "37400"],
            ["Delhi", "India", "31200"],
            ["Belgrade", "Serbia", "1690"],
            ["Lagos", "Nigeria", "15400"],
            ["Reykjavik", "Iceland", "135"],
            ["São Paulo", "Brazil", "22400"],
        ])
        .width(Sizing::Fixed(380.0))
        .height(Sizing::Fixed(220.0));
    table.sort_by(2, SortOrder::Descending);
    let fixed = Table::new(["Step", "Note"])
        .rows([["1", "Headers here don't sort"], ["2", "Rows stay as added"]])
        .sortable(false)
        .width(Sizing::Fixed(380.0))
        .height(Sizing::Fixed(100.0));
    list.add(&table);
    list.add(&fixed);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Click a header to sort; numbers sort as numbers. Starts sorted by
// population, largest first.
let list = Stack::vertical();
let table = Table::new(["City", "Country", "Population (k)"])
    .rows([
        ["Tokyo", "Japan", "37400"],
        ["Delhi", "India", "31200"],
        ["Belgrade", "Serbia", "1690"],
        ["Lagos", "Nigeria", "15400"],
        ["Reykjavik", "Iceland", "135"],
        ["São Paulo", "Brazil", "22400"],
    ])
    .width(Sizing::Fixed(380.0))
    .height(Sizing::Fixed(220.0));
table.sort_by(2, SortOrder::Descending);
let fixed = Table::new(["Step", "Note"])
    .rows([["1", "Headers here don't sort"], ["2", "Rows stay as added"]])
    .sortable(false)
    .width(Sizing::Fixed(380.0))
    .height(Sizing::Fixed(100.0));
list.add(&table);
list.add(&fixed);
panel.add_at(&list, 16.0, 16.0);"#
}

fn table_editing(panel: &Panel) -> &'static str {
    // Double-click, Enter or type to edit; Tab moves to the next cell,
    // Escape cancels. Item and Total are locked; numbers are checked.
    let list = Stack::vertical();
    let status = Label::new("Edit a quantity or price");
    let table = Table::new(["Item", "Qty", "Price", "Total"])
        .rows([
            ["Apples", "4", "0.50", "2.00"],
            ["Bread", "1", "2.20", "2.20"],
            ["Cheese", "2", "3.75", "7.50"],
            ["Milk", "3", "1.10", "3.30"],
        ])
        .editable(true)
        .column_editable(0, false)
        .column_editable(3, false)
        .width(Sizing::Fixed(340.0))
        .height(Sizing::Fixed(180.0));
    let s = status.clone();
    table.on_edit(move |t, row, col, text| {
        let Ok(value) = text.trim().parse::<f64>() else {
            s.set_text(format!("\"{text}\" is not a number"));
            return false;
        };
        let other = |c| t.cell(row, c).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let (qty, price) = if col == 1 { (value, other(2)) } else { (other(1), value) };
        t.set_cell(row, 3, format!("{:.2}", qty * price));
        s.set_text(format!("{} updated", t.cell(row, 0).unwrap_or_default()));
        true
    });
    list.add(&table);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Double-click, Enter or type to edit; Tab moves to the next cell,
// Escape cancels. Item and Total are locked; numbers are checked.
let list = Stack::vertical();
let status = Label::new("Edit a quantity or price");
let table = Table::new(["Item", "Qty", "Price", "Total"])
    .rows([
        ["Apples", "4", "0.50", "2.00"],
        ["Bread", "1", "2.20", "2.20"],
        ["Cheese", "2", "3.75", "7.50"],
        ["Milk", "3", "1.10", "3.30"],
    ])
    .editable(true)
    .column_editable(0, false)
    .column_editable(3, false)
    .width(Sizing::Fixed(340.0))
    .height(Sizing::Fixed(180.0));
let s = status.clone();
table.on_edit(move |t, row, col, text| {
    let Ok(value) = text.trim().parse::<f64>() else {
        s.set_text(format!("\"{text}\" is not a number"));
        return false;
    };
    let other = |c| t.cell(row, c).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let (qty, price) = if col == 1 { (value, other(2)) } else { (other(1), value) };
    t.set_cell(row, 3, format!("{:.2}", qty * price));
    s.set_text(format!("{} updated", t.cell(row, 0).unwrap_or_default()));
    true
});
list.add(&table);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"##
}

fn table_selection(panel: &Panel) -> &'static str {
    // Ctrl+click toggles, Shift+click selects a range; double-click or
    // Enter activates a row.
    let list = Stack::vertical();
    let status = Label::new("Select some rows");
    let table = Table::new(["#", "Task", "Owner"])
        .rows((1..=200).map(|i| [i.to_string(), format!("Task {i}"), ["Ana", "Marko", "Ivan"][i % 3].to_string()]))
        .selection_mode(SelectionMode::Multiple)
        .width(Sizing::Fixed(340.0))
        .height(Sizing::Fixed(240.0));
    let s = status.clone();
    table.on_select(move |t| s.set_text(format!("{} selected", t.selected_rows().len())));
    let s = status.clone();
    table.on_activate(move |t, row| s.set_text(format!("Opened {}", t.cell(row, 1).unwrap_or_default())));
    list.add(&table);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r##"// Ctrl+click toggles, Shift+click selects a range; double-click or
// Enter activates a row.
let list = Stack::vertical();
let status = Label::new("Select some rows");
let table = Table::new(["#", "Task", "Owner"])
    .rows((1..=200).map(|i| [i.to_string(), format!("Task {i}"), ["Ana", "Marko", "Ivan"][i % 3].to_string()]))
    .selection_mode(SelectionMode::Multiple)
    .width(Sizing::Fixed(340.0))
    .height(Sizing::Fixed(240.0));
let s = status.clone();
table.on_select(move |t| s.set_text(format!("{} selected", t.selected_rows().len())));
let s = status.clone();
table.on_activate(move |t, row| s.set_text(format!("Opened {}", t.cell(row, 1).unwrap_or_default())));
list.add(&table);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"##
}

fn table_columns(panel: &Panel) -> &'static str {
    // Right-click the header to hide columns; drag a title to move it;
    // Shift+click titles to sort by several; double-click an edge to fit.
    let table = Table::new(["ID", "Name", "Team", "Score", "Notes"])
        .rows([
            ["1", "Ana", "Red", "92", "Captain"],
            ["2", "Bo", "Blue", "78", ""],
            ["3", "Cy", "Red", "92", "New this season"],
            ["4", "Di", "Blue", "85", ""],
        ])
        .frozen_columns(1)
        .column_align(0, Align::End)
        .column_align(3, Align::End)
        .column_min_width(1, 80.0)
        .column_stretch(4, 1.0)
        .header_group("Player", 1..3)
        .header_group("Result", 3..5)
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(200.0));
    table.set_sort_keys([(3, SortOrder::Descending), (1, SortOrder::Ascending)]);
    panel.add_at(&table, 16.0, 16.0);

    r#"// Right-click the header to hide columns; drag a title to move it;
// Shift+click titles to sort by several; double-click an edge to fit.
let table = Table::new(["ID", "Name", "Team", "Score", "Notes"])
    .rows([
        ["1", "Ana", "Red", "92", "Captain"],
        ["2", "Bo", "Blue", "78", ""],
        ["3", "Cy", "Red", "92", "New this season"],
        ["4", "Di", "Blue", "85", ""],
    ])
    .frozen_columns(1)
    .column_align(0, Align::End)
    .column_align(3, Align::End)
    .column_min_width(1, 80.0)
    .column_stretch(4, 1.0)
    .header_group("Player", 1..3)
    .header_group("Result", 3..5)
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(200.0));
table.set_sort_keys([(3, SortOrder::Descending), (1, SortOrder::Ascending)]);
panel.add_at(&table, 16.0, 16.0);"#
}

fn table_look(panel: &Panel) -> &'static str {
    let table = Table::new(["Item", "Price"])
        .rows((1..=40).map(|i| [format!("Item number {i} with a long name"), format!("{}.99", i * 3)]))
        .striped(true)
        .grid_lines(GridLines::Both)
        .row_numbers(true)
        .row_height(30.0)
        .column_width(0, 150.0)
        .column_align(1, Align::End)
        .footer(|col, values| if col == 1 { Table::sum(col, values) } else { Some("Total".into()) })
        .row_reorder(true)
        .width(Sizing::Fixed(340.0))
        .height(Sizing::Fixed(260.0));
    table.pin_row(0, true); // stays on top while scrolling
    let empty = Table::new(["Nothing"])
        .empty_text("No rows yet")
        .width(Sizing::Fixed(200.0))
        .height(Sizing::Fixed(100.0));
    let row = Stack::horizontal();
    row.add(&table);
    row.add(&empty);
    panel.add_at(&row, 16.0, 16.0);

    r#"let table = Table::new(["Item", "Price"])
    .rows((1..=40).map(|i| [format!("Item number {i} with a long name"), format!("{}.99", i * 3)]))
    .striped(true)
    .grid_lines(GridLines::Both)
    .row_numbers(true)
    .row_height(30.0)
    .column_width(0, 150.0)
    .column_align(1, Align::End)
    .footer(|col, values| if col == 1 { Table::sum(col, values) } else { Some("Total".into()) })
    .row_reorder(true)
    .width(Sizing::Fixed(340.0))
    .height(Sizing::Fixed(260.0));
table.pin_row(0, true); // stays on top while scrolling
let empty = Table::new(["Nothing"])
    .empty_text("No rows yet")
    .width(Sizing::Fixed(200.0))
    .height(Sizing::Fixed(100.0));
let row = Stack::horizontal();
row.add(&table);
row.add(&empty);
panel.add_at(&row, 16.0, 16.0);"#
}

fn table_cells(panel: &Panel) -> &'static str {
    // Click cells, Shift+click for a block, Ctrl+C reports what would be
    // copied. Double-click or type to edit.
    let list = Stack::vertical();
    let status = Label::new("Select some cells, then Ctrl+C");
    let table = Table::new(["Task", "Done", "Progress", "Icon"])
        .rows([
            ["Design", "true", "100", "check"],
            ["Build", "false", "60", "code"],
            ["Test", "false", "15", "info"],
        ])
        .selection_unit(SelectionUnit::Cell)
        .editable(true)
        .column_kind(1, CellKind::Check)
        .column_kind(2, CellKind::Progress)
        .column_kind(3, CellKind::Icon)
        .cell_style(|_, col, text| {
            (col == 2 && text.parse::<f64>().is_ok_and(|v| v < 20.0))
                .then(|| CellStyle::new().background(Color::rgb(0x782828)).bold(true))
        })
        .width(Sizing::Fixed(380.0))
        .height(Sizing::Fixed(150.0));
    let s = status.clone();
    table.on_copy(move |_, text| s.set_text(format!("Copied: {}", text.replace('\n', " / "))));
    list.add(&table);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Click cells, Shift+click for a block, Ctrl+C reports what would be
// copied. Double-click or type to edit.
let list = Stack::vertical();
let status = Label::new("Select some cells, then Ctrl+C");
let table = Table::new(["Task", "Done", "Progress", "Icon"])
    .rows([
        ["Design", "true", "100", "check"],
        ["Build", "false", "60", "code"],
        ["Test", "false", "15", "info"],
    ])
    .selection_unit(SelectionUnit::Cell)
    .editable(true)
    .column_kind(1, CellKind::Check)
    .column_kind(2, CellKind::Progress)
    .column_kind(3, CellKind::Icon)
    .cell_style(|_, col, text| {
        (col == 2 && text.parse::<f64>().is_ok_and(|v| v < 20.0))
            .then(|| CellStyle::new().background(Color::rgb(0x782828)).bold(true))
    })
    .width(Sizing::Fixed(380.0))
    .height(Sizing::Fixed(150.0));
let s = status.clone();
table.on_copy(move |_, text| s.set_text(format!("Copied: {}", text.replace('\n', " / "))));
list.add(&table);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"#
}

fn table_filter_group(panel: &Panel) -> &'static str {
    // Type in the filter fields under the header; click a group to fold it.
    let table = Table::new(["Name", "Team", "Joined", "Score"])
        .rows([
            ["Ana", "Red", "2023-04-01", "92"],
            ["Bo", "Blue", "2022-11-15", "78"],
            ["Cy", "Red", "2024-01-20", "64"],
            ["Di", "Blue", "2021-06-30", "85"],
            ["Eve", "Green", "2023-09-09", "71"],
        ])
        .column_type(2, ColumnType::Date)
        .column_type(3, ColumnType::Number)
        .filter_row(true)
        .group_by(Some(1))
        .width(Sizing::Fixed(420.0))
        .height(Sizing::Fixed(260.0));
    table.group_summary(|_, rows| format!("{} players", rows.len()));
    panel.add_at(&table, 16.0, 16.0);

    r#"// Type in the filter fields under the header; click a group to fold it.
let table = Table::new(["Name", "Team", "Joined", "Score"])
    .rows([
        ["Ana", "Red", "2023-04-01", "92"],
        ["Bo", "Blue", "2022-11-15", "78"],
        ["Cy", "Red", "2024-01-20", "64"],
        ["Di", "Blue", "2021-06-30", "85"],
        ["Eve", "Green", "2023-09-09", "71"],
    ])
    .column_type(2, ColumnType::Date)
    .column_type(3, ColumnType::Number)
    .filter_row(true)
    .group_by(Some(1))
    .width(Sizing::Fixed(420.0))
    .height(Sizing::Fixed(260.0));
table.group_summary(|_, rows| format!("{} players", rows.len()));
panel.add_at(&table, 16.0, 16.0);"#
}

fn table_tree(panel: &Panel) -> &'static str {
    // Arrows open and close rows; the chevron on "notes.txt" shows details.
    let table = Table::new(["Name", "Size"])
        .rows([["src", ""], ["main.rs", "12 KB"], ["ui", ""], ["table.rs", "40 KB"], ["notes.txt", "1 KB"]])
        .width(Sizing::Fixed(300.0))
        .height(Sizing::Fixed(220.0));
    table.set_row_parent(1, Some(0));
    table.set_row_parent(2, Some(0));
    table.set_row_parent(3, Some(2));
    table.set_row_expanded(0, true);
    table.row_details(|row| (row == 4).then(|| "Plain text file.\nLast changed yesterday.".to_string()));
    panel.add_at(&table, 16.0, 16.0);

    r#"// Arrows open and close rows; the chevron on "notes.txt" shows details.
let table = Table::new(["Name", "Size"])
    .rows([["src", ""], ["main.rs", "12 KB"], ["ui", ""], ["table.rs", "40 KB"], ["notes.txt", "1 KB"]])
    .width(Sizing::Fixed(300.0))
    .height(Sizing::Fixed(220.0));
table.set_row_parent(1, Some(0));
table.set_row_parent(2, Some(0));
table.set_row_parent(3, Some(2));
table.set_row_expanded(0, true);
table.row_details(|row| (row == 4).then(|| "Plain text file.\nLast changed yesterday.".to_string()));
panel.add_at(&table, 16.0, 16.0);"#
}

fn table_million(panel: &Panel) -> &'static str {
    // Rows come from a source on demand: only the visible ones are asked for.
    struct Squares;
    impl TableSource for Squares {
        fn row_count(&self) -> usize {
            1_000_000
        }
        fn cell(&self, row: usize, col: usize) -> String {
            match col {
                0 => row.to_string(),
                _ => (row as u64 * row as u64).to_string(),
            }
        }
    }
    let list = Stack::vertical();
    let page = Label::new("Page 1");
    let table = Table::with_source(["n", "n²"], Squares)
        .page_size(Some(100_000))
        .column_align(1, Align::End)
        .width(Sizing::Fixed(300.0))
        .height(Sizing::Fixed(220.0));
    let p = page.clone();
    table.on_page_change(move |t, n| p.set_text(format!("Page {} of {}", n + 1, t.page_count())));
    let buttons = Stack::horizontal();
    let prev = Button::new("Previous");
    let t = table.clone();
    prev.on_click(move |_| t.set_page(t.page().saturating_sub(1)));
    let next = Button::new("Next");
    let t = table.clone();
    next.on_click(move |_| t.set_page(t.page() + 1));
    buttons.add(&prev);
    buttons.add(&next);
    buttons.add(&page);
    list.add(&buttons);
    list.add(&table);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Rows come from a source on demand: only the visible ones are asked for.
struct Squares;
impl TableSource for Squares {
    fn row_count(&self) -> usize {
        1_000_000
    }
    fn cell(&self, row: usize, col: usize) -> String {
        match col {
            0 => row.to_string(),
            _ => (row as u64 * row as u64).to_string(),
        }
    }
}
let list = Stack::vertical();
let page = Label::new("Page 1");
let table = Table::with_source(["n", "n²"], Squares)
    .page_size(Some(100_000))
    .column_align(1, Align::End)
    .width(Sizing::Fixed(300.0))
    .height(Sizing::Fixed(220.0));
let p = page.clone();
table.on_page_change(move |t, n| p.set_text(format!("Page {} of {}", n + 1, t.page_count())));
let buttons = Stack::horizontal();
let prev = Button::new("Previous");
let t = table.clone();
prev.on_click(move |_| t.set_page(t.page().saturating_sub(1)));
let next = Button::new("Next");
let t = table.clone();
next.on_click(move |_| t.set_page(t.page() + 1));
buttons.add(&prev);
buttons.add(&next);
buttons.add(&page);
list.add(&buttons);
list.add(&table);
panel.add_at(&list, 16.0, 16.0);"#
}

fn table_live(panel: &Panel) -> &'static str {
    // Rows added later are sorted into place if the table is sorted.
    let list = Stack::vertical();
    let table = Table::new(["Event", "Value"])
        .width(Sizing::Fixed(300.0))
        .height(Sizing::Fixed(220.0));
    let buttons = Stack::horizontal();
    let add = Button::new("Add row");
    let t = table.clone();
    add.on_click(move |_| {
        let n = t.row_count() + 1;
        t.add_row([format!("Event {n}"), ((n * 37) % 100).to_string()]);
    });
    let clear = Button::new("Clear");
    let t = table.clone();
    clear.on_click(move |_| t.set_rows(Vec::<[String; 2]>::new()));
    buttons.add(&add);
    buttons.add(&clear);
    list.add(&buttons);
    list.add(&table);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Rows added later are sorted into place if the table is sorted.
let list = Stack::vertical();
let table = Table::new(["Event", "Value"])
    .width(Sizing::Fixed(300.0))
    .height(Sizing::Fixed(220.0));
let buttons = Stack::horizontal();
let add = Button::new("Add row");
let t = table.clone();
add.on_click(move |_| {
    let n = t.row_count() + 1;
    t.add_row([format!("Event {n}"), ((n * 37) % 100).to_string()]);
});
let clear = Button::new("Clear");
let t = table.clone();
clear.on_click(move |_| t.set_rows(Vec::<[String; 2]>::new()));
buttons.add(&add);
buttons.add(&clear);
list.add(&buttons);
list.add(&table);
panel.add_at(&list, 16.0, 16.0);"#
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

const POWER_WINDOWS: &[Variant] = &[
    ("Accordion menu", power_window_accordion),
    ("Modular", power_window_modular),
];

fn power_window_accordion(panel: &Panel) -> &'static str {
    let open = Button::new("Open window");
    open.on_click(|_| {
        let window = PowerWindow::new("Power window").size(900.0, 560.0);
        let pages = Workspace::new(&window); // content: see below
        window.add_left_button(&pages.button(DASHBOARD));
        window.add_left_button(&pages.button(FILES));
        window.add_left_button(&pages.button(SETTINGS));
        pages.open(DASHBOARD);
        show(window.window());
    });
    panel.add_at(&open, 16.0, 16.0);

    concat!(
        r#"let open = Button::new("Open window");
open.on_click(|_| {
    // MenuKind::Accordion is the default.
    let window = PowerWindow::new("Power window").size(900.0, 560.0);
    let pages = Workspace::new(&window); // content: see below
    // The first button docks the menu to the left and shows it.
    window.add_left_button(&pages.button(DASHBOARD));
    window.add_left_button(&pages.button(FILES));
    window.add_left_button(&pages.button(SETTINGS));
    pages.open(DASHBOARD);
    show(window.window());
});
panel.add_at(&open, 16.0, 16.0);

// ======== content ========

"#,
        include_str!("power_pages.rs")
    )
}

fn power_window_modular(panel: &Panel) -> &'static str {
    let open = Button::new("Open window");
    open.on_click(|_| {
        let window = PowerWindow::new("Modular window")
            .size(900.0, 560.0)
            .left_menu(MenuKind::Strip)
            .right_menu(MenuKind::Strip)
            .bottom_menu(MenuKind::Strip);
        for menu in [window.left_accordion(), window.right_accordion(), window.bottom_accordion()] {
            menu.set_drag_group(Some("tools".into()));
        }
        let pages = Workspace::new(&window); // content: see below
        // Page buttons switch the main content...
        window.add_left_button(&pages.button(DASHBOARD));
        window.add_left_button(&pages.button(SETTINGS));
        // ...tool buttons toggle a panel on their side, next to it.
        window.add_left_tool(&tool_button(FILE_TREE), FILE_TREE.2().as_ref());
        window.add_right_tool(&tool_button(ANALYTICS), ANALYTICS.2().as_ref());
        window.add_right_tool(&tool_button(SCHEDULE), SCHEDULE.2().as_ref());
        window.add_bottom_tool(&tool_button(TERMINAL), TERMINAL.2().as_ref());
        window.add_bottom_tool(&tool_button(PROBLEMS), PROBLEMS.2().as_ref());
        pages.open(DASHBOARD);
        show(window.window());
        Toast::new("Tip: the right and bottom buttons (and Files) open tool panels. Drag any strip button to reorder it or move it to another strip; its panel follows.")
            .position(ToastPosition::TopCenter)
            .duration(std::time::Duration::from_secs(10))
            .show(&window.window());
    });
    panel.add_at(&open, 16.0, 16.0);
    panel.add_at(&Label::new("Right and bottom buttons (and Files) toggle tool panels. Drag strip buttons between strips: their panels follow."), 16.0, 56.0);

    concat!(
        r#"let open = Button::new("Open window");
open.on_click(|_| {
    let window = PowerWindow::new("Modular window")
        .size(900.0, 560.0)
        .left_menu(MenuKind::Strip)
        .right_menu(MenuKind::Strip)
        .bottom_menu(MenuKind::Strip);
    // All three menus in one drag group: tools can be dragged between
    // them, or reordered.
    for menu in [window.left_accordion(), window.right_accordion(), window.bottom_accordion()] {
        menu.set_drag_group(Some("tools".into()));
    }
    let pages = Workspace::new(&window); // content: see below
    // Page buttons switch the main content...
    window.add_left_button(&pages.button(DASHBOARD));
    window.add_left_button(&pages.button(SETTINGS));
    // ...tool buttons toggle a panel on their side, next to it.
    window.add_left_tool(&tool_button(FILE_TREE), FILE_TREE.2().as_ref());
    window.add_right_tool(&tool_button(ANALYTICS), ANALYTICS.2().as_ref());
    window.add_right_tool(&tool_button(SCHEDULE), SCHEDULE.2().as_ref());
    window.add_bottom_tool(&tool_button(TERMINAL), TERMINAL.2().as_ref());
    window.add_bottom_tool(&tool_button(PROBLEMS), PROBLEMS.2().as_ref());
    pages.open(DASHBOARD);
    show(window.window());
    Toast::new("Tip: the right and bottom buttons (and Files) open tool panels. Drag any strip button to reorder it or move it to another strip; its panel follows.")
        .position(ToastPosition::TopCenter)
        .duration(std::time::Duration::from_secs(10))
        .show(&window.window());
});
panel.add_at(&open, 16.0, 16.0);
panel.add_at(&Label::new("Right and bottom buttons (and Files) toggle tool panels. Drag strip buttons between strips: their panels follow."), 16.0, 56.0);

// ======== content ========

"#,
        include_str!("power_pages.rs")
    )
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
