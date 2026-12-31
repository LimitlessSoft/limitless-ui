//! A loaded file: its widgets, its handlers, and loading it again.

use std::any::type_name;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use limitless_ui::prelude::*;

use crate::build::{build, Built, Entry, Scope};
use crate::error::{did_you_mean, Error, Fault, Problem};
use crate::event::Event;
use crate::parse::{parse, Node};
use crate::registry::Registry;
use crate::value::Value;

/// How often `watch` looks whether the file changed.
const WATCH: Duration = Duration::from_millis(300);

/// Names the toast that shows what is wrong with a changed file.
const TOAST: &str = "limitless-dsl";

thread_local! {
    /// What `load` and `parse` use; made once.
    static STANDARD: Rc<Registry> = Rc::new(Registry::new());
}

type OnEvent = Rc<RefCell<dyn FnMut(&Ui, &Event)>>;
type OnLoad = Rc<RefCell<dyn FnMut(&Ui)>>;

/// An interface made from a `.lui` file.
///
/// ```
/// use limitless_dsl::Ui;
/// use limitless_ui::prelude::*;
///
/// let ui = Ui::parse(
///     r#"
///     Stack vertical spacing=8 padding=24 {
///         TextBox #name placeholder="Your name"
///         Button "Sign in" variant=Primary on_click=sign_in
///         Label #hello
///     }
///     "#,
/// )?;
/// ui.on("sign_in", |ui| {
///     let name = ui.get::<TextBox>("name")?.text();
///     ui.get::<Label>("hello")?.set_text(format!("Hello {name}"));
///     Ok(())
/// });
/// let window = Window::new("Sign in");
/// window.add(&ui.root());
/// # Ok::<(), limitless_dsl::Error>(())
/// ```
///
/// Cloning gives another handle to the same interface, not a copy. It lives
/// as long as a handle or its `root` does.
#[derive(Clone)]
pub struct Ui(pub(crate) Rc<Inner>);

pub(crate) struct Inner {
    registry: Rc<Registry>,
    file: Option<PathBuf>,
    /// What stays in the window while the widgets in it are replaced.
    host: Rc<Host>,
    source: RefCell<String>,
    built: RefCell<Built>,
    error: RefCell<Option<Error>>,
    handlers: RefCell<HashMap<String, OnEvent>>,
    on_load: RefCell<Vec<OnLoad>>,
    /// While widgets are given their old state, which is no event.
    quiet: Cell<bool>,
    /// Whether missing handlers were reported since the last load.
    reported: Cell<bool>,
    /// When the file was written, and its size, at the last look.
    seen: Cell<Option<(SystemTime, u64)>>,
    watch: RefCell<Option<Timer>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(timer) = self.watch.get_mut() {
            timer.stop();
        }
    }
}

/// What a handler may return: nothing, or a `Result` so that `?` works in it.
/// An error is printed.
pub trait Outcome {
    #[doc(hidden)]
    fn report(self, handler: &str);
}

impl Outcome for () {
    fn report(self, _: &str) {}
}

impl Outcome for Result<(), Box<dyn std::error::Error>> {
    fn report(self, handler: &str) {
        if let Err(error) = self {
            eprintln!("limitless-dsl: handler `{handler}`: {error}");
        }
    }
}

impl Ui {
    /// Read the file at `path`. Files it names, such as images, are looked
    /// for from the folder it is in.
    pub fn load(path: impl AsRef<Path>) -> Result<Ui, Error> {
        Ui::from_file(STANDARD.with(Rc::clone), path.as_ref())
    }

    /// The same, with widgets of your own.
    pub fn load_with(registry: impl Into<Rc<Registry>>, path: impl AsRef<Path>) -> Result<Ui, Error> {
        Ui::from_file(registry.into(), path.as_ref())
    }

    /// Read `source` itself, e.g. from `include_str!("login.lui")`.
    pub fn parse(source: &str) -> Result<Ui, Error> {
        Ui::from_source(STANDARD.with(Rc::clone), source, None, None)
    }

    /// The same, with widgets of your own.
    pub fn parse_with(registry: impl Into<Rc<Registry>>, source: &str) -> Result<Ui, Error> {
        Ui::from_source(registry.into(), source, None, None)
    }

    fn from_file(registry: Rc<Registry>, path: &Path) -> Result<Ui, Error> {
        let seen = stamp(path);
        let source = std::fs::read_to_string(path)
            .map_err(|e| Error::placeless(format!("can't read the file: {e}"), Some(&path.display().to_string())))?;
        Ui::from_source(registry, &source, Some(path.to_path_buf()), seen)
    }

    fn from_source(
        registry: Rc<Registry>,
        source: &str,
        file: Option<PathBuf>,
        seen: Option<(SystemTime, u64)>,
    ) -> Result<Ui, Error> {
        let ui = Ui(Rc::new(Inner {
            registry,
            file,
            host: Rc::default(),
            source: RefCell::default(),
            built: RefCell::default(),
            error: RefCell::default(),
            handlers: RefCell::default(),
            on_load: RefCell::default(),
            quiet: Cell::default(),
            reported: Cell::default(),
            seen: Cell::new(seen),
            watch: RefCell::default(),
        }));
        let built = ui.build(source)?;
        ui.mount(built, source);
        Ok(ui)
    }

    fn file_name(&self) -> Option<String> {
        self.0.file.as_ref().map(|f| f.display().to_string())
    }

    fn build(&self, source: &str) -> Result<Built, Error> {
        let file = self.file_name();
        let folder = self.0.file.as_ref().and_then(|f| f.parent()).map(Path::to_path_buf).unwrap_or_default();
        let scope = Scope { ui: Rc::downgrade(&self.0), folder, id: None, handlers: Vec::new(), menus: HashMap::new() };
        parse(source)
            .map_err(|fault| vec![fault])
            .and_then(|parsed| build(&parsed, &self.0.registry, scope))
            .map_err(|faults| Error::from_faults(faults, source, file.as_deref()))
    }

    /// Show `built` in place of what was there, which is returned.
    fn mount(&self, built: Built, source: &str) -> Built {
        let children = &self.0.host.children;
        children.clear();
        if let Some(root) = built.root.as_ref().and_then(|r| r.widget.as_ref()) {
            children.add(&**root);
        }
        *self.0.source.borrow_mut() = source.to_string();
        *self.0.error.borrow_mut() = None;
        self.0.reported.set(false);
        self.0.built.replace(built)
    }

    /// The widget to put in a window or container. After a reload it shows
    /// the new widgets by itself.
    pub fn root(&self) -> Root {
        Root { host: self.0.host.clone(), ui: self.clone() }
    }

    /// The widget (or `Menu`, `Dialog`, `MenuItem`...) with this id. It is
    /// the real one: everything its Rust type can do works.
    ///
    /// After a reload the ids stand for new widgets, so get them when you
    /// need them, or in `on_load`, rather than keep them.
    pub fn get<T: Clone + 'static>(&self, id: &str) -> Result<T, Error> {
        let built = self.0.built.borrow();
        let file = self.file_name();
        let Some(entry) = built.entries.get(id) else {
            let mut problem = Problem::placeless(format!("nothing has the id `{id}`"), file.as_deref());
            problem.help = did_you_mean(id, built.entries.keys().map(String::as_str));
            return Err(Error::one(problem));
        };
        entry.object.get::<T>().ok_or_else(|| {
            let asked = type_name::<T>().rsplit("::").next().unwrap_or_default();
            let found = &entry.node.name;
            let fault = Fault::new(found.span, format!("`{id}` is a {}, not a {asked}", found.text));
            Error::one(Problem::at(fault, &self.0.source.borrow(), file.as_deref()))
        })
    }

    /// Every id in the file, sorted.
    pub fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.0.built.borrow().entries.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// What to do for `on_click=name` and the like. The function gets this
    /// `Ui`; it may return nothing, or a `Result` so that `?` works in it.
    /// Replaces what was given for the same name. Stays in place when the
    /// file is loaded again.
    pub fn on<R: Outcome>(&self, name: &str, mut f: impl FnMut(&Ui) -> R + 'static) {
        self.on_event(name, move |ui, _| f(ui));
    }

    /// The same, with what happened: which widget it was, and what comes
    /// with it, such as the row that was clicked.
    pub fn on_event<R: Outcome>(&self, name: &str, mut f: impl FnMut(&Ui, &Event) -> R + 'static) {
        let handler = name.to_string();
        let f = move |ui: &Ui, event: &Event| f(ui, event).report(&handler);
        self.0.handlers.borrow_mut().insert(name.to_string(), Rc::new(RefCell::new(f)));
    }

    /// Run `f` now, and again each time the file was loaded again: for what
    /// only Rust can set up, such as the rows of a table from a database.
    pub fn on_load<R: Outcome>(&self, mut f: impl FnMut(&Ui) -> R + 'static) {
        f(self).report("on_load");
        self.0.on_load.borrow_mut().push(Rc::new(RefCell::new(move |ui: &Ui| f(ui).report("on_load"))));
    }

    /// Run what was given for `name`. Does nothing while it is running
    /// already, e.g. because it changed the widget it is called for.
    pub(crate) fn call(&self, name: &str, event: &Event) {
        if self.0.quiet.get() {
            return;
        }
        let handler = self.0.handlers.borrow().get(name).cloned();
        match handler {
            Some(handler) => {
                if let Ok(mut handler) = handler.try_borrow_mut() {
                    handler(self, event);
                }
            }
            None => self.report_missing(),
        }
    }

    /// The handlers the file names that `on` was not called for. They are
    /// also printed when the interface first shows, and after each reload.
    pub fn missing_handlers(&self) -> Vec<Problem> {
        let built = self.0.built.borrow();
        let handlers = self.0.handlers.borrow();
        let used = |name: &str| built.handlers.iter().any(|(n, _)| n == name);
        let unused: Vec<&str> = handlers.keys().map(String::as_str).filter(|n| !used(n)).collect();
        let source = self.0.source.borrow();
        let file = self.file_name();
        let mut missing: Vec<_> = built.handlers.iter().filter(|(name, _)| !handlers.contains_key(name)).collect();
        missing.sort_by_key(|(_, span)| span.start);
        missing
            .into_iter()
            .map(|(name, span)| {
                let fault = Fault::new(*span, format!("the app has no handler `{name}`"))
                    .help(format!("add one with `ui.on(\"{name}\", |ui| ..)`"))
                    .maybe_help(did_you_mean(name, unused.iter().copied()));
                Problem::at(fault, &source, file.as_deref())
            })
            .collect()
    }

    pub(crate) fn report_missing(&self) {
        if !self.0.reported.replace(true) {
            for problem in self.missing_handlers() {
                eprintln!("limitless-dsl: {problem}");
            }
        }
    }

    /// Don't print missing handlers: there is no app.
    pub(crate) fn without_app(&self) {
        self.0.reported.set(true);
    }

    /// The first `Dialog`, `Toast` or the like in the file.
    pub(crate) fn overlay(&self) -> Option<crate::registry::Object> {
        self.0.built.borrow().first.clone()
    }

    pub(crate) fn has_root(&self) -> bool {
        self.0.built.borrow().root.is_some()
    }

    /// Read the file again and show what is in it now. Handlers stay, and so
    /// does what the user did in widgets that keep their id and type: typed
    /// text, checks, selections, scrolling, focus. A property that was
    /// changed in the file wins over it.
    ///
    /// If something is wrong with the file, everything stays as it was.
    ///
    /// Does nothing for an interface that did not come from a file.
    pub fn reload(&self) -> Result<(), Error> {
        let Some(file) = &self.0.file else { return Ok(()) };
        self.0.seen.set(stamp(file));
        let source = std::fs::read_to_string(file)
            .map_err(|e| Error::placeless(format!("can't read the file: {e}"), self.file_name().as_deref()));
        let result = source.and_then(|source| self.replace_source(&source));
        if let Err(error) = &result {
            *self.0.error.borrow_mut() = Some(error.clone());
        }
        result
    }

    /// Show what `source` says in place of the current widgets, as `reload`
    /// does with the file.
    pub fn replace_source(&self, source: &str) -> Result<(), Error> {
        let built = self.build(source)?;
        let focused = self.focused();
        let old = self.mount(built, source);
        let setup: Vec<OnLoad> = self.0.on_load.borrow().clone();
        for f in setup {
            if let Ok(mut f) = f.try_borrow_mut() {
                f(self);
            }
        }
        self.0.quiet.set(true);
        self.keep_state(&old);
        self.0.quiet.set(false);
        let built = self.0.built.borrow();
        if let Some(widget) = focused.and_then(|id| built.entries.get(&id)?.object.widget.clone()) {
            drop(built);
            widget.focus();
        }
        Ok(())
    }

    /// The id of the widget with the keyboard focus.
    fn focused(&self) -> Option<String> {
        let built = self.0.built.borrow();
        let has_focus = |entry: &Entry| entry.object.widget.as_ref().is_some_and(|w| w.has_focus());
        built.entries.iter().find(|(_, entry)| has_focus(entry)).map(|(id, _)| id.clone())
    }

    /// Give the widgets what the user did in those they replace.
    fn keep_state(&self, old: &Built) {
        let built = self.0.built.borrow();
        for (id, entry) in &built.entries {
            let Some(before) = old.entries.get(id).filter(|b| b.node.name.text == entry.node.name.text) else {
                continue;
            };
            let Some(def) = self.0.registry.find(&entry.node.name.text) else { continue };
            // Passwords stay in the one place that wipes them.
            if given(&entry.node, "password").is_some() || given(&before.node, "password").is_some() {
                continue;
            }
            for property in &def.properties {
                let Some(keep) = &property.keep else { continue };
                let unchanged = |name: &str| given(&before.node, name) == given(&entry.node, name);
                if unchanged(property.info.name) && property.with.iter().all(|name| unchanged(name)) {
                    keep(&*before.object.any, &*entry.object.any);
                }
            }
            if let Some(keep) = &def.keep {
                keep(&*before.object.any, &*entry.object.any);
            }
        }
    }

    /// Hot reload, for development: `reload` whenever the file changes. If
    /// something is wrong with it, the old widgets stay and the problem is
    /// shown over them, and printed, until it is fixed.
    ///
    /// Does nothing for an interface that did not come from a file. Needs the
    /// event loop, so call it before `run`, or while it runs.
    pub fn watch(&self) {
        if self.0.file.is_none() || self.0.watch.borrow().is_some() {
            return;
        }
        let ui = Rc::downgrade(&self.0);
        let timer = every(WATCH, move || {
            if let Some(ui) = ui.upgrade() {
                Ui(ui).check_file();
            }
        });
        *self.0.watch.borrow_mut() = Some(timer);
    }

    fn check_file(&self) {
        let Some(now) = self.0.file.as_deref().and_then(stamp) else {
            // Some editors take the file away for a moment while they save.
            return;
        };
        if self.0.seen.get() == Some(now) {
            return;
        }
        let result = self.reload();
        if let Err(error) = &result {
            eprintln!("limitless-dsl: {error}");
        }
        let Some(window) = self.root().find_window() else { return };
        match &result {
            Ok(()) => drop(Toast::dismiss_id(&window, TOAST)),
            Err(error) => {
                let lines: Vec<String> = error.problems.iter().take(3).map(short).collect();
                Toast::new(lines.join("\n\n"))
                    .title("The interface could not be updated")
                    .kind(ToastKind::Error)
                    .persistent(true)
                    .id(TOAST)
                    .show(&window);
            }
        }
    }

    /// What is wrong with the file since it was changed, if anything.
    pub fn error(&self) -> Option<Error> {
        self.0.error.borrow().clone()
    }
}

/// A problem for the toast, whose letters are not all as wide.
fn short(problem: &Problem) -> String {
    let help = problem.help.iter().map(|h| format!("\n{h}")).collect::<String>();
    match problem.line {
        0 => format!("{}{help}", problem.message),
        line => format!("Line {line}: {}{help}", problem.message),
    }
}

/// How `node` gives `property`: nothing, its name alone, or a value.
fn given<'a>(node: &'a Node, property: &str) -> Option<Option<&'a Value>> {
    node.properties.iter().find(|p| p.name.text == property).map(|p| p.value.as_ref())
}

fn stamp(file: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

impl fmt::Debug for Ui {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ui").field("file", &self.0.file).field("ids", &self.ids()).finish()
    }
}

#[derive(Default)]
struct Host {
    base: WidgetBase,
    children: Children,
}

/// The widget `Ui::root` returns: holds what the file describes, and is as
/// big as that.
#[derive(Clone)]
pub struct Root {
    host: Rc<Host>,
    /// Keeps the handlers alive for as long as the widgets are shown.
    ui: Ui,
}

impl Widget for Root {
    fn base(&self) -> &WidgetBase {
        &self.host.base
    }

    fn layout(&self, text: &Text, origin: Point, constraints: Constraints) -> Size {
        // The app had its chance to call `on`.
        self.ui.report_missing();
        let mut size = Size::default();
        self.host.children.for_each(|child| size = child.layout(text, origin, constraints));
        self.host.base.set_rect(Rect::new(origin, size));
        size
    }

    fn paint(&self, canvas: &mut Canvas, input: &Input) {
        self.host.children.paint(canvas, input);
    }

    fn click(&self, press: Point, release: Point, out: &mut Vec<Action>) {
        self.host.children.click(press, release, out);
    }

    fn resizable(&self) -> bool {
        let mut resizable = true;
        self.host.children.for_each(|child| resizable = child.resizable());
        resizable
    }

    fn as_container(&self) -> Option<&dyn Container> {
        Some(self)
    }
}

impl Container for Root {
    fn children(&self) -> &Children {
        &self.host.children
    }
}
