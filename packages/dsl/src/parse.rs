//! Text to a tree of nodes. Knows the grammar, not the widgets.
//!
//! ```text
//! file       = { component | node }
//! component  = "component" Name { name [ "=" value ] } "{" node "}"
//! node       = Name { "#" id | value | name | name "=" value } [ "{" { node | "$children" } "}" ]
//! value      = "text" | 12.5 | #RRGGBB | name | name "(" values ")" | "[" values "]" | $parameter
//! ```
//!
//! A `Name` starts with a capital, a `name` doesn't. That is what tells where
//! the next node starts, so line breaks and indentation mean nothing.

use limitless_ui::prelude::{Color, ColorPicker};

use crate::error::{Fault, Span};
use crate::value::{Value, ValueKind};

/// How deep nodes may be nested, and lists in lists.
pub(crate) const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug)]
pub(crate) struct Name {
    pub text: String,
    pub span: Span,
}

/// `name=value`, or a bare `name`.
#[derive(Clone, Debug)]
pub(crate) struct Property {
    pub name: Name,
    pub value: Option<Value>,
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub name: Name,
    /// One in a file; a component's root also gets the ids of its uses.
    pub ids: Vec<Name>,
    pub args: Vec<Value>,
    pub properties: Vec<Property>,
    pub children: Vec<Node>,
}

/// What `$children` is called in the tree. Not a name one can write.
pub(crate) const SLOT: &str = "$children";

#[derive(Clone, Debug)]
pub(crate) struct Component {
    pub name: Name,
    /// With their default, if they have one.
    pub parameters: Vec<(Name, Option<Value>)>,
    pub body: Node,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct File {
    pub components: Vec<Component>,
    pub nodes: Vec<Node>,
}

pub(crate) fn parse(source: &str) -> Result<File, Fault> {
    let tokens = lex(source)?;
    Parser { tokens, at: 0, end: Span { start: source.len(), len: 0 } }.file()
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Text(String),
    Number(f64),
    /// `#` and what follows: an id or a color.
    Hash(String),
    /// `$` and what follows.
    Parameter(String),
    /// One of `{ } [ ] ( ) = ,`.
    Sign(char),
}

impl Token {
    fn show(&self) -> String {
        match self {
            Token::Name(n) => format!("`{n}`"),
            Token::Text(_) => "text".into(),
            Token::Number(n) => format!("the number {n}"),
            Token::Hash(h) => format!("`#{h}`"),
            Token::Parameter(p) => format!("`${p}`"),
            Token::Sign(c) => format!("`{c}`"),
        }
    }
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

struct Lexer<'a> {
    source: &'a str,
    at: usize,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<char> {
        self.source[self.at..].chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn take_while(&mut self, f: impl Fn(char) -> bool) -> &str {
        let start = self.at;
        while self.peek().is_some_and(&f) {
            self.next();
        }
        &self.source[start..self.at]
    }

    fn fault(&self, start: usize, message: impl Into<String>) -> Fault {
        Fault::new(Span::new(start, self.at), message)
    }

    /// The rest of a text, after its opening quote at `start`.
    fn text(&mut self, start: usize) -> Result<String, Fault> {
        let mut text = String::new();
        loop {
            let from = self.at;
            match self.next() {
                None => {
                    return Err(Fault::new(Span { start, len: 1 }, "this text has no closing `\"`"));
                }
                Some('"') => return Ok(text),
                Some('\\') => match self.next() {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some(c @ ('"' | '\\')) => text.push(c),
                    // As in Rust: goes on at the first letter of the next line.
                    Some('\n') => {
                        self.take_while(char::is_whitespace);
                    }
                    Some('\r') => {
                        self.take_while(char::is_whitespace);
                    }
                    Some('u') => {
                        let mut code = None;
                        if self.peek() == Some('{') {
                            self.next();
                            code = u32::from_str_radix(self.take_while(|c| c.is_ascii_hexdigit()), 16).ok();
                            if self.peek() == Some('}') {
                                self.next();
                            } else {
                                code = None;
                            }
                        }
                        let c = code.and_then(char::from_u32);
                        text.push(c.ok_or_else(|| {
                            self.fault(from, "not a character").help("write its code like `\\u{2713}`")
                        })?);
                    }
                    _ => {
                        return Err(self
                            .fault(from, "unknown escape")
                            .help("known are \\n, \\t, \\\", \\\\ and \\u{..}; write `\\\\` for a backslash"));
                    }
                },
                Some(c) => text.push(c),
            }
        }
    }

    fn number(&mut self, start: usize) -> Result<Token, Fault> {
        self.take_while(|c| c.is_ascii_digit() || c == '_');
        let mut rest = self.source[self.at..].chars();
        if rest.next() == Some('.') && rest.next().is_some_and(|c| c.is_ascii_digit()) {
            self.next();
            self.take_while(|c| c.is_ascii_digit() || c == '_');
        }
        let digits = self.at;
        let unit = self.take_while(|c| is_name_char(c) || c == '.' || c == '%').to_string();
        let number: String = self.source[start..digits].chars().filter(|c| *c != '_').collect();
        if !unit.is_empty() {
            return Err(self.fault(start, "not a number").help(format!("numbers have no unit: write `{number}`")));
        }
        match number.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Token::Number(n)),
            _ => Err(self.fault(start, "not a number")),
        }
    }
}

fn lex(source: &str) -> Result<Vec<(Token, Span)>, Fault> {
    let mut lexer = Lexer { source, at: 0 };
    let mut tokens = Vec::new();
    loop {
        lexer.take_while(|c| c.is_whitespace() || c == '\u{FEFF}');
        let start = lexer.at;
        let Some(c) = lexer.next() else { return Ok(tokens) };
        let token = match c {
            '/' if lexer.peek() == Some('/') => {
                lexer.take_while(|c| c != '\n');
                continue;
            }
            '/' if lexer.peek() == Some('*') => {
                lexer.next();
                return Err(lexer
                    .fault(start, "unexpected `/*`")
                    .help("comments start with `//` and end with the line"));
            }
            '"' => Token::Text(lexer.text(start)?),
            '{' | '}' | '[' | ']' | '(' | ')' | '=' | ',' => Token::Sign(c),
            '#' => {
                let word = lexer.take_while(|c| is_name_char(c) || c == '-').to_string();
                if word.is_empty() {
                    return Err(lexer
                        .fault(start, "`#` needs an id or a color after it")
                        .help("comments start with `//`"));
                }
                Token::Hash(word)
            }
            '$' => {
                let word = lexer.take_while(is_name_char).to_string();
                if word.is_empty() {
                    return Err(lexer.fault(start, "`$` needs the name of a parameter after it"));
                }
                Token::Parameter(word)
            }
            '-' if lexer.peek().is_some_and(|c| c.is_ascii_digit()) => lexer.number(start)?,
            c if c.is_ascii_digit() => lexer.number(start)?,
            c if c.is_alphabetic() || c == '_' => {
                lexer.take_while(is_name_char);
                Token::Name(source[start..lexer.at].to_string())
            }
            c => {
                let fault = lexer.fault(start, format!("unexpected `{}`", c.escape_debug()));
                return Err(match c {
                    ':' if lexer.peek() == Some(':') => fault
                        .help("write only the last part of a Rust path, e.g. `Primary` for `ButtonVariant::Primary`"),
                    ':' => fault.help("write `name=value`, e.g. `spacing=8`"),
                    '\'' => fault.help("text goes in double quotes"),
                    '.' => fault.help("numbers start with a digit, e.g. `0.5`"),
                    ';' => fault.help("nothing goes between properties or widgets but a space or a new line"),
                    _ => fault,
                });
            }
        };
        tokens.push((token, Span::new(start, lexer.at)));
    }
}

struct Parser {
    tokens: Vec<(Token, Span)>,
    at: usize,
    /// Just after the last character.
    end: Span,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|(t, _)| t)
    }

    fn peek_second(&self) -> Option<&Token> {
        self.tokens.get(self.at + 1).map(|(t, _)| t)
    }

    fn span(&self) -> Span {
        self.tokens.get(self.at).map_or(self.end, |(_, s)| *s)
    }

    fn is(&self, sign: char) -> bool {
        self.peek() == Some(&Token::Sign(sign))
    }

    fn eat(&mut self, sign: char) -> bool {
        let found = self.is(sign);
        self.at += usize::from(found);
        found
    }

    fn unexpected(&self, wanted: &str) -> Fault {
        match self.peek() {
            Some(token) => Fault::new(self.span(), format!("expected {wanted}, found {}", token.show())),
            None => Fault::new(self.end, format!("expected {wanted}, but the file ends here")),
        }
    }

    /// The name here, if it starts with a capital (or doesn't, as asked).
    fn eat_name(&mut self, capital: bool) -> Option<Name> {
        match self.peek() {
            Some(Token::Name(n)) if n.starts_with(char::is_uppercase) == capital => {
                let name = Name { text: n.clone(), span: self.span() };
                self.at += 1;
                Some(name)
            }
            _ => None,
        }
    }

    fn file(&mut self) -> Result<File, Fault> {
        let mut file = File::default();
        while let Some(token) = self.peek() {
            if *token == Token::Name("component".into()) {
                self.at += 1;
                file.components.push(self.component()?);
            } else {
                file.nodes.push(self.node(0)?);
            }
        }
        Ok(file)
    }

    fn component(&mut self) -> Result<Component, Fault> {
        let name = self.eat_name(true).ok_or_else(|| self.unexpected("the component's name, with a capital"))?;
        let mut parameters: Vec<(Name, Option<Value>)> = Vec::new();
        while let Some(parameter) = self.eat_name(false) {
            if parameters.iter().any(|(p, _)| p.text == parameter.text) {
                return Err(Fault::new(parameter.span, format!("`{}` is already a parameter", parameter.text)));
            }
            if parameter.text == "children" {
                return Err(Fault::new(parameter.span, "a parameter can't be called `children`")
                    .help("write `$children` where the children go; it needs no parameter"));
            }
            let default = if self.eat('=') { Some(self.value(0)?) } else { None };
            parameters.push((parameter, default));
        }
        let open = self.span();
        if !self.eat('{') {
            return Err(self.unexpected("a parameter or `{`"));
        }
        let body = self.node(1)?;
        if !self.is('}') {
            return Err(match self.peek() {
                None => Fault::new(open, "this `{` is never closed"),
                Some(_) => self
                    .unexpected("`}`")
                    .help("a component holds one widget; put several in a Stack or another container"),
            });
        }
        self.at += 1;
        Ok(Component { name, parameters, body })
    }

    fn node(&mut self, depth: usize) -> Result<Node, Fault> {
        let Some(name) = self.eat_name(true) else {
            let fault = self.unexpected("a widget");
            return Err(match self.peek() {
                Some(Token::Name(n)) => {
                    let mut letters = n.chars();
                    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
                    fault.help(format!("widgets start with a capital: `{first}{}`", letters.as_str()))
                }
                Some(Token::Sign(',')) => fault.help("no commas between widgets"),
                _ => fault,
            });
        };
        if depth > MAX_DEPTH {
            return Err(Fault::new(name.span, format!("more than {MAX_DEPTH} widgets inside each other")));
        }
        let mut node = Node { name, ids: Vec::new(), args: Vec::new(), properties: Vec::new(), children: Vec::new() };
        loop {
            let span = self.span();
            match self.peek() {
                Some(Token::Hash(id)) => {
                    let id = Name { text: id.clone(), span };
                    if !node.ids.is_empty() {
                        return Err(Fault::new(span, format!("{} already has an id", node.name.text)));
                    }
                    node.ids.push(id);
                    self.at += 1;
                }
                Some(Token::Name(n)) if !n.starts_with(char::is_uppercase) => {
                    let name = Name { text: n.clone(), span };
                    self.at += 1;
                    if self.is('(') {
                        return Err(Fault::new(self.span(), "unexpected `(`")
                            .help(format!("write `{0}=value`, not `{0}(value)`", name.text)));
                    }
                    let value = if self.eat('=') { Some(self.value(0)?) } else { None };
                    node.properties.push(Property { name, value });
                }
                // The next child, not a value of this one.
                Some(Token::Parameter(p)) if p == "children" => return Ok(node),
                Some(Token::Text(_) | Token::Number(_) | Token::Parameter(_) | Token::Sign('[')) => {
                    if !node.properties.iter().all(|p| p.value.is_none()) {
                        return Err(self.unexpected("a property").help(
                            "values without a name go before the properties; a list of values needs `[` and `]`",
                        ));
                    }
                    node.args.push(self.value(0)?);
                }
                Some(Token::Sign('{')) => {
                    self.at += 1;
                    node.children = self.children(span, depth)?;
                    return Ok(node);
                }
                Some(Token::Sign(',')) => {
                    return Err(self.unexpected("a property").help("no commas between properties"));
                }
                Some(Token::Sign('=')) => {
                    return Err(self
                        .unexpected("a property")
                        .help("write `name=value`, with the name in small letters"));
                }
                _ => return Ok(node),
            }
        }
    }

    /// The nodes up to the `}` that closes the `{` at `open`.
    fn children(&mut self, open: Span, depth: usize) -> Result<Vec<Node>, Fault> {
        let mut children = Vec::new();
        loop {
            let span = self.span();
            match self.peek() {
                None => return Err(Fault::new(open, "this `{` is never closed")),
                Some(Token::Sign('}')) => {
                    self.at += 1;
                    return Ok(children);
                }
                Some(Token::Parameter(p)) => {
                    if p != "children" {
                        return Err(Fault::new(span, format!("`${p}` can't stand for a widget"))
                            .help("only `$children` can: the widgets given to the component"));
                    }
                    let name = Name { text: SLOT.into(), span };
                    children.push(Node {
                        name,
                        ids: Vec::new(),
                        args: Vec::new(),
                        properties: Vec::new(),
                        children: Vec::new(),
                    });
                    self.at += 1;
                }
                _ => children.push(self.node(depth + 1)?),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, Fault> {
        let span = self.span();
        if depth > MAX_DEPTH {
            return Err(Fault::new(span, format!("more than {MAX_DEPTH} lists inside each other")));
        }
        let kind = match self.peek() {
            Some(Token::Text(t)) => ValueKind::Text(t.clone()),
            Some(Token::Number(n)) => ValueKind::Number(*n),
            Some(Token::Parameter(p)) => ValueKind::Parameter(p.clone()),
            Some(Token::Hash(h)) => ValueKind::Color(parse_color(h).ok_or_else(|| {
                Fault::new(span, format!("`#{h}` is not a color")).help("write it as #RRGGBB, #RRGGBBAA or #RGB")
            })?),
            Some(Token::Name(n)) if n == "true" => ValueKind::Bool(true),
            Some(Token::Name(n)) if n == "false" => ValueKind::Bool(false),
            Some(Token::Name(n)) if self.peek_second() == Some(&Token::Sign('(')) => {
                let name = n.clone();
                self.at += 2;
                let (values, end) = self.values(')', span, depth)?;
                return Ok(Value { kind: ValueKind::Call(name, values), span: span.to(end) });
            }
            Some(Token::Name(n)) => ValueKind::Name(n.clone()),
            Some(Token::Sign('[')) => {
                self.at += 1;
                let (values, end) = self.values(']', span, depth)?;
                return Ok(Value { kind: ValueKind::List(values), span: span.to(end) });
            }
            _ => return Err(self.unexpected("a value")),
        };
        self.at += 1;
        Ok(Value { kind, span })
    }

    /// Values up to `close`, with commas between them or not.
    fn values(&mut self, close: char, open: Span, depth: usize) -> Result<(Vec<Value>, Span), Fault> {
        let mut values = Vec::new();
        loop {
            let span = self.span();
            if self.eat(close) {
                return Ok((values, span));
            }
            if self.peek().is_none() {
                return Err(Fault::new(open, format!("this has no closing `{close}`")));
            }
            values.push(self.value(depth + 1)?);
            self.eat(',');
        }
    }
}

/// `RGB`, `RGBA`, `RRGGBB` or `RRGGBBAA`.
fn parse_color(hex: &str) -> Option<Color> {
    let right = hex.chars().all(|c| c.is_ascii_hexdigit()) && matches!(hex.len(), 3 | 4 | 6 | 8);
    if right {
        ColorPicker::parse_hex(hex)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(source: &str) -> (usize, String) {
        let fault = parse(source).expect_err(source);
        (fault.span.start, format!("{}; {}", fault.message, fault.help.unwrap_or_default()))
    }

    #[test]
    fn reads_every_part_of_the_grammar() {
        let file = parse(
            r##"// a comment
            component Field label hint="none" { TextBox placeholder=$hint { $children } }
            Stack #form vertical 1 -2.5 "a\n\"b\"\u{2713}" [1, 2 [true]] spacing = 1_000 color=#FF880080
                width=Fixed(40) on_click=go { Label "x" Label "y" } // the end"##,
        )
        .unwrap();
        let field = &file.components[0];
        assert_eq!(field.name.text, "Field");
        assert_eq!(field.parameters.len(), 2);
        assert!(field.parameters[0].1.is_none() && field.parameters[1].1.is_some());
        assert_eq!(field.body.children[0].name.text, SLOT);

        let stack = &file.nodes[0];
        assert_eq!((stack.name.text.as_str(), stack.ids[0].text.as_str()), ("Stack", "form"));
        let args: Vec<ValueKind> = stack.args.iter().map(|a| a.kind.clone()).collect();
        assert_eq!(
            args[..3],
            [ValueKind::Number(1.0), ValueKind::Number(-2.5), ValueKind::Text("a\n\"b\"\u{2713}".into())]
        );
        assert!(matches!(&args[3], ValueKind::List(l) if l.len() == 3));
        let of = |name: &str| {
            let property = stack.properties.iter().find(|p| p.name.text == name).unwrap();
            property.value.as_ref().map(|v| v.kind.clone())
        };
        assert_eq!(of("vertical"), None);
        assert_eq!(of("spacing"), Some(ValueKind::Number(1000.0)));
        assert_eq!(of("color"), Some(ValueKind::Color(Color::rgba(0xFF8800, 0x80))));
        assert!(matches!(of("width"), Some(ValueKind::Call(name, args)) if name == "Fixed" && args.len() == 1));
        assert_eq!(of("on_click"), Some(ValueKind::Name("go".into())));
        assert_eq!(stack.children.len(), 2);
    }

    #[test]
    fn line_breaks_mean_nothing() {
        let shape = |source: &str| {
            let file = parse(source).unwrap();
            let names: Vec<String> = file.nodes[0].children.iter().map(|n| n.name.text.clone()).collect();
            (names, file.nodes[0].children[0].properties.len())
        };
        let one = shape("Stack vertical { Button \"a\" enabled=false Label \"b\" }");
        assert_eq!(one, shape("Stack\nvertical\n{\nButton\n\"a\"\nenabled\n=\nfalse\nLabel\n\"b\"\n}"));
        assert_eq!(one, (vec!["Button".into(), "Label".into()], 1));
    }

    #[test]
    fn a_text_goes_on_in_the_next_line() {
        let file = parse("Label \"a \\\n     b\nc\"").unwrap();
        assert_eq!(file.nodes[0].args[0].kind, ValueKind::Text("a b\nc".into()));
    }

    #[test]
    fn says_what_is_wrong_where() {
        for (source, at, part) in [
            ("Label \"abc", 6, "no closing"),
            ("Stack {\n Label \"a\"\n", 6, "never closed"),
            ("Stack } ", 6, "expected a widget, found `}`"),
            ("button \"a\"", 0, "`Button`"),
            ("Label spacing: 8", 13, "`spacing=8`"),
            ("Stack spacing=8px", 14, "write `8`"),
            ("Stack spacing=", 14, "file ends"),
            ("Stack spacing=8, padding=2", 15, "no commas"),
            ("Stack spacing(8)", 13, "`spacing=value`"),
            ("Button variant=ButtonVariant::Primary", 28, "`Primary`"),
            ("Label 'a'", 6, "double quotes"),
            ("Label \"\\q\"", 7, "unknown escape"),
            ("Label \"\\u{110000}\"", 7, "not a character"),
            ("Label color=#12345", 12, "not a color"),
            ("Label color=#zzz", 12, "not a color"),
            ("Label #a #b", 9, "already has an id"),
            ("Label spacing=1 \"a\"", 16, "before the properties"),
            ("ComboBox [1, 2", 9, "no closing `]`"),
            ("/* a */", 0, "`//`"),
            ("# a", 0, "`//`"),
            ("Slider .5", 7, "`0.5`"),
            ("component field { Label }", 10, "with a capital"),
            ("component A { Label Label }", 20, "one widget"),
            ("component A x x { Label }", 14, "already a parameter"),
            ("Stack { $title }", 8, "can't stand for a widget"),
            ("Label @", 6, "unexpected `@`"),
        ] {
            let (start, message) = fault(source);
            assert!(message.contains(part) && start == at, "{source}: {start} {message}");
        }
    }

    /// Never a panic or a stack overflow, whatever is in the file.
    #[test]
    fn survives_garbage() {
        let good = "component A x=1 { Label $x }\nStack #a vertical { A \"é\\u{41}\" Label \"b\" c=[1,(2)] d=E(#fff) }";
        for (i, _) in good.char_indices() {
            let _ = parse(&good[..i]);
            let _ = parse(&good[i..]);
            for junk in ["{", "}", "[", "\"", "\\", "#", "$", "=", "é", "\0", "-", "9"] {
                let _ = parse(&format!("{}{junk}{}", &good[..i], &good[i..]));
            }
        }
        assert!(fault(&"Stack {".repeat(100_000)).1.contains("inside each other"));
        assert!(fault(&format!("A {}", "[".repeat(100_000))).1.contains("inside each other"));
        assert!(fault(&format!("A x={}", "B(".repeat(100_000))).1.contains("inside each other"));
        assert!(fault(&format!("A {}", "9".repeat(500))).1.contains("not a number"));
        assert!(parse("").unwrap().nodes.is_empty());
    }
}
