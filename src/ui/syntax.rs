//! Syntax coloring for `TextArea`: a small tokenizer driven by a language
//! description. Use a preset or describe your own language:
//!
//! ```ignore
//! let code = TextArea::new().syntax(Syntax::rust());
//!
//! let lua = Syntax::new("Lua")
//!     .keywords(&["local", "function", "end", "if", "then", "else", "return"])
//!     .line_comment("--")
//!     .block_comment("--[[", "]]")
//!     .string('"')
//!     .string('\'');
//! ```
//!
//! Colors come from `Theme::syntax`, so they follow the light/dark theme.
//!
//! Presets: Rust, C, C#, JavaScript, Python, Go, SQL, JSON, TOML and shell.
//! `Syntax::for_extension("py")` and `Syntax::by_name("go")` find one.

use std::ops::Range;

use crate::base::color::Color;

/// What a piece of code is; picks its color from `SyntaxColors`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
}

/// One color per `TokenKind`. Everything else is drawn in `Theme::text`.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntaxColors {
    pub keyword: Color,
    pub types: Color,
    pub function: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
}

impl SyntaxColors {
    pub fn dark() -> Self {
        SyntaxColors {
            keyword: Color::rgb(0xC678DD),
            types: Color::rgb(0x4EC9B0),
            function: Color::rgb(0xDCDCAA),
            string: Color::rgb(0xCE9178),
            number: Color::rgb(0xB5CEA8),
            comment: Color::rgb(0x6A9955),
        }
    }

    pub fn light() -> Self {
        SyntaxColors {
            keyword: Color::rgb(0xAF00DB),
            types: Color::rgb(0x267F99),
            function: Color::rgb(0x795E26),
            string: Color::rgb(0xA31515),
            number: Color::rgb(0x098658),
            comment: Color::rgb(0x008000),
        }
    }

    pub fn color(&self, kind: TokenKind) -> Color {
        match kind {
            TokenKind::Keyword => self.keyword,
            TokenKind::Type => self.types,
            TokenKind::Function => self.function,
            TokenKind::String => self.string,
            TokenKind::Number => self.number,
            TokenKind::Comment => self.comment,
        }
    }
}

/// A colored byte range of the text.
pub type Span = (Range<usize>, TokenKind);

/// How to color one language. Start from a preset (`Syntax::rust()`, ...)
/// or from `Syntax::new` and describe the language with the builder methods.
#[derive(Clone, Debug, Default)]
pub struct Syntax {
    name: String,
    keywords: Vec<String>,
    types: Vec<String>,
    line_comments: Vec<String>,
    block_comment: Option<(String, String)>,
    /// Quote characters, and whether that string may span lines.
    strings: Vec<(char, bool)>,
    /// A quote used for one-character literals (`'a'`, `'\n'`); anywhere
    /// else it is left alone (e.g. Rust lifetimes `'a`).
    char_quote: Option<char>,
    /// Identifiers starting with an uppercase letter are types.
    capitalized_types: bool,
    /// A character after an identifier that makes it a call, like Rust's `!`.
    macro_suffix: Option<char>,
    /// Keywords and types match in any case (SQL's `select` and `SELECT`).
    ignore_case: bool,
}

impl Syntax {
    /// An empty language: nothing is colored until you add rules.
    pub fn new(name: impl Into<String>) -> Self {
        Syntax { name: name.into(), ..Default::default() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn keywords(mut self, words: &[&str]) -> Self {
        self.keywords.extend(words.iter().map(|w| w.to_string()));
        self
    }

    /// Built-in type names (`i32`, `string`...).
    pub fn types(mut self, words: &[&str]) -> Self {
        self.types.extend(words.iter().map(|w| w.to_string()));
        self
    }

    /// Start of a comment that runs to the end of the line (`//`, `#`).
    pub fn line_comment(mut self, start: &str) -> Self {
        self.line_comments.push(start.to_string());
        self
    }

    pub fn block_comment(mut self, start: &str, end: &str) -> Self {
        self.block_comment = Some((start.to_string(), end.to_string()));
        self
    }

    /// A string quote; the string ends at the line end if left open.
    pub fn string(mut self, quote: char) -> Self {
        self.strings.push((quote, false));
        self
    }

    /// A string quote whose strings may span lines (JS backticks).
    pub fn multiline_string(mut self, quote: char) -> Self {
        self.strings.push((quote, true));
        self
    }

    /// A quote for one-character literals like `'a'`.
    pub fn char_literal(mut self, quote: char) -> Self {
        self.char_quote = Some(quote);
        self
    }

    /// Treat `Capitalized` identifiers as types.
    pub fn capitalized_types(mut self, on: bool) -> Self {
        self.capitalized_types = on;
        self
    }

    /// Match keywords and types in any case, as in SQL (default false).
    pub fn ignore_case(mut self, on: bool) -> Self {
        self.ignore_case = on;
        self
    }

    /// Color `name<suffix>` like a function call (Rust macros: `'!'`).
    pub fn macro_suffix(mut self, suffix: char) -> Self {
        self.macro_suffix = Some(suffix);
        self
    }

    // ---- presets ----

    pub fn rust() -> Self {
        Syntax::new("Rust")
            .keywords(&[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
                "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
                "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
                "where", "while",
            ])
            .types(&[
                "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128",
                "isize", "f32", "f64",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .multiline_string('"')
            .char_literal('\'')
            .capitalized_types(true)
            .macro_suffix('!')
    }

    pub fn c() -> Self {
        Syntax::new("C")
            .keywords(&[
                "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for", "goto",
                "if", "inline", "register", "restrict", "return", "sizeof", "static", "struct", "switch", "typedef",
                "union", "volatile", "while", "#include", "#define", "#if", "#ifdef", "#ifndef", "#else", "#endif",
                "NULL", "true", "false",
            ])
            .types(&[
                "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "bool", "size_t",
                "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string('"')
            .char_literal('\'')
    }

    pub fn csharp() -> Self {
        Syntax::new("C#")
            .keywords(&[
                "abstract",
                "as",
                "async",
                "await",
                "base",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "delegate",
                "do",
                "else",
                "enum",
                "event",
                "explicit",
                "extern",
                "false",
                "finally",
                "fixed",
                "for",
                "foreach",
                "get",
                "goto",
                "if",
                "implicit",
                "in",
                "init",
                "interface",
                "internal",
                "is",
                "lock",
                "namespace",
                "new",
                "null",
                "operator",
                "out",
                "override",
                "params",
                "private",
                "protected",
                "public",
                "readonly",
                "record",
                "ref",
                "return",
                "sealed",
                "set",
                "static",
                "struct",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "typeof",
                "using",
                "var",
                "virtual",
                "void",
                "volatile",
                "while",
                "yield",
            ])
            .types(&[
                "bool", "byte", "sbyte", "char", "decimal", "double", "float", "int", "uint", "long", "ulong", "short",
                "ushort", "object", "string", "dynamic",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string('"')
            .char_literal('\'')
            .capitalized_types(true)
    }

    pub fn javascript() -> Self {
        Syntax::new("JavaScript")
            .keywords(&[
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "debugger",
                "default",
                "delete",
                "do",
                "else",
                "export",
                "extends",
                "false",
                "finally",
                "for",
                "from",
                "function",
                "if",
                "import",
                "in",
                "instanceof",
                "let",
                "new",
                "null",
                "of",
                "return",
                "static",
                "super",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "typeof",
                "undefined",
                "var",
                "void",
                "while",
                "yield",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string('"')
            .string('\'')
            .multiline_string('`')
            .capitalized_types(true)
    }

    pub fn python() -> Self {
        Syntax::new("Python")
            .keywords(&[
                "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else",
                "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None",
                "nonlocal", "not", "or", "pass", "raise", "return", "self", "True", "try", "while", "with", "yield",
            ])
            .types(&["int", "float", "str", "bool", "list", "dict", "set", "tuple", "bytes"])
            .line_comment("#")
            .string('"')
            .string('\'')
            .capitalized_types(true)
    }

    pub fn go() -> Self {
        Syntax::new("Go")
            .keywords(&[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "type",
                "var",
                "nil",
                "true",
                "false",
                "iota",
            ])
            .types(&[
                "bool",
                "byte",
                "complex64",
                "complex128",
                "error",
                "float32",
                "float64",
                "int",
                "int8",
                "int16",
                "int32",
                "int64",
                "rune",
                "string",
                "uint",
                "uint8",
                "uint16",
                "uint32",
                "uint64",
                "uintptr",
                "any",
            ])
            .line_comment("//")
            .block_comment("/*", "*/")
            .string('"')
            .multiline_string('`')
            .char_literal('\'')
    }

    /// SQL, with keywords in any case.
    pub fn sql() -> Self {
        Syntax::new("SQL")
            .keywords(&[
                "select",
                "from",
                "where",
                "and",
                "or",
                "not",
                "insert",
                "into",
                "values",
                "update",
                "set",
                "delete",
                "create",
                "table",
                "drop",
                "alter",
                "add",
                "index",
                "on",
                "join",
                "left",
                "right",
                "inner",
                "outer",
                "group",
                "by",
                "order",
                "asc",
                "desc",
                "having",
                "limit",
                "offset",
                "as",
                "distinct",
                "union",
                "all",
                "null",
                "is",
                "in",
                "like",
                "between",
                "case",
                "when",
                "then",
                "else",
                "end",
                "primary",
                "key",
                "foreign",
                "references",
                "default",
                "true",
                "false",
                "exists",
            ])
            .types(&[
                "int",
                "integer",
                "bigint",
                "smallint",
                "real",
                "float",
                "double",
                "decimal",
                "numeric",
                "text",
                "varchar",
                "char",
                "boolean",
                "date",
                "time",
                "timestamp",
                "blob",
            ])
            .line_comment("--")
            .block_comment("/*", "*/")
            .string('\'')
            .string('"')
            .ignore_case(true)
    }

    pub fn json() -> Self {
        Syntax::new("JSON").keywords(&["true", "false", "null"]).string('"')
    }

    pub fn toml() -> Self {
        Syntax::new("TOML").keywords(&["true", "false"]).line_comment("#").multiline_string('"').string('\'')
    }

    /// Shell scripts (sh, bash).
    pub fn shell() -> Self {
        Syntax::new("Shell")
            .keywords(&[
                "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "in",
                "function", "return", "local", "export", "echo", "exit", "set", "unset", "source", "true", "false",
            ])
            .line_comment("#")
            .multiline_string('"')
            .multiline_string('\'')
    }

    /// Every preset, in the order they are listed in the module docs.
    pub fn presets() -> Vec<Syntax> {
        vec![
            Syntax::rust(),
            Syntax::c(),
            Syntax::csharp(),
            Syntax::javascript(),
            Syntax::python(),
            Syntax::go(),
            Syntax::sql(),
            Syntax::json(),
            Syntax::toml(),
            Syntax::shell(),
        ]
    }

    /// The preset named `name`, ignoring case (`"rust"`, `"C#"`, `"sql"`).
    pub fn by_name(name: &str) -> Option<Syntax> {
        Syntax::presets().into_iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// The preset for files ending in `.ext` (given with or without the
    /// dot), e.g. `"rs"`, `".py"`, `"h"`.
    pub fn for_extension(ext: &str) -> Option<Syntax> {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        Some(match ext.as_str() {
            "rs" => Syntax::rust(),
            "c" | "h" | "cpp" | "hpp" | "cc" => Syntax::c(),
            "cs" => Syntax::csharp(),
            "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" => Syntax::javascript(),
            "py" | "pyw" => Syntax::python(),
            "go" => Syntax::go(),
            "sql" => Syntax::sql(),
            "json" => Syntax::json(),
            "toml" => Syntax::toml(),
            "sh" | "bash" | "zsh" => Syntax::shell(),
            _ => return None,
        })
    }

    /// Whether `word` is one of `list`, minding `ignore_case`.
    fn listed(&self, list: &[String], word: &str) -> bool {
        if self.ignore_case {
            list.iter().any(|k| k.eq_ignore_ascii_case(word))
        } else {
            list.iter().any(|k| k == word)
        }
    }

    // ---- tokenizing ----

    /// The colored parts of `text`, in order and not overlapping.
    pub fn highlight(&self, text: &str) -> Vec<Span> {
        let mut spans = Vec::new();
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < text.len() {
            let rest = &text[i..];
            let ch = rest.chars().next().unwrap();

            if self.line_comments.iter().any(|c| rest.starts_with(c.as_str())) {
                let end = rest.find('\n').map_or(text.len(), |n| i + n);
                spans.push((i..end, TokenKind::Comment));
                i = end;
                continue;
            }
            if let Some((start, end)) = &self.block_comment {
                if rest.starts_with(start.as_str()) {
                    let after = i + start.len();
                    let stop = text[after..].find(end.as_str()).map_or(text.len(), |n| after + n + end.len());
                    spans.push((i..stop, TokenKind::Comment));
                    i = stop;
                    continue;
                }
            }
            if let Some(&(quote, multiline)) = self.strings.iter().find(|(q, _)| *q == ch) {
                let end = scan_string(text, i, quote, multiline);
                spans.push((i..end, TokenKind::String));
                i = end;
                continue;
            }
            if Some(ch) == self.char_quote {
                if let Some(end) = scan_char(text, i, ch) {
                    spans.push((i..end, TokenKind::String));
                    i = end;
                    continue;
                }
            }
            if ch.is_ascii_digit() {
                let end = i + rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(rest.len());
                spans.push((i..end, TokenKind::Number));
                i = end;
                continue;
            }
            if is_word_start(ch) {
                let end = i + rest.find(|c: char| !is_word(c)).unwrap_or(rest.len());
                let word = &text[i..end];
                let next = text[end..].chars().next();
                let kind = if self.listed(&self.keywords, word) {
                    Some(TokenKind::Keyword)
                } else if self.listed(&self.types, word) {
                    Some(TokenKind::Type)
                } else if next == Some('(') || (next.is_some() && next == self.macro_suffix) {
                    Some(TokenKind::Function)
                } else if self.capitalized_types && word.starts_with(|c: char| c.is_uppercase()) {
                    Some(TokenKind::Type)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    spans.push((i..end, kind));
                }
                i = end;
                continue;
            }
            // `#include` and friends: a keyword glued to a symbol.
            if ch == '#' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_alphabetic()) {
                let end = i + 1 + rest[1..].find(|c: char| !is_word(c)).unwrap_or(rest.len() - 1);
                if self.keywords.iter().any(|k| k == &text[i..end]) {
                    spans.push((i..end, TokenKind::Keyword));
                    i = end;
                    continue;
                }
            }
            i += ch.len_utf8();
        }
        spans
    }
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// End (exclusive) of the string starting with `quote` at `start`.
fn scan_string(text: &str, start: usize, quote: char, multiline: bool) -> usize {
    let mut chars = text[start..].char_indices().skip(1);
    while let Some((n, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c == quote {
            return start + n + c.len_utf8();
        } else if c == '\n' && !multiline {
            return start + n;
        }
    }
    text.len()
}

/// End of a one-character literal like `'a'` or `'\n'` at `start`, or `None`
/// if the quote starts something else (a Rust lifetime, say).
fn scan_char(text: &str, start: usize, quote: char) -> Option<usize> {
    let mut chars = text[start..].char_indices().skip(1);
    let (_, first) = chars.next()?;
    if first == '\n' || first == quote {
        return None;
    }
    if first == '\\' {
        // An escape: `'\n'`, `'\''`, `'\u{1F600}'`. Close within the line.
        chars.next()?;
        for (n, c) in chars.take(10) {
            if c == quote {
                return Some(start + n + c.len_utf8());
            }
            if c == '\n' {
                return None;
            }
        }
        return None;
    }
    let (n, c) = chars.next()?;
    (c == quote).then_some(start + n + c.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(syntax: &Syntax, text: &str) -> Vec<(String, TokenKind)> {
        syntax.highlight(text).into_iter().map(|(r, k)| (text[r].to_string(), k)).collect()
    }

    fn k(s: &str, kind: TokenKind) -> (String, TokenKind) {
        (s.to_string(), kind)
    }

    #[test]
    fn rust_tokens() {
        use TokenKind::*;
        let code = "fn main() { let x: i32 = 42; println!(\"hi\"); } // done";
        assert_eq!(
            kinds(&Syntax::rust(), code),
            vec![
                k("fn", Keyword),
                k("main", Function),
                k("let", Keyword),
                k("i32", Type),
                k("42", Number),
                k("println", Function),
                k("\"hi\"", String),
                k("// done", Comment),
            ]
        );
    }

    #[test]
    fn rust_lifetimes_are_not_chars() {
        use TokenKind::*;
        let code = "fn f<'a>(s: &'a str) -> char { 'x' }";
        let spans = kinds(&Syntax::rust(), code);
        assert!(spans.contains(&k("'x'", String)));
        assert!(!spans.iter().any(|(s, _)| s.contains("'a")));
    }

    #[test]
    fn block_comments_and_multiline_strings_span_lines() {
        use TokenKind::*;
        let js = Syntax::javascript();
        assert_eq!(kinds(&js, "/* a\nb */x"), vec![k("/* a\nb */", Comment)]);
        assert_eq!(kinds(&js, "`a\nb`"), vec![k("`a\nb`", String)]);
        // Plain quotes stop at the line end.
        assert_eq!(kinds(&js, "'a\nb'"), vec![k("'a", String), k("'", String)]);
    }

    #[test]
    fn escapes_do_not_end_strings() {
        use TokenKind::*;
        assert_eq!(kinds(&Syntax::csharp(), r#""a\"b" '\n'"#), vec![k(r#""a\"b""#, String), k(r"'\n'", String)]);
    }

    #[test]
    fn custom_language() {
        use TokenKind::*;
        let lua = Syntax::new("Lua").keywords(&["local"]).line_comment("--").string('"');
        assert_eq!(
            kinds(&lua, "local s = \"x\" -- note"),
            vec![k("local", Keyword), k("\"x\"", String), k("-- note", Comment)]
        );
    }

    #[test]
    fn sql_keywords_in_any_case() {
        use TokenKind::*;
        assert_eq!(
            kinds(&Syntax::sql(), "SELECT name FROM users -- all"),
            vec![k("SELECT", Keyword), k("FROM", Keyword), k("-- all", Comment)]
        );
        assert_eq!(kinds(&Syntax::sql(), "select 'x'"), vec![k("select", Keyword), k("'x'", String)]);
    }

    #[test]
    fn presets_by_name_and_extension() {
        assert_eq!(Syntax::by_name("go").map(|s| s.name().to_string()).as_deref(), Some("Go"));
        assert_eq!(Syntax::by_name("c#").map(|s| s.name().to_string()).as_deref(), Some("C#"));
        assert_eq!(Syntax::for_extension(".PY").map(|s| s.name().to_string()).as_deref(), Some("Python"));
        assert!(Syntax::for_extension("xyz").is_none());
        assert_eq!(Syntax::presets().len(), 10);
        use TokenKind::*;
        assert_eq!(
            kinds(&Syntax::json(), r#"{"a": true, "b": 1.5}"#),
            vec![k("\"a\"", String), k("true", Keyword), k("\"b\"", String), k("1.5", Number)]
        );
    }

    #[test]
    fn c_preprocessor() {
        use TokenKind::*;
        assert_eq!(kinds(&Syntax::c(), "#include <stdio.h>"), vec![k("#include", Keyword)]);
    }
}
