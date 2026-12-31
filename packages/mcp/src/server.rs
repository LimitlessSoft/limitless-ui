//! The MCP side: the tools, and what they answer with.

use std::sync::Arc;

use base64::Engine;
use limitless_ui::prelude::Theme;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler};
use serde::Deserialize;

use crate::docs::{Library, GUIDE};

const INSTRUCTIONS: &str = "limitless-ui is a Rust GUI toolkit. Call `guide` before writing code with it, then look up exact names with \
`list_widgets`, `search` and `describe` instead of guessing: it is not like other toolkits. To design an interface, write it as a .lui file, \
look at it with `render_ui`, and correct it until it looks right; then use the file, or write the same in Rust, where the names are the same.";

/// The largest picture `render_ui` makes.
const MOST: u32 = 2000;

#[derive(Clone)]
pub struct Server {
    library: Arc<Library>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct GuideInput {
    /// `rust` (the default): building apps in Rust. `lui`: the format of .lui files.
    #[serde(default)]
    pub topic: Topic,
}

#[derive(Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Topic {
    #[default]
    Rust,
    Lui,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct SearchInput {
    /// One or a few words; all of them have to fit.
    pub query: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct DescribeInput {
    /// A widget, type or function, e.g. `Table`, `Sizing`, `set_theme`.
    pub name: String,
    /// Only methods with this in their name, with all of their documentation.
    #[serde(default)]
    pub method: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct ExampleInput {
    /// The page, e.g. `Buttons`. Leave it out for a list.
    #[serde(default)]
    pub page: Option<String>,
    /// One of the page's variants. Leave it out for all of them.
    #[serde(default)]
    pub variant: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct CheckInput {
    /// The text of the .lui file.
    pub source: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct RenderInput {
    /// The text of the .lui file.
    pub source: String,
    /// Size of the window in pixels, up to 2000 (default 800 by 600).
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// `dark` (the default), `light`, or another of the packaged themes.
    #[serde(default)]
    pub theme: Option<String>,
}

fn answer(result: Result<String, String>) -> CallToolResult {
    match result {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        // For the model to read and correct, not a failure of the protocol.
        Err(text) => CallToolResult::error(vec![ContentBlock::text(text)]),
    }
}

/// Run `f` on a thread of its own: widgets, themes and timers are kept per
/// thread, so nothing is left over for the next call. If it panics, only
/// this call fails.
async fn on_own_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let done = tokio::task::spawn_blocking(|| std::thread::spawn(f).join());
    match done.await {
        Ok(Ok(value)) => Ok(value),
        _ => Err("limitless-ui panicked on this. Please report it, with the source.".into()),
    }
}

type MakeTheme = fn() -> Theme;

/// The names of all themes, and what makes them.
fn themes() -> Vec<(String, MakeTheme)> {
    let own: [(&str, MakeTheme); 2] = [("dark", Theme::dark), ("light", limitless_theme_light::theme)];
    own.into_iter().chain(limitless_themes::ALL.iter().copied()).map(|(name, f)| (name.to_lowercase(), f)).collect()
}

fn theme(name: Option<&str>) -> Result<MakeTheme, String> {
    let name = name.unwrap_or("dark").to_lowercase();
    let themes = themes();
    let found = themes.iter().find(|(n, _)| *n == name).map(|(_, f)| *f);
    found.ok_or_else(|| {
        let names: Vec<&str> = themes.iter().map(|(n, _)| n.as_str()).collect();
        format!("There is no theme \"{name}\". There is: {}.", names.join(", "))
    })
}

/// What is wrong with `source`, or what an app has to do for it.
fn check(source: &str) -> Result<String, String> {
    let ui = limitless_dsl::Ui::parse(source).map_err(|e| e.to_string())?;
    let mut out = String::from("No mistakes.");
    let mut handlers: Vec<String> = ui.missing_handlers().iter().filter_map(|p| p.help.clone()).collect();
    handlers.dedup();
    if !handlers.is_empty() {
        out += &format!("\n\nThe app has to handle what it names:\n- {}", handlers.join("\n- "));
    }
    let ids = ui.ids();
    if !ids.is_empty() {
        out += &format!("\n\nWidgets for `ui.get::<T>(id)`: {}", ids.join(", "));
    }
    Ok(out)
}

#[tool_router]
impl Server {
    pub fn new() -> Self {
        Server { library: Arc::default() }
    }

    #[tool(
        description = "How to build apps with limitless-ui: the rules, layout, state, dialogs, threads, own widgets. Read this first. With topic \"lui\": the format of .lui interface files.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn guide(&self, Parameters(input): Parameters<GuideInput>) -> CallToolResult {
        answer(Ok(match input.topic {
            Topic::Rust => GUIDE.to_string(),
            Topic::Lui => limitless_dsl::FORMAT.to_string(),
        }))
    }

    #[tool(
        description = "Every widget, type and function of limitless-ui with one line on each.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_widgets(&self) -> CallToolResult {
        answer(Ok(self.library.overview()))
    }

    #[tool(
        description = "Search limitless-ui's widgets, methods and examples, e.g. \"sort column\" or \"password\".",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search(&self, Parameters(input): Parameters<SearchInput>) -> CallToolResult {
        answer(Ok(self.library.search(&input.query)))
    }

    #[tool(
        description = "Everything about one widget, type or function: documentation, all methods with their signatures, its properties in .lui files, and which examples use it.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn describe(&self, Parameters(input): Parameters<DescribeInput>) -> CallToolResult {
        answer(self.library.describe(&input.name, input.method.as_deref()))
    }

    #[tool(
        description = "Working Rust code from the demo, by page and variant. Without a page: the list of all examples.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn example(&self, Parameters(input): Parameters<ExampleInput>) -> CallToolResult {
        answer(self.library.example(input.page.as_deref(), input.variant.as_deref()))
    }

    #[tool(
        description = "Check a .lui interface: what is wrong, where, and what was probably meant; or which handlers and ids it has.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn check_ui(&self, Parameters(input): Parameters<CheckInput>) -> CallToolResult {
        answer(on_own_thread(move || check(&input.source)).await.and_then(|r| r))
    }

    #[tool(
        description = "Draw a .lui interface as it looks in a window of the given size, and get the picture.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn render_ui(&self, Parameters(input): Parameters<RenderInput>) -> Result<CallToolResult, ErrorData> {
        let (width, height) = (input.width.unwrap_or(800), input.height.unwrap_or(600));
        if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) {
            return Ok(answer(Err(format!("width and height go from 1 to {MOST}"))));
        }
        let theme = match theme(input.theme.as_deref()) {
            Ok(theme) => theme,
            Err(e) => return Ok(answer(Err(e))),
        };
        let draw =
            move || limitless_dsl::render_png(&input.source, width, height, Some(theme())).map_err(|e| e.to_string());
        Ok(match on_own_thread(draw).await.and_then(|r| r) {
            Ok(png) => {
                let data = base64::engine::general_purpose::STANDARD.encode(png);
                CallToolResult::success(vec![ContentBlock::image(data, "image/png")])
            }
            Err(e) => answer(Err(e)),
        })
    }
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("limitless-ui", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}
