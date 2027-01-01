//! Do the files of a web project actually fit together?
//!
//! `verify` reads one file at a time, so a page that loads a script nobody
//! wrote passes it, and the user meets a dead or blank screen. These are the
//! mistakes that only show up between files. Each one stops something from
//! working every time, which makes it worth a repair round.
//!
//! The rule from `verify` holds here too: **nothing may fire on correct code.**
//! Where a pattern has an innocent reading, the check stays quiet.

use crate::verify::Issue;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

macro_rules! rx {
    ($re:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($re).expect("a valid pattern"))
    }};
}

const MOST: usize = 10;

/// Problems between the files of a project. `files` is its source; `read`
/// answers for anything else on disk (vendored and generated files).
pub fn check(files: &[(String, String)], read: impl Fn(&str) -> Option<String>) -> Vec<Issue> {
    // A build step resolves imports by its own rules, and rewrites the page.
    if files.iter().any(|(p, b)| p == "package.json" && has_build(b)) {
        return Vec::new();
    }
    let map: BTreeMap<&str, &str> = files.iter().map(|(p, b)| (p.as_str(), b.as_str())).collect();
    let mut cx = Cx { map, read: &read, out: Vec::new(), masked: HashMap::new(), joined: Default::default() };
    let pages: Vec<&(String, String)> = files.iter().filter(|(p, _)| is_html(p)).collect();
    let has_map = pages.iter().any(|(_, b)| b.contains("importmap"));
    let mut seen = HashSet::new();
    for (path, body) in &pages {
        cx.page(path, body, has_map, &mut seen);
    }
    cx.out.truncate(MOST);
    cx.out
}

/// What a turn broke: today's problems less the ones that were there before.
pub fn new_since(before: &[Issue], now: Vec<Issue>) -> Vec<Issue> {
    now.into_iter().filter(|i| !before.iter().any(|b| b.path == i.path && b.message == i.message)).collect()
}

fn is_html(p: &str) -> bool {
    let p = p.to_lowercase();
    p.ends_with(".html") || p.ends_with(".htm")
}

fn has_build(package: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(package).map_or(true, |v| {
        ["build", "dev", "start"].iter().any(|k| v["scripts"][k].is_string())
            || v["devDependencies"].as_object().is_some_and(|o| !o.is_empty())
    })
}

struct Cx<'a, F: Fn(&str) -> Option<String>> {
    map: BTreeMap<&'a str, &'a str>,
    read: &'a F,
    out: Vec<Issue>,
    /// path -> (source, source with comments and string contents blanked)
    masked: HashMap<String, Option<(String, String)>>,
    /// Every plain script in the project as one text, joined at most once.
    joined: std::cell::OnceCell<String>,
}

/// One script as the page loads it.
struct Script {
    /// Where its code is: a file, or the page itself.
    path: String,
    line: usize,
    module: bool,
    code: String,
    mask: String,
}

impl<F: Fn(&str) -> Option<String>> Cx<'_, F> {
    fn add(&mut self, path: &str, line: usize, message: String) {
        let i = Issue { path: path.into(), line, message };
        if !self.out.contains(&i) {
            self.out.push(i);
        }
    }

    fn source(&mut self, path: &str) -> Option<(String, String)> {
        if let Some(hit) = self.masked.get(path) {
            return hit.clone();
        }
        let body = self.map.get(path).map(|b| b.to_string()).or_else(|| (self.read)(path));
        // A very large library is not worth reading twice a turn.
        let entry = body.map(|b| { let m = if b.len() < 600_000 { mask(&b) } else { String::new() }; (b, m) });
        self.masked.insert(path.into(), entry.clone());
        entry
    }

    fn page(&mut self, path: &str, body: &str, has_map: bool, seen: &mut HashSet<String>) {
        let tags = blank_html(body);
        // A base address moves every path; a template is filled in elsewhere.
        if tags.to_lowercase().contains("<base") || body.contains("{{") || body.contains("<%") {
            return;
        }
        let mut scripts: Vec<Script> = Vec::new();
        for (at, tag) in elements(&tags) {
            let name = tag.trim_start_matches('<').split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("").to_lowercase();
            if name != "script" && name != "link" {
                continue;
            }
            // Counting lines is not free, and most of a page is other tags.
            let line = line_of(body, at);
            match name.as_str() {
                "script" => {
                    let kind = attr(tag, "type").unwrap_or_default().to_lowercase();
                    let module = kind == "module";
                    if !(kind.is_empty() || module || kind.contains("javascript")) {
                        continue;
                    }
                    if let Some(src) = attr(tag, "src") {
                        let Some(file) = resolve(path, &src) else { continue };
                        match self.source(&file) {
                            Some((code, mask)) => scripts.push(Script { path: file, line: 1, module, code, mask }),
                            None if generated(&file) => {}
                            None => self.add(path, line, format!("loads the script \"{src}\", which is not in the project — write it, or remove the tag")),
                        }
                    } else {
                        let from = at + tag.len();
                        let upto = body[from..].to_ascii_lowercase().find("</script").map_or(body.len(), |i| from + i);
                        let code = body[from..upto].to_string();
                        let mask = mask(&code);
                        scripts.push(Script { path: path.into(), line: line_of(body, from), module, code, mask });
                    }
                }
                "link" if attr(tag, "rel").is_some_and(|r| r.to_lowercase().contains("stylesheet")) => {
                    let Some(href) = attr(tag, "href") else { continue };
                    let Some(file) = resolve(path, &href) else { continue };
                    if !self.map.contains_key(file.as_str()) && (self.read)(&file).is_none() && !generated(&file) {
                        self.add(path, line, format!("loads the stylesheet \"{href}\", which is not in the project — write it, or remove the tag"));
                    }
                }
                _ => {}
            }
        }
        for s in &scripts {
            self.script(s, has_map, seen, 0);
        }
        self.clashes(&scripts);
        self.handlers(path, body, &tags, &scripts);
    }

    /// The imports of one script, and of everything it imports.
    fn script(&mut self, s: &Script, has_map: bool, seen: &mut HashSet<String>, depth: usize) {
        if !s.module {
            if let Some(m) = rx!(r#"(?m)^[ \t]*(import\s*[\w$\{*"'`]|export\s+(?:default|const|let|var|function|class|async)\b|export\s*[\{*])"#).find_iter(&s.mask)
                .find(|m| depth_at(&s.mask, m.start()) == 0)
            {
                let line = s.line + line_of(&s.mask, m.start() + leading(m.as_str())) - 1;
                self.add(&s.path, line, "uses import or export, but the page loads it as a plain script, so none of it runs — add type=\"module\" to its <script> tag".into());
            }
            return;
        }
        // The same file is reached from many places; once is enough.
        if depth > 12 || (s.line == 1 && !seen.insert(s.path.clone())) {
            return;
        }
        if s.mask.is_empty() || s.path.ends_with(".ts") || s.path.ends_with(".tsx") || s.path.ends_with(".jsx") {
            return;
        }
        for im in imports(&s.code, &s.mask) {
            let line = s.line + im.line - 1;
            if !(im.from.starts_with("./") || im.from.starts_with("../") || im.from.starts_with('/')) {
                if !has_map && !im.from.contains(':') && !im.from.is_empty() && !generated(&s.path) {
                    self.add(&s.path, line, format!("imports \"{}\" by name, which a browser cannot find without an import map or a build step — import a local file by its path", im.from));
                }
                continue;
            }
            let Some(file) = resolve(&s.path, &im.from) else { continue };
            if generated(&s.path) {
                continue; // a library's own imports are its author's business
            }
            let Some((code, mask)) = self.source(&file) else {
                if !generated(&file) {
                    self.add(&s.path, line, format!("imports \"{}\", which is not in the project, so this script never starts — write that file, or fix the path", im.from));
                }
                continue;
            };
            if !mask.is_empty() && !file.ends_with(".json") && !file.ends_with(".css") {
                if let Exports::Known(has) = exports(&mask) {
                    for name in im.names.iter().filter(|n| !has.contains(n.as_str())) {
                        let what = if name == "default" { "a default export".to_string() } else { format!("\"{name}\"") };
                        self.add(&s.path, line, format!("imports {what} from \"{}\", but {file} does not export it, so this script never starts", im.from));
                    }
                }
            }
            self.script(&Script { path: file, line: 1, module: true, code, mask }, has_map, seen, depth + 1);
        }
    }

    /// The same name declared twice is a syntax error: the whole script is dropped.
    fn clashes(&mut self, scripts: &[Script]) {
        // Plain scripts share one scope; each module has its own.
        let mut shared: HashMap<String, (String, usize)> = HashMap::new();
        for s in scripts {
            if s.mask.is_empty() || crate::verify::balanced(&s.code).is_some() {
                continue; // depth cannot be trusted
            }
            let mut own: HashMap<String, (String, usize)> = HashMap::new();
            let depth = Depths::of(&s.mask);
            for c in rx!(r"(?m)(^|[;}\n])([ \t]*)(const|let|class)\s+([A-Za-z_$][\w$]*)").captures_iter(&s.mask) {
                let name = c.get(4).expect("group");
                if depth.at(name.start()) != 0 {
                    continue;
                }
                let line = s.line + line_of(&s.mask, name.start()) - 1;
                let scope = if s.module { &mut own } else { &mut shared };
                if let Some((file, first)) = scope.get(name.as_str()) {
                    let first = if *file == s.path { format!("line {first}") } else { format!("{file}:{first}") };
                    let message = format!("declares `{}` again (first at {first}), which is a syntax error, so this whole script never runs — keep one", name.as_str());
                    self.add(&s.path, line, message);
                    break;
                }
                scope.insert(name.as_str().into(), (s.path.clone(), line));
            }
        }
    }

    /// `onclick="start()"` can only reach functions on the page itself. One
    /// declared inside a module is invisible to it: the button throws.
    fn handlers(&mut self, path: &str, body: &str, tags: &str, scripts: &[Script]) {
        if !scripts.iter().any(|s| s.module) {
            return;
        }
        let calls = rx!(r#"\son[a-z]+\s*=\s*(?:"|')\s*(?:return\s+)?([A-Za-z_$][\w$]*)\s*\("#);
        if !calls.is_match(tags) {
            return;
        }
        // Everything a module could have put on window, by any spelling.
        let files = self.joined.get_or_init(|| {
            self.map.iter().filter(|(p, _)| p.ends_with(".js") || p.ends_with(".mjs")).map(|(_, b)| *b).collect::<Vec<_>>().join("\n")
        });
        let everything = scripts.iter().filter(|s| s.path == path).fold(files.clone(), |t, s| t + "\n" + &s.code);
        if rx!(r"Object\.assign\(\s*(window|globalThis|self)|(window|globalThis|self)\s*\[|defineProperty\(\s*(window|globalThis|self)").is_match(&everything) {
            return;
        }
        let declares = |code: &str, name: &str| {
            Regex::new(&format!(r"\b(?:function\s*\*?|const|let|var|class)\s+{}\b", regex::escape(name))).is_ok_and(|r| r.is_match(code))
        };
        for c in calls.captures_iter(tags) {
            let name = c.get(1).expect("group");
            let (n, at) = (name.as_str(), name.start());
            let inside = scripts.iter().filter(|s| s.module).any(|s| declares(&s.mask, n))
                || (scripts.iter().any(|s| s.module) && self.map.iter().any(|(p, b)| p.ends_with(".js") && declares(b, n) && !scripts.iter().any(|s| s.path == *p)));
            let reachable = scripts.iter().filter(|s| !s.module).any(|s| s.code.contains(n))
                || Regex::new(&format!(r"(?:window|globalThis|self)\s*\.\s*{0}\b|(?m)^\s*{0}\s*=[^=]", regex::escape(n))).is_ok_and(|r| r.is_match(&everything));
            if inside && !reachable {
                self.add(path, line_of(body, at), format!("calls `{n}()` from an on… attribute, but `{n}` lives in a module, where the page cannot see it, so the control throws — add window.{n} = {n}, or use addEventListener"));
            }
        }
    }
}

fn generated(path: &str) -> bool {
    crate::project::is_generated(path) || path.starts_with("pkg/") || path.contains("/pkg/") || path.contains("node_modules/")
}

/// A reference in `from`, as a project path. `None` for anything remote, inline
/// or computed.
fn resolve(from: &str, href: &str) -> Option<String> {
    let h = href.trim().split(['?', '#']).next().unwrap_or("");
    if h.is_empty() || h.starts_with("//") || h.contains("${") || rx!(r"^[A-Za-z][A-Za-z0-9+.-]*:").is_match(h) {
        return None;
    }
    let h = urlencoding::decode(h).map(|c| c.into_owned()).unwrap_or_else(|_| h.into());
    let mut parts: Vec<&str> = if h.starts_with('/') { Vec::new() } else { from.split('/').collect() };
    parts.pop();
    for p in h.split('/') {
        match p {
            "" | "." => {}
            ".." => { parts.pop(); }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn attr(tag: &str, name: &str) -> Option<String> {
    for c in rx!(r#"([A-Za-z_:@][\w:.@-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).captures_iter(tag) {
        if c[1].eq_ignore_ascii_case(name) {
            return c.get(2).or(c.get(3)).or(c.get(4)).map(|m| m.as_str().trim().to_string());
        }
    }
    None
}

fn line_of(s: &str, at: usize) -> usize {
    s.as_bytes()[..at.min(s.len())].iter().filter(|b| **b == b'\n').count() + 1
}

fn leading(s: &str) -> usize {
    s.len() - s.trim_start().len()
}

/// Opening tags, with where each starts.
fn elements(tags: &str) -> Vec<(usize, &str)> {
    rx!(r#"<[A-Za-z](?:[^>"']|"[^"]*"|'[^']*')*>"#).find_iter(tags).map(|m| (m.start(), m.as_str())).collect()
}

/// The page with comments and the insides of scripts and styles blanked, byte
/// for byte, so positions still line up. A tag quoted inside a script is text.
fn blank_html(body: &str) -> String {
    let mut out = body.as_bytes().to_vec();
    let low = body.to_ascii_lowercase();
    let mut blank = |a: usize, b: usize| out[a..b].iter_mut().filter(|c| **c != b'\n').for_each(|c| *c = b' ');
    let mut i = 0;
    while let Some(rel) = low[i..].find('<') {
        let at = i + rel;
        if low[at..].starts_with("<!--") {
            let end = low[at..].find("-->").map_or(low.len(), |e| at + e + 3);
            blank(at, end);
            i = end;
            continue;
        }
        let Some(name) = ["script", "style", "template", "textarea"].into_iter().find(|n| low[at + 1..].starts_with(n)) else {
            i = at + 1;
            continue;
        };
        let open = low[at..].find('>').map_or(low.len(), |e| at + e + 1);
        let end = low[open..].find(&format!("</{name}")).map_or(low.len(), |e| open + e);
        blank(open, end);
        i = end.max(at + 1);
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The code with comments, string contents and regular expressions blanked,
/// byte for byte. Quotes stay, so an import's path can be found again.
fn mask(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    let mut prev = b'(';
    let mut word = 0usize; // start of the word being read
    // Template literals nest: `a ${ `b` } c`. Each entry is the brace depth it resumes at.
    let (mut braces, mut ticks): (usize, Vec<usize>) = (0, Vec::new());
    let blank = |out: &mut Vec<u8>, a: usize, z: usize| {
        for c in &mut out[a..z.min(b.len())] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
    };
    // From just after a backtick or a closing `}`: to the end, or the next `${`.
    let template = |mut i: usize| -> (usize, bool) {
        while i < b.len() {
            match b[i] {
                b'\\' => i += 2,
                b'`' => return (i, true),
                b'$' if b.get(i + 1) == Some(&b'{') => return (i, false),
                _ => i += 1,
            }
        }
        (b.len(), true)
    };
    while i < b.len() {
        let c = b[i];
        match c {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let z = src[i..].find('\n').map_or(b.len(), |e| i + e);
                blank(&mut out, i, z);
                i = z;
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let z = src[i + 2..].find("*/").map_or(b.len(), |e| i + e + 4);
                blank(&mut out, i, z);
                i = z;
                continue;
            }
            b'/' if b"(,=:[!&|?{};+-*%<>~^\n".contains(&prev) || (prev.is_ascii_alphabetic() && matches!(&src[word..i].trim_end(), &"return" | &"typeof" | &"case" | &"in" | &"of" | &"await" | &"yield" | &"void" | &"delete")) => {
                let (mut j, mut class) = (i + 1, false);
                while j < b.len() && b[j] != b'\n' {
                    match b[j] {
                        b'\\' => j += 1,
                        b'[' => class = true,
                        b']' => class = false,
                        b'/' if !class => break,
                        _ => {}
                    }
                    j += 1;
                }
                if j < b.len() && b[j] == b'/' {
                    blank(&mut out, i, j + 1);
                    i = j + 1;
                    prev = b'x';
                    word = i;
                    continue;
                }
            }
            b'"' | b'\'' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != c && b[j] != b'\n' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                blank(&mut out, i + 1, j);
                i = j + 1;
                prev = b'x';
                word = i;
                continue;
            }
            b'`' => {
                let (z, done) = template(i + 1);
                blank(&mut out, i + 1, z);
                if done {
                    i = z + 1;
                    prev = b'x';
                } else {
                    ticks.push(braces);
                    blank(&mut out, z, z + 2);
                    i = z + 2;
                    prev = b'(';
                }
                word = i;
                continue;
            }
            b'{' => braces += 1,
            b'}' => {
                if ticks.last() == Some(&braces) {
                    ticks.pop();
                    let (z, done) = template(i + 1);
                    blank(&mut out, i, z);
                    if done {
                        i = z + 1;
                        prev = b'x';
                    } else {
                        ticks.push(braces);
                        blank(&mut out, z, z + 2);
                        i = z + 2;
                        prev = b'(';
                    }
                    word = i;
                    continue;
                }
                braces = braces.saturating_sub(1);
            }
            _ => {}
        }
        if !c.is_ascii_whitespace() {
            let id = |x: u8| x.is_ascii_alphanumeric() || x == b'_' || x == b'$' || x >= 128;
            if !(id(c) && i > 0 && id(b[i - 1])) {
                word = i;
            }
            prev = c;
        }
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Bracket depth, by position, over masked code.
struct Depths(Vec<(usize, i32)>);

impl Depths {
    fn of(mask: &str) -> Self {
        let (mut d, mut v) = (0, vec![(0, 0)]);
        for (i, c) in mask.bytes().enumerate() {
            match c {
                b'(' | b'[' | b'{' => d += 1,
                b')' | b']' | b'}' => d -= 1,
                _ => continue,
            }
            v.push((i, d));
        }
        Depths(v)
    }
    fn at(&self, pos: usize) -> i32 {
        self.0[self.0.partition_point(|(i, _)| *i < pos).saturating_sub(1)].1
    }
}

fn depth_at(mask: &str, pos: usize) -> i32 {
    Depths::of(&mask[..pos]).at(pos)
}

struct Import {
    from: String,
    line: usize,
    names: Vec<String>,
}

fn imports(code: &str, mask: &str) -> Vec<Import> {
    let mut out = Vec::new();
    // `import a, { b as c } from "x"`, `export { d } from "x"`, `import "x"`.
    let re = rx!(r#"(?m)(?:^|[;}])[ \t]*(?:import\s*(?:([\w$*\s{},]+?)\s*from\s*)?|export\s*(\{[^}]*\}|\*(?:\s*as\s+[\w$]+)?)\s*from\s*)(["'])"#);
    for c in re.captures_iter(mask) {
        let q = c.get(3).expect("group");
        let Some(len) = code[q.end()..].find(q.as_str()) else { continue };
        let clause = c.get(1).or(c.get(2)).map(|m| m.as_str()).unwrap_or("");
        let mut names = Vec::new();
        let (braces, rest) = match (clause.find('{'), clause.rfind('}')) {
            (Some(a), Some(z)) if a < z => (&clause[a + 1..z], format!("{}{}", &clause[..a], &clause[z + 1..])),
            _ => ("", clause.to_string()),
        };
        for n in braces.split(',') {
            let n = n.split_whitespace().next().unwrap_or("");
            if !n.is_empty() && n != "type" {
                names.push(n.to_string());
            }
        }
        // A bare name outside the braces is the default export.
        if c.get(1).is_some() && rest.split(',').any(|p| !p.trim().is_empty() && !p.contains('*')) {
            names.push("default".into());
        }
        let at = c.get(0).expect("match");
        out.push(Import {
            from: code[q.end()..q.end() + len].to_string(),
            line: line_of(mask, at.start() + at.as_str().find(|c: char| c.is_alphabetic()).unwrap_or(0)),
            names,
        });
    }
    out
}

enum Exports {
    Known(HashSet<String>),
    /// Re-exports everything from elsewhere, or uses a shape not read here.
    Unsure,
}

fn exports(mask: &str) -> Exports {
    let mut has = HashSet::new();
    for m in rx!(r"\bexport\b").find_iter(mask) {
        let rest = mask[m.end()..].trim_start();
        if rest.starts_with('*') {
            match rx!(r"^\*\s*as\s+([\w$]+)").captures(rest) {
                Some(c) => { has.insert(c[1].to_string()); }
                None => return Exports::Unsure,
            }
        } else if let Some(list) = rest.strip_prefix('{') {
            for p in list.split('}').next().unwrap_or("").split(',') {
                if let Some(n) = p.split_whitespace().last() {
                    has.insert(n.to_string());
                }
            }
        } else if rest.starts_with("default") {
            has.insert("default".into());
        } else if let Some(c) = rx!(r"^(?:async\s+)?(?:function\s*\*?|class)\s*([\w$]+)").captures(rest) {
            has.insert(c[1].to_string());
        } else if rx!(r"^(const|let|var)\b").is_match(rest) {
            // `export const a = 1, b = 2` can run over several lines. Taking
            // every word up to the next statement can only miss a mistake.
            let end = rx!(r"\n[ \t]*(?:export|import|function|class|const|let|var|async|if|for|window|document)\b").find(rest).map_or(rest.len(), |m| m.start());
            has.extend(rx!(r"[A-Za-z_$][\w$]*").find_iter(&rest[..end]).map(|w| w.as_str().to_string()));
        } else {
            return Exports::Unsure;
        }
    }
    Exports::Known(has)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(files: &[(&str, &str)]) -> Vec<Issue> {
        let files: Vec<_> = files.iter().map(|(p, b)| (p.to_string(), b.to_string())).collect();
        check(&files, |_| None)
    }
    fn says(files: &[(&str, &str)], what: &str) {
        let got = run(files);
        assert!(got.len() == 1 && got[0].message.contains(what), "wanted one \"{what}\", got {got:#?}");
    }

    #[test]
    fn a_script_or_stylesheet_nobody_wrote_is_caught_at_its_line() {
        let html = "<!doctype html>\n<link rel=\"stylesheet\" href=\"css/app.css\">\n<script src='./game.js?v=2'></script>";
        let got = run(&[("index.html", html), ("css/app.css", "")]);
        assert_eq!((got.len(), got[0].line), (1, 3), "{got:?}");
        assert!(got[0].message.contains("game.js"));
    }

    #[test]
    fn an_import_that_cannot_resolve_is_caught_through_the_chain() {
        let page = ("index.html", "<script type=\"module\" src=\"js/main.js\"></script>");
        says(&[page, ("js/main.js", "import { a } from './a.js';\na();"), ("js/a.js", "// needs b\nimport './b.js';\nexport const a = () => 1;")], "./b.js");
        says(&[page, ("js/main.js", "import { Player, Enemy as Foe } from './a.js';"), ("js/a.js", "export class Player {}\nclass Enemy {}")], "\"Enemy\"");
        says(&[page, ("js/main.js", "import Game from './a.js';"), ("js/a.js", "export class Game {}")], "a default export");
        says(&[page, ("js/main.js", "import * as THREE from 'three';")], "import map");
    }

    #[test]
    fn a_module_loaded_as_a_plain_script_is_caught() {
        says(&[("index.html", "<script src=\"app.js\"></script>"), ("app.js", "'use strict';\n\nimport { x } from './x.js';"), ("x.js", "export const x = 1;")], "type=\"module\"");
    }

    #[test]
    fn a_name_declared_twice_is_caught_within_and_across_plain_scripts() {
        says(&[("index.html", "<script>\nconst score = 0;\nfunction a(){ const score = 1; }\nlet score = 2;\n</script>")], "first at line 2");
        says(&[("index.html", "<script src=\"a.js\"></script><script src=\"b.js\"></script>"), ("a.js", "const ctx = 1;"), ("b.js", "const ctx = 2;")], "a.js:1");
        // Modules do not share a scope, and blocks have their own.
        assert_eq!(run(&[("index.html", "<script type=module src=\"a.js\"></script><script type=module src=\"b.js\"></script>"), ("a.js", "const ctx = 1;"), ("b.js", "const ctx = 2; { const ctx = 3; } for (const ctx of []) {}")]), vec![]);
    }

    #[test]
    fn a_button_calling_into_a_module_is_caught() {
        let page = "<button onclick=\"startGame()\">Go</button>\n<script type=\"module\">\nfunction startGame() {}\n</script>";
        says(&[("index.html", page)], "window.startGame");
        assert_eq!(run(&[("index.html", &page.replace("startGame() {}", "startGame() {}\nwindow.startGame = startGame;"))]), vec![]);
        assert_eq!(run(&[("index.html", &page.replace(" type=\"module\"", ""))]), vec![]);
        says(&[("index.html", "<button onclick='go(1)'>Go</button><script type=\"module\" src=\"m.js\"></script>"), ("m.js", "export const go = n => n;")], "window.go");
    }

    #[test]
    fn correct_projects_are_left_alone() {
        let ok: &[&[(&str, &str)]] = &[
            // Every ordinary way to import and export.
            &[("index.html", "<script type=\"module\" src=\"/js/main.js\"></script><script type=\"application/json\" id=\"d\">{}</script>"),
              ("js/main.js", "import D, { a, b as bee, type T } from \"./lib/x.js\"; import * as all from './lib/x.js';\nimport './side.js'\nexport { c } from './lib/y.js';\nconst later = () => import('./gone.js').catch(() => {});\nD(a, bee, all);"),
              ("js/lib/x.js", "export const a = 1,\n  b = 2;\nexport default function () {}\nexport { T } from './y.js';"),
              ("js/lib/y.js", "export * from './z.js';"), ("js/lib/z.js", "export let c = { d: 1 }; class T {} export { T };"), ("js/side.js", "")],
            // Text that only looks like code.
            &[("index.html", "<!-- <script src=\"old.js\"></script> -->\n<script>\nconst s = '<script src=\"no.js\"><\\/script>';\nconst t = `\nimport { x } from './no.js';\nconst s = ${ `const s = 1;` }\n`;\n/* const s = 2;\nimport q from './q.js' */\nconst r = /[`'\"]const s/;\nif (s) { let t = 1; }\n</script>")],
            // Remote, inline and computed references are other checks' business.
            &[("index.html", "<script src=\"https://x.test/a.js\"></script><link rel=\"icon\" href=\"data:,\"><link rel=\"stylesheet\" href=\"//x.test/a.css\"><link rel=manifest href=manifest.json>")],
            // An import map names its own libraries; so does a build step.
            &[("index.html", "<script type=\"importmap\">{\"imports\":{\"three\":\"./vendor/three/three.module.js\"}}</script><script type=\"module\" src=\"g.js\"></script>"),
              ("g.js", "import * as THREE from 'three';\nimport { W } from './vendor/three/w.js';")],
            &[("package.json", "{\"scripts\":{\"dev\":\"vite\"}}"), ("index.html", "<script type=\"module\" src=\"/src/main.jsx\"></script><script src=x.js></script>")],
            &[("index.html", "<script type=\"module\">import init from './pkg/app.js'; await init();</script>")],
            // Handlers that do resolve.
            &[("index.html", "<button onclick=\"alert(1)\">a</button><button onclick=\"this.remove()\">b</button><button onclick=\"go()\">c</button><script type=\"module\">const go = () => {}; Object.assign(window, { go });</script>")],
            &[("index.html", "<a onclick=\"return go()\">c</a><script>function go(){}</script><script type=\"module\">import './x.js'; function go(){}</script>"), ("x.js", "")],
            &[("sub/page.html", "<script src=\"../app.js\"></script><script src=\"b%20c.js\"></script>"), ("app.js", ""), ("sub/b c.js", "")],
            &[("index.html", "<script>let a = 1\nlet b = a / 2\nlet c = b / 3\n</script>")],
        ];
        for (n, files) in ok.iter().enumerate() {
            assert_eq!(run(files), vec![], "project {n}");
        }
    }

    #[test]
    fn the_shipped_starters_are_wired_correctly() {
        for kind in ["game3d", "rustwasm", "zigwasm"] {
            let id = format!("test-{}", uuid::Uuid::new_v4());
            let root = crate::project::files_dir(&id);
            crate::engines::scaffold(kind, "Demo", &root, &[]).unwrap();
            let files: Vec<_> = crate::project::list_files(&id).into_iter()
                .filter(|f| f.is_text && !crate::project::is_generated(&f.path))
                .map(|f| { let b = crate::project::read_file(&id, &f.path).unwrap(); (f.path, b) }).collect();
            assert_eq!(check(&files, |p| crate::project::read_file(&id, p).ok()), vec![], "{kind}");
            let _ = std::fs::remove_dir_all(crate::project::dir(&id));
        }
    }

    #[test]
    fn only_what_a_turn_broke_is_its_to_fix() {
        let old = run(&[("index.html", "<script src=\"a.js\"></script>")]);
        let now = run(&[("index.html", "<p>\n<script src=\"a.js\"></script><script src=\"b.js\"></script>")]);
        let new = new_since(&old, now);
        assert!(new.len() == 1 && new[0].message.contains("b.js"), "{new:?}");
    }

    /// Every published module in a folder, each loaded as a page would. All of
    /// it is code that runs, so anything reported is a false alarm.
    ///   VIBE_CORPUS=/path/to/node_modules cargo test --lib published_code -- --ignored --nocapture
    #[test]
    #[ignore = "needs a folder of real packages in VIBE_CORPUS"]
    fn published_code_raises_no_false_alarms() {
        let root = std::path::PathBuf::from(std::env::var("VIBE_CORPUS").expect("VIBE_CORPUS"));
        let (mut n, mut bad) = (0, Vec::new());
        for f in walkdir::WalkDir::new(&root).into_iter().flatten() {
            let rel = f.path().strip_prefix(&root).unwrap().to_string_lossy().to_string();
            if !(rel.ends_with(".js") || rel.ends_with(".mjs")) || f.metadata().unwrap().len() > 500_000 {
                continue;
            }
            let Ok(body) = std::fs::read_to_string(f.path()) else { continue };
            let m = mask(&body);
            assert_eq!(m.len(), body.len(), "{rel}");
            let esm = !imports(&body, &m).is_empty() || !matches!(exports(&m), Exports::Known(h) if h.is_empty());
            // Node's own resolution (folders, missing extensions) is not a browser's.
            let browserish = imports(&body, &m).iter().all(|i| !i.from.starts_with('.') || i.from.ends_with("js"));
            if !browserish {
                continue;
            }
            n += 1;
            let kind = if esm { " type=\"module\"" } else { "" };
            let page = format!("<!-- importmap --><script{kind} src=\"{rel}\"></script>");
            for i in check(&[("index.html".into(), page)], |p| std::fs::read_to_string(root.join(p)).ok()) {
                bad.push(format!("{}:{} {}", i.path, i.line, i.message));
            }
        }
        bad.sort();
        bad.dedup();
        println!("{n} scripts, {} reports", bad.len());
        bad.iter().take(40).for_each(|b| println!("  {b}"));
    }

    #[test]
    fn letters_that_grow_when_lowercased_do_not_move_the_end_of_a_script() {
        // A capital dotted I takes two bytes, and three once lowercased.
        let page = format!("<script>const city = '{}';</script>", "\u{130}".repeat(12));
        assert!(run(&[("index.html", &page)]).is_empty());
    }
}
