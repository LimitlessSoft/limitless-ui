//! Talks to the real server the way an AI tool does: JSON over its stdin and
//! stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

struct Client {
    server: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    id: u64,
}

impl Client {
    fn start() -> Self {
        // At run time, as CI runs the tests elsewhere than it built them.
        let package = std::env::var("CARGO_MANIFEST_DIR").expect("run by cargo");
        let program = std::env::var("CARGO_BIN_EXE_limitless-ui-mcp");
        let mut server = Command::new(program.unwrap_or(env!("CARGO_BIN_EXE_limitless-ui-mcp").into()))
            .env("LIMITLESS_UI_FONT", format!("{package}/../../tests/fonts/DejaVuSans.ttf"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (to, from) = (server.stdin.take().unwrap(), BufReader::new(server.stdout.take().unwrap()));
        let mut client = Client { server, to, from, id: 0 };
        let hello = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" }
            }),
        );
        assert_eq!(hello["serverInfo"]["name"], "limitless-ui");
        assert!(hello["instructions"].as_str().unwrap().contains("guide"));
        client.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        client
    }

    fn send(&mut self, message: Value) {
        writeln!(self.to, "{message}").unwrap();
        self.to.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            assert!(self.from.read_line(&mut line).unwrap() > 0, "the server went away");
            let answer: Value = serde_json::from_str(&line).unwrap();
            if answer["id"] == self.id {
                assert!(answer["error"].is_null(), "{answer}");
                return answer["result"].clone();
            }
        }
    }

    /// Whether it went well, and the first thing it answered.
    fn call(&mut self, tool: &str, arguments: Value) -> (bool, Value) {
        let result = self.request("tools/call", json!({ "name": tool, "arguments": arguments }));
        (result["isError"] != true, result["content"][0].clone())
    }

    fn text(&mut self, tool: &str, arguments: Value) -> (bool, String) {
        let (ok, content) = self.call(tool, arguments);
        (ok, content["text"].as_str().unwrap_or_else(|| panic!("{content}")).to_string())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

const FORM: &str = r#"
Stack vertical spacing=8 padding=24 {
    Label "Sign in" heading=2
    TextBox #name placeholder="Your name"
    Button "Sign in" variant=Primary on_click=sign_in
}"#;

#[test]
fn an_ai_tool_can_look_up_check_and_draw() {
    let mut client = Client::start();

    let tools = client.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["check_ui", "describe", "example", "guide", "list_widgets", "render_ui", "search"]);

    assert!(client.text("guide", json!({})).1.contains("Widgets are handles"));
    assert!(client.text("guide", json!({ "topic": "lui" })).1.contains(".lui"));
    assert!(client.text("list_widgets", json!({})).1.contains("- Button"));
    assert!(client.text("search", json!({ "query": "password" })).1.contains("TextBox"));
    assert!(client.text("describe", json!({ "name": "Slider" })).1.contains("pub fn step("));
    assert!(!client.text("describe", json!({ "name": "Nothing" })).0);
    assert!(client.text("example", json!({ "page": "Buttons", "variant": "Click" })).1.contains("on_click"));

    let (ok, text) = client.text("check_ui", json!({ "source": FORM }));
    assert!(ok && text.contains("sign_in") && text.contains("name"), "{text}");
    let (ok, text) = client.text("check_ui", json!({ "source": "Stack vertical { Buton \"x\" }" }));
    assert!(!ok && text.contains("Button"), "{text}");
}

#[test]
fn a_picture_has_the_size_and_theme_asked_for() {
    let mut client = Client::start();
    let mut draw = |arguments: Value| {
        let (ok, content) = client.call("render_ui", arguments);
        assert!(ok, "{content}");
        assert_eq!(content["mimeType"], "image/png");
        content["data"].as_str().unwrap().to_string()
    };
    let dark = draw(json!({ "source": FORM, "width": 300, "height": 200 }));
    let light = draw(json!({ "source": FORM, "width": 300, "height": 200, "theme": "Light" }));
    assert!(dark.starts_with("iVBORw0KGgo"), "a PNG file");
    assert_ne!(dark, light);
    // Nothing of the last one is left.
    assert_eq!(dark, draw(json!({ "source": FORM, "width": 300, "height": 200 })));

    let (ok, text) = client.text("render_ui", json!({ "source": FORM, "theme": "nope" }));
    assert!(!ok && text.contains("light"), "{text}");
    assert!(!client.text("render_ui", json!({ "source": FORM, "width": 100_000 })).0);
    assert!(!client.text("render_ui", json!({ "source": "Stack {" })).0);
}
