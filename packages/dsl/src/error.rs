//! What is wrong with a file, and where.

use std::fmt;

/// A piece of the source: where it starts and how long it is, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub len: usize,
}

impl Span {
    pub(crate) fn new(start: usize, end: usize) -> Self {
        Span { start, len: end.saturating_sub(start) }
    }

    pub(crate) fn to(self, end: Span) -> Self {
        Span::new(self.start, end.start + end.len)
    }
}

/// Something wrong at a place in the source, before it is known which file
/// and line that is.
#[derive(Clone, Debug)]
pub struct Fault {
    pub span: Span,
    pub message: String,
    /// How to fix it, e.g. "did you mean `spacing`?".
    pub help: Option<String>,
}

impl Fault {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Fault { span, message: message.into(), help: None }
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub(crate) fn maybe_help(mut self, help: Option<String>) -> Self {
        self.help = help.or(self.help);
        self
    }
}

/// One thing wrong with a file. Shown like a compiler error, with the line
/// and a marker under the part that is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Problem {
    /// What is wrong, in one line.
    pub message: String,
    /// How to fix it, e.g. "did you mean `spacing`?".
    pub help: Option<String>,
    /// The file, if the source came from one.
    pub file: Option<String>,
    /// From 1; 0 if the problem has no place in the source.
    pub line: usize,
    /// From 1, in characters; 0 if the problem has no place in the source.
    pub column: usize,
    /// How many characters are wrong, on that line.
    pub length: usize,
    /// The whole line.
    pub source_line: String,
}

impl Problem {
    pub(crate) fn at(fault: Fault, source: &str, file: Option<&str>) -> Self {
        let mut start = fault.span.start.min(source.len());
        while !source.is_char_boundary(start) {
            start -= 1;
        }
        let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = source[start..].find('\n').map_or(source.len(), |i| start + i);
        let mut end = (fault.span.start + fault.span.len).clamp(start, line_end);
        while !source.is_char_boundary(end) {
            end -= 1;
        }
        Problem {
            message: fault.message,
            help: fault.help,
            file: file.map(str::to_string),
            line: source[..line_start].matches('\n').count() + 1,
            column: source[line_start..start].chars().count() + 1,
            length: source[start..end].chars().count().max(1),
            source_line: source[line_start..line_end].trim_end_matches('\r').to_string(),
        }
    }

    /// A problem that is not about a place in the source.
    pub(crate) fn placeless(message: impl Into<String>, file: Option<&str>) -> Self {
        Problem {
            message: message.into(),
            help: None,
            file: file.map(str::to_string),
            line: 0,
            column: 0,
            length: 0,
            source_line: String::new(),
        }
    }

    /// Where it is, e.g. `ui/login.lui:3:14` (or `line 3:14` without a file).
    pub fn place(&self) -> String {
        match (&self.file, self.line) {
            (Some(file), 0) => file.clone(),
            (Some(file), line) => format!("{file}:{line}:{}", self.column),
            (None, 0) => String::new(),
            (None, line) => format!("line {line}:{}", self.column),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        let place = self.place();
        let number = self.line.to_string();
        let gap = " ".repeat(number.len());
        if !place.is_empty() {
            write!(f, "\n{gap}--> {place}")?;
        }
        if self.line > 0 {
            // Tabs stay tabs, so the marker lines up however wide they are.
            let indent: String =
                self.source_line.chars().take(self.column - 1).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
            write!(f, "\n{gap} |\n{number} | {}\n{gap} | {indent}{}", self.source_line, "^".repeat(self.length))?;
        }
        if let Some(help) = &self.help {
            write!(f, "\n{gap} = {help}")?;
        }
        Ok(())
    }
}

/// Everything wrong with a file: at least one problem, in the order of the
/// source. After a mistake in the grammar the rest is not looked at, so then
/// there is only that one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub problems: Vec<Problem>,
}

impl Error {
    pub(crate) fn one(problem: Problem) -> Self {
        Error { problems: vec![problem] }
    }

    pub(crate) fn placeless(message: impl Into<String>, file: Option<&str>) -> Self {
        Error::one(Problem::placeless(message, file))
    }

    pub(crate) fn from_faults(mut faults: Vec<Fault>, source: &str, file: Option<&str>) -> Self {
        faults.sort_by_key(|f| f.span.start);
        Error { problems: faults.into_iter().map(|f| Problem::at(f, source, file)).collect() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, problem) in self.problems.iter().enumerate() {
            if i > 0 {
                write!(f, "\n\n")?;
            }
            write!(f, "{problem}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

/// "did you mean `x`?" for the candidate closest to `wrong`, if any is close.
pub(crate) fn did_you_mean<'a>(wrong: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let lower = wrong.to_lowercase();
    let allowed = (wrong.chars().count() / 3).clamp(1, 3);
    candidates
        .into_iter()
        .map(|c| (distance(&lower, &c.to_lowercase()), c))
        .filter(|(d, _)| *d <= allowed)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| format!("did you mean `{c}`?"))
}

/// How many letters to add, remove, change or swap to turn `a` into `b`.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    // Far too different in length, so also no work for very long input.
    if a.len().abs_diff(b.len()) > 3 {
        return usize::MAX;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let same = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + same);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_only_what_is_close() {
        let names = ["spacing", "padding", "width"];
        assert_eq!(did_you_mean("spaceing", names).unwrap(), "did you mean `spacing`?");
        assert_eq!(did_you_mean("Width", names).unwrap(), "did you mean `width`?");
        assert_eq!(did_you_mean("widht", names).unwrap(), "did you mean `width`?");
        assert_eq!(did_you_mean("color", names), None);
        assert_eq!(did_you_mean("", names), None);
    }

    #[test]
    fn marks_the_place_also_after_tabs_and_wide_letters() {
        let source = "a\n\té bad x\nb";
        let start = source.find("bad").unwrap();
        let problem = Problem::at(Fault::new(Span { start, len: 3 }, "no"), source, Some("f.lui"));
        assert_eq!((problem.line, problem.column, problem.length), (2, 4, 3));
        assert_eq!(problem.to_string(), "no\n --> f.lui:2:4\n  |\n2 | \té bad x\n  | \t  ^^^");
        // A marker never runs past its line, and past the end is the end.
        let all = Problem::at(Fault::new(Span { start: 0, len: 99 }, "no"), source, None);
        assert_eq!((all.line, all.length), (1, 1));
        let end = Problem::at(Fault::new(Span { start: 500, len: 1 }, "no"), source, None);
        assert_eq!((end.line, end.column, end.length), (3, 2, 1));
    }
}
