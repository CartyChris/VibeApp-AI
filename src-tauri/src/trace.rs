//! What a run actually did: every model call and tool call, nested, timed and
//! priced, plus plain checks for the ways a run goes wrong.
//!
//! The checks are local and free. A critic that costs money gets turned off.
//! Nothing here leaves the machine, and no credential reaches it: it sees the
//! same text the chat shows.

use crate::providers::TokenUsage;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

const KEEP: usize = 40;
const MAX_TEXT: usize = 4_000;
const MAX_REASONING: usize = 6_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Span {
    pub id: u64,
    pub parent: u64,
    pub name: String,
    /// "llm", "tool" or "step".
    pub kind: String,
    /// Milliseconds from the start of the run.
    pub at: u64,
    pub ms: u64,
    pub open: bool,
    pub usage: TokenUsage,
    pub cost: f64,
    pub ctx_chars: usize,
    pub error: String,
    pub text: String,
    pub reasoning: String,
    /// Lengths before the text above was cut for storage.
    pub text_len: usize,
    pub reasoning_len: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub project: String,
    pub at: String,
    pub ms: u64,
    /// "running", "done", "failed" or "stopped".
    pub outcome: String,
    pub detail: String,
    pub spans: Vec<Span>,
    #[serde(skip)]
    began: Option<Instant>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Flag {
    pub id: &'static str,
    /// "high" or "warn".
    pub sev: &'static str,
    pub msg: String,
}

#[derive(Clone)]
struct Ctx {
    run: String,
    parent: u64,
    kind: String,
    project: String,
}

tokio::task_local! {
    static CTX: Ctx;
}

static RUNS: Mutex<Option<Vec<Run>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn path() -> std::path::PathBuf {
    crate::state::data_root().join("traces.json")
}

fn with<T>(f: impl FnOnce(&mut Vec<Run>) -> T) -> Option<T> {
    let mut g = RUNS.lock().ok()?;
    let runs = g.get_or_insert_with(|| {
        let mut v: Vec<Run> = std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // Anything still running when the app quit did not finish.
        for r in v.iter_mut().filter(|r| r.outcome == "running") {
            r.outcome = "stopped".into();
        }
        v
    });
    Some(f(runs))
}

fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut i = max;
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    s[..i].to_string()
}

/// Run `fut` as one traced run. Every model call inside it is recorded.
/// `fut` returns the outcome, so a run cannot end without saying how.
pub async fn run<F>(id: &str, kind: &str, title: &str, project: &str, fut: F)
where
    F: std::future::Future<Output = (String, String)>,
{
    let run = Run {
        id: id.into(),
        kind: kind.into(),
        title: clip(title.lines().find(|l| !l.trim().is_empty()).unwrap_or(kind).trim(), 80),
        project: project.into(),
        at: crate::project::now(),
        outcome: "running".into(),
        began: Some(Instant::now()),
        ..Default::default()
    };
    with(|v| {
        v.push(run);
        let extra = v.len().saturating_sub(KEEP);
        v.drain(..extra);
    });
    let ctx = Ctx { run: id.into(), parent: 0, kind: kind.into(), project: project.into() };
    // Boxed: a turn's future is large, and this nests it one level deeper.
    let (outcome, detail) = CTX.scope(ctx, Box::pin(fut)).await;
    let saved = with(|v| {
        if let Some(r) = v.iter_mut().find(|r| r.id == id) {
            r.ms = r.began.map(|b| b.elapsed().as_millis() as u64).unwrap_or(0);
            r.outcome = outcome;
            r.detail = clip(&detail, 400);
        }
        serde_json::to_vec(&*v).ok()
    });
    // Atomically: a half-written file would lose every run in it.
    if let Some(Some(bytes)) = saved {
        let tmp = path().with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(tmp, path());
        }
    }
}

/// Trace a small one-call job under its own run.
pub async fn small<T>(kind: &str, title: &str, project: &str, fut: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    let id = uuid::Uuid::new_v4().to_string();
    let mut got = Err("The run was dropped.".to_string());
    let slot = &mut got;
    run(&id, kind, title, project, async move {
        *slot = fut.await;
        match slot {
            Ok(_) => ("done".into(), String::new()),
            Err(e) => ("failed".into(), e.clone()),
        }
    })
    .await;
    got
}

/// A named step inside the current run; calls made in `fut` nest under it.
pub async fn step<T>(name: &str, fut: impl std::future::Future<Output = T>) -> T {
    let Some(id) = start(name, "step", 0) else { return fut.await };
    let ctx = CTX.with(|c| Ctx { parent: id, ..c.clone() });
    let out = CTX.scope(ctx, fut).await;
    end(Some(id), Outcome::default());
    out
}

/// The kind and project of whatever is running now.
pub fn whose() -> (String, String) {
    CTX.try_with(|c| (c.kind.clone(), c.project.clone())).unwrap_or_else(|_| ("other".into(), String::new()))
}

/// Open a span. `None` outside a run, which makes the matching `end` a no-op.
pub fn start(name: &str, kind: &str, ctx_chars: usize) -> Option<u64> {
    let c = CTX.try_with(|c| c.clone()).ok()?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    with(|v| {
        let r = v.iter_mut().find(|r| r.id == c.run)?;
        let at = r.began.map(|b| b.elapsed().as_millis() as u64).unwrap_or(0);
        r.spans.push(Span {
            id, parent: c.parent, name: name.into(), kind: kind.into(), at, open: true, ctx_chars,
            ..Default::default()
        });
        Some(())
    })?;
    Some(id)
}

#[derive(Default)]
pub struct Outcome<'a> {
    pub usage: TokenUsage,
    pub cost: f64,
    pub text: &'a str,
    pub reasoning: &'a str,
    pub error: Option<String>,
}

/// Close a span by id. Parallel calls end in any order, so a stack would close
/// the wrong one.
pub fn end(id: Option<u64>, o: Outcome) {
    let Some(id) = id else { return };
    with(|v| {
        for r in v.iter_mut() {
            let now = r.began.map(|b| b.elapsed().as_millis() as u64).unwrap_or(0);
            if let Some(s) = r.spans.iter_mut().find(|s| s.id == id && s.open) {
                s.open = false;
                s.ms = now.saturating_sub(s.at);
                s.usage = o.usage;
                s.cost = o.cost;
                s.text_len = o.text.len();
                s.reasoning_len = o.reasoning.len();
                s.text = clip(o.text, MAX_TEXT);
                s.reasoning = clip(o.reasoning, MAX_REASONING);
                s.error = o.error.unwrap_or_default();
                return;
            }
        }
    });
}

fn shingles(t: &str) -> HashSet<String> {
    let w: Vec<String> = t.split_whitespace().map(|x| x.to_lowercase()).collect();
    w.windows(5).map(|x| x.join(" ")).collect()
}

fn alike(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    let both = a.intersection(b).count() as f64;
    let all = (a.len() + b.len()) as f64 - both;
    if all == 0.0 { 0.0 } else { both / all }
}

/// Ways this run looks wrong, worst first, each saying why.
pub fn flags(r: &Run) -> Vec<Flag> {
    let mut out = Vec::new();
    let llm: Vec<&Span> = r.spans.iter().filter(|s| s.kind == "llm" && !s.open).collect();

    // Going in circles. Guarded on raw length, never on how many distinct
    // phrases there are: repetitive text has few, and that is what this is for.
    let body: Vec<&str> = llm
        .iter()
        .map(|s| if s.reasoning.is_empty() { s.text.as_str() } else { s.reasoning.as_str() })
        .collect();
    let sh: Vec<_> = body.iter().map(|t| shingles(t)).collect();
    'outer: for i in 0..llm.len() {
        for j in i + 1..llm.len() {
            let sim = alike(&sh[i], &sh[j]);
            // Arena entries and reviewers answer the same question on purpose.
            if llm[i].name == llm[j].name && body[i].len() > 200 && sim > 0.62 {
                out.push(Flag { id: "circular", sev: "high", msg: format!(
                    "Calls {} and {} are {:.0}% the same text. The model is repeating itself instead of making progress.",
                    i + 1, j + 1, sim * 100.0) });
                break 'outer;
            }
        }
    }
    // One reply stuck in a loop.
    for (i, t) in body.iter().enumerate() {
        let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| l.len() > 30).collect();
        let mut run = 1;
        let mut worst = 1;
        for w in lines.windows(2) {
            run = if w[0] == w[1] { run + 1 } else { 1 };
            worst = worst.max(run);
        }
        if worst >= 4 {
            out.push(Flag { id: "stuck", sev: "high", msg: format!(
                "Call {} wrote the same line {worst} times in a row. Small models get stuck like this; try a lower temperature or a larger model.", i + 1) });
        }
    }
    for (i, s) in llm.iter().enumerate() {
        if !s.error.is_empty() {
            continue;
        }
        if s.usage.reasoning_tokens.max(s.reasoning_len as u64 / 4) > 2_000 && s.text_len < 200 {
            out.push(Flag { id: "all-thought", sev: "high", msg: format!(
                "Call {} spent its output thinking and wrote almost no answer. Lower the reasoning effort.", i + 1) });
        } else if s.usage.completion_tokens > 150 && s.text_len < 40 {
            out.push(Flag { id: "empty", sev: "high", msg: format!(
                "Call {} used {} output tokens and returned almost nothing.", i + 1, s.usage.completion_tokens) });
        }
    }
    // Only between calls to the same model under the same step: a planner
    // followed by a builder is meant to have a different prompt.
    for w in llm.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a.name == b.name && a.parent == b.parent && a.ctx_chars > 8_000
            && (b.ctx_chars as f64) < a.ctx_chars as f64 * 0.35
        {
            out.push(Flag { id: "context-drop", sev: "high", msg: format!(
                "The prompt shrank from {} to {} characters between two calls. Earlier context was probably lost.",
                a.ctx_chars, b.ctx_chars) });
            break;
        }
    }
    let errors = r.spans.iter().filter(|s| !s.error.is_empty()).count();
    if errors >= 3 {
        out.push(Flag { id: "errors", sev: "high", msg: format!(
            "{errors} calls failed. Trying again is unlikely to change that.") });
    }
    let (total, think) = llm.iter().fold((0, 0), |(a, b), s| (a + s.usage.completion_tokens, b + s.usage.reasoning_tokens));
    if total > 3_000 && think * 10 > total * 7 {
        out.push(Flag { id: "thinking", sev: "warn", msg: format!(
            "{}% of the output tokens were thinking. A lower reasoning effort would cost less.", think * 100 / total) });
    }
    let read: u64 = llm.iter().map(|s| s.usage.prompt_tokens).sum();
    let cached: u64 = llm.iter().map(|s| s.usage.cached_tokens).sum();
    let paid: f64 = llm.iter().map(|s| s.cost).sum();
    if llm.len() >= 3 && read > 60_000 && cached == 0 && paid > 0.0 {
        out.push(Flag { id: "uncached", sev: "warn", msg:
            "Nothing was read from the provider's cache across several calls, so the same prompt was paid for each time.".into() });
    }
    out.sort_by_key(|f| f.sev != "high");
    out
}

/// A run in a list: no text, just the shape.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub at: String,
    pub ms: u64,
    pub outcome: String,
    pub detail: String,
    pub calls: usize,
    pub tools: usize,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub answer_tokens: u64,
    pub reasoning_tokens: u64,
    pub cost: f64,
    pub flags: Vec<Flag>,
}

pub fn summary(r: &Run) -> Summary {
    let sum = |f: fn(&Span) -> u64| r.spans.iter().map(f).sum::<u64>();
    let reasoning = sum(|s| s.usage.reasoning_tokens);
    Summary {
        id: r.id.clone(), kind: r.kind.clone(), title: r.title.clone(), at: r.at.clone(),
        ms: r.ms, outcome: r.outcome.clone(), detail: r.detail.clone(),
        calls: r.spans.iter().filter(|s| s.kind == "llm").count(),
        tools: r.spans.iter().filter(|s| s.kind == "tool").count(),
        prompt_tokens: sum(|s| s.usage.prompt_tokens),
        cached_tokens: sum(|s| s.usage.cached_tokens),
        answer_tokens: sum(|s| s.usage.completion_tokens).saturating_sub(reasoning),
        reasoning_tokens: reasoning,
        cost: r.spans.iter().map(|s| s.cost).sum(),
        flags: flags(r),
    }
}

/// How well the money was spent, over the runs that build things.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Metrics {
    pub runs: usize,
    pub done: usize,
    /// Everything spent, over the runs that worked. Failed ones cost money too.
    pub per_done: Option<f64>,
    pub wasted: f64,
    pub first_try: Option<f64>,
    pub cache_hit: Option<f64>,
}

pub fn metrics(runs: &[Run]) -> Metrics {
    let work: Vec<&Run> = runs
        .iter()
        .filter(|r| matches!(r.kind.as_str(), "chat" | "swarm") && r.outcome != "running")
        .collect();
    let cost = |r: &Run| r.spans.iter().map(|s| s.cost).sum::<f64>();
    let done: Vec<&&Run> = work.iter().filter(|r| r.outcome == "done").collect();
    let all: f64 = work.iter().map(|r| cost(r)).sum();
    let good: f64 = done.iter().map(|r| cost(r)).sum();
    let first = done.iter().filter(|r| r.spans.iter().filter(|s| s.kind == "llm").count() == 1).count();
    let read: u64 = work.iter().flat_map(|r| &r.spans).map(|s| s.usage.prompt_tokens).sum();
    let hit: u64 = work.iter().flat_map(|r| &r.spans).map(|s| s.usage.cached_tokens).sum();
    Metrics {
        runs: work.len(),
        done: done.len(),
        per_done: (!done.is_empty()).then(|| all / done.len() as f64),
        wasted: all - good,
        first_try: (!done.is_empty()).then(|| first as f64 / done.len() as f64),
        cache_hit: (read > 0).then(|| hit as f64 / read as f64),
    }
}

pub fn list(project: &str) -> (Vec<Summary>, Metrics) {
    with(|v| {
        let mine: Vec<Run> = v.iter().filter(|r| project.is_empty() || r.project == project).cloned().collect();
        (mine.iter().rev().map(summary).collect(), metrics(&mine))
    })
    .unwrap_or_default()
}

pub fn get(id: &str) -> Option<Run> {
    with(|v| v.iter().find(|r| r.id == id).cloned()).flatten()
}

/// A deleted project takes its runs with it: they hold its text.
pub fn forget(project: &str) {
    if let Some(Ok(bytes)) = with(|v| {
        v.retain(|r| r.project != project);
        serde_json::to_vec(&*v)
    }) {
        let _ = std::fs::write(path(), bytes);
    }
}

pub fn clear() {
    with(|v| v.retain(|r| r.outcome == "running"));
    let _ = std::fs::remove_file(path());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(text: &str) -> Span {
        Span { kind: "llm".into(), name: "m".into(), text: text.into(), text_len: text.len(), ..Default::default() }
    }
    fn has(r: &Run, id: &str) -> bool {
        flags(r).iter().any(|f| f.id == id)
    }
    fn words(seed: usize, n: usize) -> String {
        (0..n).map(|i| format!("w{}", (seed * 7919 + i * 31) % 9973)).collect::<Vec<_>>().join(" ")
    }
    fn of(spans: Vec<Span>) -> Run {
        Run { spans, ..Default::default() }
    }

    #[test]
    fn repeating_the_same_thought_is_circular_and_varied_work_is_not() {
        let t = words(1, 80);
        assert!(has(&of(vec![call(&t), call(&t)]), "circular"));
        assert!(!has(&of(vec![call(&words(1, 80)), call(&words(2, 80))]), "circular"));
        // The trap: very repetitive text has almost no distinct phrases.
        let loopy = "the same five words again ".repeat(40);
        assert!(has(&of(vec![call(&loopy), call(&loopy)]), "circular"));
        // Short, alike replies prove nothing.
        assert!(!has(&of(vec![call("done and dusted now friend ok"), call("done and dusted now friend ok")]), "circular"));
        // Two models given the same question are supposed to agree.
        let mut other = call(&t);
        other.name = "n".into();
        assert!(!has(&of(vec![call(&t), other]), "circular"));
    }

    #[test]
    fn a_reply_stuck_on_one_line_is_caught_and_ordinary_code_is_not() {
        let bad = "const value = computeTheThing(index);\n".repeat(6);
        assert!(has(&of(vec![call(&bad)]), "stuck"));
        let good = "}\n}\n}\n}\n}\nconst value = computeTheThing(index);\nconst other = computeTheOther(index);\n";
        assert!(!has(&of(vec![call(good)]), "stuck"));
    }

    #[test]
    fn paying_for_nothing_is_flagged_and_a_short_honest_answer_is_not() {
        let mut empty = call("ok");
        empty.usage.completion_tokens = 900;
        assert!(has(&of(vec![empty]), "empty"));
        let mut mused = call("ok");
        mused.usage.completion_tokens = 5_000;
        mused.usage.reasoning_tokens = 4_900;
        assert!(has(&of(vec![mused]), "all-thought"));
        let mut fine = call("Yes.");
        fine.usage.completion_tokens = 3;
        assert!(flags(&of(vec![fine])).is_empty());
    }

    #[test]
    fn losing_the_prompt_is_flagged_but_a_planner_then_a_builder_is_not() {
        let mut a = call("x");
        a.ctx_chars = 40_000;
        let mut b = call("y");
        b.ctx_chars = 5_000;
        assert!(has(&of(vec![a.clone(), b.clone()]), "context-drop"));
        b.name = "another-model".into();
        assert!(!has(&of(vec![a.clone(), b]), "context-drop"));
        let mut c = call("z");
        c.ctx_chars = 30_000;
        assert!(!has(&of(vec![a, c]), "context-drop"));
    }

    #[test]
    fn three_failures_are_a_pattern_and_two_are_not() {
        let mut bad = call("");
        bad.error = "503".into();
        assert!(has(&of(vec![bad.clone(), bad.clone(), bad.clone()]), "errors"));
        assert!(!has(&of(vec![bad.clone(), bad]), "errors"));
    }

    #[test]
    fn cost_per_finished_task_includes_what_the_failures_cost() {
        let run = |outcome: &str, costs: &[f64]| Run {
            kind: "chat".into(), outcome: outcome.into(),
            spans: costs.iter().map(|c| Span { cost: *c, kind: "llm".into(), ..Default::default() }).collect(),
            ..Default::default()
        };
        let m = metrics(&[run("done", &[1.0]), run("done", &[1.0, 1.0]), run("failed", &[3.0]), run("running", &[9.0])]);
        assert_eq!((m.runs, m.done), (3, 2));
        assert_eq!(m.per_done, Some(3.0), "six dollars for two finished tasks");
        assert_eq!(m.wasted, 3.0);
        assert_eq!(m.first_try, Some(0.5));
        assert_eq!(metrics(&[]).per_done, None, "nothing finished is not free");
    }

    #[tokio::test]
    async fn parallel_calls_end_out_of_order_and_keep_their_own_numbers() {
        let id = "trace-test-run";
        with(|v| v.push(Run { id: id.into(), outcome: "running".into(), began: Some(Instant::now()), ..Default::default() }));
        let ctx = Ctx { run: id.into(), parent: 0, kind: "chat".into(), project: "p".into() };
        CTX.scope(ctx, async {
            step("outer", async {
                let a = start("a", "llm", 1);
                let b = start("b", "llm", 2);
                end(a, Outcome { cost: 1.0, ..Default::default() });
                end(b, Outcome { cost: 2.0, ..Default::default() });
            })
            .await;
        })
        .await;
        let r = get(id).unwrap();
        with(|v| v.retain(|r| r.id != id));
        let find = |n: &str| r.spans.iter().find(|s| s.name == n).unwrap().clone();
        assert_eq!((find("a").cost, find("b").cost), (1.0, 2.0));
        assert_eq!(find("a").parent, find("outer").id, "nested under the step");
        assert_eq!(find("b").parent, find("outer").id);
        assert!(r.spans.iter().all(|s| !s.open));
    }

    #[test]
    fn outside_a_run_nothing_is_recorded() {
        assert!(start("x", "llm", 0).is_none());
        end(None, Outcome::default());
    }
}
