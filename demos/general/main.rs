use limitless_ui::prelude::*;

mod chart_pages;
mod power_pages;
use chart_pages::CHART_PAGES;
use power_pages::*;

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
    labels.add(&example_button("Simple Label", &[("", simple_label)], &preview, &code, &picked).with_icon(Icon::Text));
    labels.add(&example_button("Image", IMAGES, &preview, &code, &picked).with_icon(Icon::Image));
    labels.add(&example_button("Badges", &[("", badges)], &preview, &code, &picked).with_icon(Icon::Bell));
    labels.add(&example_button("Alerts", &[("", alerts)], &preview, &code, &picked).with_icon(Icon::Warning));
    labels.add(&example_button("Code Blocks", &[("", code_blocks)], &preview, &code, &picked).with_icon(Icon::Code));
    menu.add_section("Labels", &labels);
    menu.set_icon(&labels, Some(Icon::Text));
    menu.set_open(&labels, true);
    let containers = Stack::vertical().content_width(Sizing::Fill);
    containers.add(&example_button("Tabs", &[("", tab_panel)], &preview, &code, &picked).with_icon(Icon::Tabs));
    containers.add(&example_button("Accordions", ACCORDIONS, &preview, &code, &picked).with_icon(Icon::Rows));
    containers.add(&example_button("Scroll View", &[("", scroll_view)], &preview, &code, &picked).with_icon(Icon::Scroll));
    containers.add(&example_button("Separators", &[("", separators)], &preview, &code, &picked).with_icon(Icon::Separator));
    menu.add_section("Containers", &containers);
    menu.set_icon(&containers, Some(Icon::Layout));
    let inputs = Stack::vertical().content_width(Sizing::Fill);
    inputs.add(&example_button("Buttons", BUTTONS, &preview, &code, &picked).with_icon(Icon::Button));
    inputs.add(&example_button("Switches", &[("", switches)], &preview, &code, &picked).with_icon(Icon::Toggle));
    inputs.add(&example_button("Choices", &[("", choices)], &preview, &code, &picked).with_icon(Icon::Radio));
    inputs.add(&example_button("Numbers", &[("", numbers)], &preview, &code, &picked).with_icon(Icon::Hash));
    inputs.add(&example_button("Autocomplete", &[("", autocomplete)], &preview, &code, &picked).with_icon(Icon::Text));
    inputs.add(&example_button("Loaders", &[("", loaders)], &preview, &code, &picked).with_icon(Icon::Loader));
    inputs.add(&example_button("Ratings", &[("", ratings)], &preview, &code, &picked).with_icon(Icon::Star));
    inputs.add(&example_button("Calendar", CALENDARS, &preview, &code, &picked).with_icon(Icon::Calendar));
    inputs.add(&example_button("Date Picker", DATE_PICKERS, &preview, &code, &picked).with_icon(Icon::Calendar));
    inputs.add(&example_button("Color Picker", COLOR_PICKERS, &preview, &code, &picked).with_icon(Icon::Input));
    inputs.add(&example_button("Text Area", TEXT_AREAS, &preview, &code, &picked).with_icon(Icon::Text));
    inputs.add(&example_button("Code Colors", CODE_COLORS, &preview, &code, &picked).with_icon(Icon::Code));
    inputs.add(&example_button("Lists", &[("", lists)], &preview, &code, &picked).with_icon(Icon::List));
    inputs.add(&example_button("Tables", TABLES, &preview, &code, &picked).with_icon(Icon::Table));
    menu.add_section("Inputs", &inputs);
    menu.set_icon(&inputs, Some(Icon::Input));
    let overlays = Stack::vertical().content_width(Sizing::Fill);
    overlays.add(&example_button("Tooltips", &[("", tooltips)], &preview, &code, &picked).with_icon(Icon::Tooltip));
    overlays.add(&example_button("Menus", &[("", menus)], &preview, &code, &picked).with_icon(Icon::Menu));
    overlays.add(&example_button("Dialogs", &[("", dialogs)], &preview, &code, &picked).with_icon(Icon::Dialog));
    overlays.add(&example_button("Toasts", &[("", toasts)], &preview, &code, &picked).with_icon(Icon::Bell));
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

fn simple_label(panel: &Panel) -> &'static str {
    let label = Label::new("Hello, world!");
    panel.add(&label);

    r#"let label = Label::new("Hello, world!");
panel.add(&label);"#
}

const IMAGES: &[Variant] = &[
    ("Image", image),
    ("Avatars", avatars),
];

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

/// A 96x96 head-and-shoulders silhouette on `background` (stands in for a photo).
fn portrait(background: u32, figure: u32) -> Image {
    Image::from_fn(96, 96, move |x, y| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let head = (x - 48.0).powi(2) + (y - 38.0).powi(2) < 18.0f32.powi(2);
        let shoulders = (x - 48.0).powi(2) / 34.0f32.powi(2) + (y - 100.0).powi(2) / 38.0f32.powi(2) < 1.0;
        Color::rgb(if head || shoulders { figure } else { background })
    })
    .fit(ImageFit::Cover)
}

fn avatars(panel: &Panel) -> &'static str {
    let list = Stack::vertical();

    // Same picture, different sizes: Cover keeps it filling the circle.
    let sizes = Stack::horizontal();
    for size in [24.0, 32.0, 48.0, 64.0] {
        sizes.add(&portrait(0x2E6BD6, 0xA9C8FF).width(Sizing::Fixed(size)).circle());
    }
    list.add(&sizes);

    // A ring around each, e.g. the panel color to separate overlapping ones.
    let people = Stack::horizontal();
    for (bg, fg) in [(0x8957E5, 0xD9C6FF), (0x2DA44E, 0xB4F0C2), (0xD1612B, 0xFFD2B8)] {
        people.add(&portrait(bg, fg).width(Sizing::Fixed(48.0)).circle().border(3.0, Color::rgb(0xFFFFFF)));
    }
    list.add(&people);

    // Rounded squares, and a "status" badge next to a name.
    let user = Stack::horizontal();
    user.add(&portrait(0x3A3F4B, 0xC9CED8).width(Sizing::Fixed(40.0)).radius(8.0));
    user.add(&Label::new("Ada Lovelace"));
    user.add(&Badge::dot().kind(BadgeKind::Success));
    list.add(&user);
    panel.add_at(&list, 16.0, 16.0);

    r#"// Any picture works; Image::load("ada.png")? for a real one.
fn portrait(background: u32, figure: u32) -> Image {
    Image::from_fn(96, 96, move |x, y| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let head = (x - 48.0).powi(2) + (y - 38.0).powi(2) < 18.0f32.powi(2);
        let shoulders = (x - 48.0).powi(2) / 34.0f32.powi(2) + (y - 100.0).powi(2) / 38.0f32.powi(2) < 1.0;
        Color::rgb(if head || shoulders { figure } else { background })
    })
    .fit(ImageFit::Cover)
}

let list = Stack::vertical();
let sizes = Stack::horizontal();
for size in [24.0, 32.0, 48.0, 64.0] {
    sizes.add(&portrait(0x2E6BD6, 0xA9C8FF).width(Sizing::Fixed(size)).circle());
}
list.add(&sizes);

let people = Stack::horizontal();
for (bg, fg) in [(0x8957E5, 0xD9C6FF), (0x2DA44E, 0xB4F0C2), (0xD1612B, 0xFFD2B8)] {
    people.add(&portrait(bg, fg).width(Sizing::Fixed(48.0)).circle().border(3.0, Color::rgb(0xFFFFFF)));
}
list.add(&people);

let user = Stack::horizontal();
user.add(&portrait(0x3A3F4B, 0xC9CED8).width(Sizing::Fixed(40.0)).radius(8.0));
user.add(&Label::new("Ada Lovelace"));
user.add(&Badge::dot().kind(BadgeKind::Success));
list.add(&user);
panel.add_at(&list, 16.0, 16.0);"#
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

const TEXT_AREAS: &[Variant] = &[
    ("Code editor", text_area_editor),
    ("Notes", text_area_notes),
    ("Read-only log", text_area_log),
];

fn text_area_editor(panel: &Panel) -> &'static str {
    let editor = TextArea::new()
        .syntax(Syntax::rust())
        .line_numbers(true)
        .highlight_current_line(true)
        .auto_close(true)
        .width(560.0)
        .rows(14);
    editor.set_text(
        "fn main() {\n    let names = [\"Ada\", \"Grace\", \"Linus\"];\n    for name in names {\n        greet(name);\n    }\n}\n\nfn greet(name: &str) {\n    println!(\"Hello, {name}!\");\n}\n",
    );
    let status = Label::new("Ln 1, Col 1");
    let s = status.clone();
    editor.on_select(move |e| {
        let (line, col) = e.caret_position();
        let selected = e.selected_text().chars().count();
        let extra = if selected > 0 { format!(" ({selected} selected)") } else { String::new() };
        s.set_text(format!("Ln {line}, Col {col}{extra}"));
    });

    // Toolbar: undo/redo and find.
    let bar = Stack::horizontal().content_align(Align::Center);
    let undo = Button::new("").with_icon(Icon::ChevronLeft);
    let redo = Button::new("").with_icon(Icon::ChevronRight);
    Tooltip::attach(&undo, "Undo (Ctrl+Z)");
    Tooltip::attach(&redo, "Redo (Ctrl+Y)");
    let e = editor.clone();
    undo.on_click(move |_| { e.undo(); });
    let e = editor.clone();
    redo.on_click(move |_| { e.redo(); });
    let find = TextBox::new().placeholder("Find").width(160.0);
    let next = Button::new("Next");
    let (e, f) = (editor.clone(), find.clone());
    next.on_click(move |_| {
        if !e.find_next(&f.text(), false) {
            Toast::new(format!("No \"{}\" found", f.text())).kind(ToastKind::Warning).show(&e.window());
        }
    });
    for w in [&undo as &dyn Widget, &redo, &find, &next, &status] {
        bar.add(w);
    }
    let list = Stack::vertical();
    list.add(&bar);
    list.add(&editor);
    list.add(&Label::new("Try: Ctrl+arrows, Shift+select, Alt+Up/Down, Tab on lines, double/triple click."));
    panel.add_at(&list, 16.0, 16.0);

    r#"let editor = TextArea::new()
    .syntax(Syntax::rust())
    .line_numbers(true)
    .highlight_current_line(true)
    .auto_close(true) // (), [], {}, "" close themselves
    .width(560.0)
    .rows(14);
editor.set_text("fn main() {\n    ...\n}\n");

// Caret position for a status bar.
let status = Label::new("Ln 1, Col 1");
editor.on_select(move |e| {
    let (line, col) = e.caret_position();
    status.set_text(format!("Ln {line}, Col {col}"));
});

// Undo/redo and find from buttons (also Ctrl+Z / Ctrl+Y).
undo.on_click(move |_| { editor.undo(); });
next.on_click(move |_| { editor.find_next(&find.text(), false); });"#
}

fn text_area_notes(panel: &Panel) -> &'static str {
    const MAX: usize = 200;
    let notes = TextArea::new().placeholder("Write a note...").max_length(MAX).width(360.0).rows(6);
    let count = Label::new(format!("0 / {MAX}"));
    let c = count.clone();
    notes.on_change(move |n| c.set_text(format!("{} / {MAX}", n.text().chars().count())));
    let clear = Button::new("Clear");
    let n = notes.clone();
    clear.on_click(move |_| n.clear()); // undoable with Ctrl+Z
    let row = Stack::horizontal().content_align(Align::Center);
    row.add(&count);
    row.add(&clear);
    let list = Stack::vertical();
    list.add(&notes);
    list.add(&row);
    panel.add_at(&list, 16.0, 16.0);

    r#"const MAX: usize = 200;
let notes = TextArea::new()
    .placeholder("Write a note...")
    .max_length(MAX) // typing and pasting stop here
    .width(360.0)
    .rows(6);
let count = Label::new(format!("0 / {MAX}"));
notes.on_change(move |n| count.set_text(format!("{} / {MAX}", n.text().chars().count())));
let clear = Button::new("Clear");
clear.on_click(move |_| notes.clear()); // undoable with Ctrl+Z"#
}

fn text_area_log(panel: &Panel) -> &'static str {
    let log = TextArea::new().read_only(true).line_numbers(true).width(520.0).rows(8);
    log.set_text("[09:00:01] server started on :8080\n[09:00:02] connected to database\n[09:00:05] GET /health 200");
    log.scroll_to_end(); // then `append` keeps the newest line in view
    let add = Button::new("Add line");
    let l = log.clone();
    let n = std::cell::Cell::new(0);
    add.on_click(move |_| {
        n.set(n.get() + 1);
        l.append(&format!("\n[09:01:{:02}] GET /api/items?page={} 200", n.get(), n.get()));
    });
    let list = Stack::vertical();
    list.add(&log);
    list.add(&add);
    list.add(&Label::new("Select and Ctrl+C to copy; it can't be edited."));
    panel.add_at(&list, 16.0, 16.0);

    r#"// Selectable and copyable, but not editable by the user.
let log = TextArea::new().read_only(true).line_numbers(true).width(520.0).rows(8);
log.set_text("[09:00:01] server started on :8080\n...");
add.on_click(move |_| {
    // Keeps the newest line in view while the caret is at the end.
    log.append("\n[09:01:01] GET /api/items 200");
});"#
}

const ACCORDIONS: &[Variant] = &[
    ("Basic", accordion_basic),
    ("One at a time", accordion_single),
    ("Collapsible", accordion_collapsible),
    ("Nested", accordion_nested),
    ("Drag & drop", accordion_drag),
];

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

fn badges(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let solid = Stack::horizontal();
    let subtle = Stack::horizontal();
    for kind in [BadgeKind::Neutral, BadgeKind::Accent, BadgeKind::Success, BadgeKind::Warning, BadgeKind::Error] {
        solid.add(&Badge::new(format!("{kind:?}")).kind(kind));
        subtle.add(&Badge::new(format!("{kind:?}")).kind(kind).subtle(true));
    }
    list.add(&solid);
    list.add(&subtle);

    let counts = Stack::horizontal().content_align(Align::Center);
    let unread = Badge::count(3).kind(BadgeKind::Error);
    let more = Button::new("Add 40");
    let other = unread.clone();
    more.on_click(move |_| other.set_count(other.get_count().unwrap_or(0) + 40));
    counts.add(&Label::new("Inbox"));
    counts.add(&unread);
    counts.add(&more);
    list.add(&counts);

    let status = Stack::horizontal().content_align(Align::Center);
    status.add(&Badge::dot().kind(BadgeKind::Success));
    status.add(&Label::new("Online"));
    status.add(&Badge::new("Custom").color(Color::rgb(0x8957E5)));
    list.add(&status);

    // Badges attached to other widgets sit on their top-right corner.
    let attached = Stack::horizontal().content_align(Align::Center);
    let bell = Button::new("").with_icon(Icon::Bell);
    let alerts = Badge::count(7).kind(BadgeKind::Error);
    alerts.attach(&bell);
    let clear = alerts.clone();
    bell.on_click(move |_| clear.set_count(0));
    let save = Button::new("Save");
    Badge::dot().kind(BadgeKind::Warning).attach(&save);
    let beta = Label::new("Reports");
    Badge::new("Beta").kind(BadgeKind::Accent).attach(&beta);
    attached.add(&bell);
    attached.add(&save);
    attached.add(&beta);
    list.add(&attached);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let solid = Stack::horizontal();
let subtle = Stack::horizontal();
for kind in [BadgeKind::Neutral, BadgeKind::Accent, BadgeKind::Success, BadgeKind::Warning, BadgeKind::Error] {
    solid.add(&Badge::new(format!("{kind:?}")).kind(kind));
    subtle.add(&Badge::new(format!("{kind:?}")).kind(kind).subtle(true));
}
list.add(&solid);
list.add(&subtle);

let counts = Stack::horizontal();
let unread = Badge::count(3).kind(BadgeKind::Error);
let more = Button::new("Add 40");
let other = unread.clone();
more.on_click(move |_| other.set_count(other.get_count().unwrap_or(0) + 40));
counts.add(&Label::new("Inbox"));
counts.add(&unread);
counts.add(&more);
list.add(&counts);

let status = Stack::horizontal();
status.add(&Badge::dot().kind(BadgeKind::Success));
status.add(&Label::new("Online"));
status.add(&Badge::new("Custom").color(Color::rgb(0x8957E5)));
list.add(&status);

// Badges attached to other widgets sit on their top-right corner.
let attached = Stack::horizontal();
let bell = Button::new("").with_icon(Icon::Bell);
let alerts = Badge::count(7).kind(BadgeKind::Error);
alerts.attach(&bell);
let clear = alerts.clone();
bell.on_click(move |_| clear.set_count(0));
let save = Button::new("Save");
Badge::dot().kind(BadgeKind::Warning).attach(&save);
let beta = Label::new("Reports");
Badge::new("Beta").kind(BadgeKind::Accent).attach(&beta);
attached.add(&bell);
attached.add(&save);
attached.add(&beta);
list.add(&attached);
panel.add_at(&list, 16.0, 16.0);"#
}

fn alerts(panel: &Panel) -> &'static str {
    let list = Stack::vertical().width(Sizing::Fixed(420.0)).content_width(Sizing::Fill);
    list.add(&Alert::new("A new version is available."));
    list.add(&Alert::new("Your changes were saved.").kind(AlertKind::Success));
    list.add(
        &Alert::new("Your trial ends in 3 days. Upgrade to keep your projects and settings.")
            .title("Heads up")
            .kind(AlertKind::Warning),
    );
    let error = Alert::new("Could not reach the server. Check your connection and try again.")
        .title("Connection lost")
        .kind(AlertKind::Error)
        .closable(true);
    let again = Button::new("Show again");
    again.set_visible(false);
    let (a, e) = (again.clone(), error.clone());
    error.on_close(move |_| a.set_visible(true));
    again.on_click(move |b| {
        e.set_visible(true);
        b.set_visible(false);
    });
    list.add(&error);
    list.add(&again);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().width(Sizing::Fixed(420.0)).content_width(Sizing::Fill);
list.add(&Alert::new("A new version is available."));
list.add(&Alert::new("Your changes were saved.").kind(AlertKind::Success));
list.add(
    &Alert::new("Your trial ends in 3 days. Upgrade to keep your projects and settings.")
        .title("Heads up")
        .kind(AlertKind::Warning),
);
let error = Alert::new("Could not reach the server. Check your connection and try again.")
    .title("Connection lost")
    .kind(AlertKind::Error)
    .closable(true);
let again = Button::new("Show again");
again.set_visible(false);
let (a, e) = (again.clone(), error.clone());
error.on_close(move |_| a.set_visible(true));
again.on_click(move |b| {
    e.set_visible(true);
    b.set_visible(false);
});
list.add(&error);
list.add(&again);
panel.add_at(&list, 16.0, 16.0);"#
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

fn autocomplete(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let fruit = AutoComplete::new([
        "Apple", "Apricot", "Avocado", "Banana", "Blackberry", "Blueberry", "Cherry", "Coconut",
        "Grape", "Grapefruit", "Kiwi", "Lemon", "Lime", "Mango", "Orange", "Papaya", "Peach",
        "Pear", "Pineapple", "Plum", "Raspberry", "Strawberry", "Watermelon",
    ])
    .placeholder("Type a fruit");
    let status = Label::new("Nothing picked yet");
    let s = status.clone();
    fruit.on_pick(move |_, picked| s.set_text(format!("Picked {picked}")));
    list.add(&fruit);
    list.add(&status);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let fruit = AutoComplete::new([
    "Apple", "Apricot", "Avocado", "Banana", "Blackberry", "Blueberry", "Cherry", "Coconut",
    "Grape", "Grapefruit", "Kiwi", "Lemon", "Lime", "Mango", "Orange", "Papaya", "Peach",
    "Pear", "Pineapple", "Plum", "Raspberry", "Strawberry", "Watermelon",
])
.placeholder("Type a fruit");
let status = Label::new("Nothing picked yet");
let s = status.clone();
fruit.on_pick(move |_, picked| s.set_text(format!("Picked {picked}")));
list.add(&fruit);
list.add(&status);
panel.add_at(&list, 16.0, 16.0);"#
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

fn loaders(panel: &Panel) -> &'static str {
    let list = Stack::vertical().spacing(16.0);
    let row = Stack::horizontal().spacing(24.0);
    for kind in [LoaderKind::Spinner, LoaderKind::Dots, LoaderKind::Bars, LoaderKind::Pulse] {
        row.add(&Loader::new().kind(kind));
    }
    list.add(&row);
    list.add(&Loader::new().size(16.0).label("Loading..."));
    list.add(&Loader::new().kind(LoaderKind::Dots).size(12.0).speed(1.5).color(Color::rgb(0x3FB950)));
    let busy = Loader::new().kind(LoaderKind::Bars).label("Syncing");
    let toggle = Button::new("Stop");
    let b = busy.clone();
    toggle.on_click(move |this| {
        if b.is_running() {
            b.stop();
            this.set_text("Start");
        } else {
            b.start();
            this.set_text("Stop");
        }
    });
    list.add(&busy);
    list.add(&toggle);
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical().spacing(16.0);
let row = Stack::horizontal().spacing(24.0);
for kind in [LoaderKind::Spinner, LoaderKind::Dots, LoaderKind::Bars, LoaderKind::Pulse] {
    row.add(&Loader::new().kind(kind));
}
list.add(&row);
list.add(&Loader::new().size(16.0).label("Loading..."));
list.add(&Loader::new().kind(LoaderKind::Dots).size(12.0).speed(1.5).color(Color::rgb(0x3FB950)));
let busy = Loader::new().kind(LoaderKind::Bars).label("Syncing");
let toggle = Button::new("Stop");
let b = busy.clone();
toggle.on_click(move |this| {
    if b.is_running() {
        b.stop();
        this.set_text("Start");
    } else {
        b.start();
        this.set_text("Stop");
    }
});
list.add(&busy);
list.add(&toggle);
panel.add_at(&list, 16.0, 16.0);"#
}

fn ratings(panel: &Panel) -> &'static str {
    let list = Stack::vertical();
    let rating = Rating::new().half(true).value(3.5);
    let label = Label::new("3.5 of 5");
    let l = label.clone();
    rating.on_change(move |r, v| l.set_text(format!("{v} of {}", r.star_count())));
    list.add(&rating);
    list.add(&label);
    list.add(&Rating::new().count(10).star_size(16.0).value(7.0));
    list.add(&Rating::new().read_only(true).value(3.7).color(Color::rgb(0xF5B428)));
    panel.add_at(&list, 16.0, 16.0);

    r#"let list = Stack::vertical();
let rating = Rating::new().half(true).value(3.5);
let label = Label::new("3.5 of 5");
let l = label.clone();
rating.on_change(move |r, v| l.set_text(format!("{v} of {}", r.star_count())));
list.add(&rating);
list.add(&label);
list.add(&Rating::new().count(10).star_size(16.0).value(7.0));
list.add(&Rating::new().read_only(true).value(3.7).color(Color::rgb(0xF5B428)));
panel.add_at(&list, 16.0, 16.0);"#
}

const CALENDARS: &[Variant] = &[
    ("Basic", calendar_basic),
    ("Range", calendar_range),
    ("Limits", calendar_bounds),
];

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

const DATE_PICKERS: &[Variant] = &[("Date", date_picker), ("Range", date_range_picker)];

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

fn lists(panel: &Panel) -> &'static str {
    let row = Stack::horizontal();
    let items = (1..=1000).map(|i| format!("Item {i}"));
    row.add(&ListView::new(items).selection_mode(SelectionMode::Multiple).width(Sizing::Fixed(160.0)).height(Sizing::Fixed(240.0)));
    let tree = TreeView::new().width(Sizing::Fixed(180.0)).height(Sizing::Fixed(240.0));
    tree.add(TreeItem::new("src").expanded(true).child(TreeItem::new("ui").children(["widget.rs", "theme.rs"])).child("lib.rs"));
    row.add(&tree);
    panel.add_at(&row, 16.0, 16.0);

    r#"let row = Stack::horizontal();
let items = (1..=1000).map(|i| format!("Item {i}"));
row.add(&ListView::new(items).selection_mode(SelectionMode::Multiple).width(Sizing::Fixed(160.0)).height(Sizing::Fixed(240.0)));
let tree = TreeView::new().width(Sizing::Fixed(180.0)).height(Sizing::Fixed(240.0));
tree.add(TreeItem::new("src").expanded(true).child(TreeItem::new("ui").children(["widget.rs", "theme.rs"])).child("lib.rs"));
row.add(&tree);
panel.add_at(&row, 16.0, 16.0);"#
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

fn code_blocks(panel: &Panel) -> &'static str {
    let sample = "use std::collections::HashMap;\n\nfn count_words(text: &str) -> HashMap<&str, usize> {\n    let mut counts = HashMap::new();\n    for word in text.split_whitespace() {\n        *counts.entry(word).or_insert(0) += 1;\n    }\n    counts\n}\n\nfn main() {\n    let counts = count_words(\"the cat and the hat\");\n    println!(\"{counts:?}\");\n}";
    let block = CodeBlock::new(sample)
        .syntax(Syntax::rust())
        .title("words.rs")
        .highlight_lines(&[6])
        .max_rows(9)
        .width(460.0);
    block.on_copy(|_, code| println!("copied {} bytes", code.len()));
    panel.add_at(&block, 16.0, 16.0);

    let plain = CodeBlock::new("$ cargo run --release\n   Compiling words v0.1.0\n    Finished release in 1.2s")
        .line_numbers(false);
    plain.on_copy(|_, code| println!("copied {} bytes", code.len()));
    panel.add_at(&plain, 16.0, 330.0);

    r##"let block = CodeBlock::new(sample)
    .syntax(Syntax::rust())
    .title("words.rs")
    .highlight_lines(&[6])
    .max_rows(9)          // scrolls past 9 lines
    .width(460.0);
block.on_copy(|_, code| println!("copied {} bytes", code.len()));
panel.add_at(&block, 16.0, 16.0);

// No title: the copy button shows over the code on hover.
let plain = CodeBlock::new("$ cargo run --release\n...").line_numbers(false);
plain.on_copy(|_, code| println!("copied {} bytes", code.len()));
panel.add_at(&plain, 16.0, 330.0);"##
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
