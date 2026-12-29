//! Long runs: a list of goals, worked through one at a time, where the app
//! decides what has passed.
//!
//! A model asked whether its own work is finished says yes. So it is never
//! asked. Every goal starts failing, and only `judge` can change that, from
//! things that were counted: errors the preview reported, edits that did not
//! apply, earlier goals that broke, and a score from a second model that was
//! shown the code and not the first one's account of it.
//!
//! The list is kept outside the project's files, where nothing a model writes
//! can reach it.

use crate::staging::Mark;
use serde::{Deserialize, Serialize};

pub const MAX_GOALS: usize = 20;
pub const MAX_ATTEMPTS: u32 = 3;
pub const PASS_SCORE: u32 = 80;
const KEEP_CHECKPOINTS: usize = 12;
const KEEP_LOG: usize = 200;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Goal {
    pub id: u32,
    pub title: String,
    /// What a person would do, and see, if this works.
    pub done_when: String,
    /// 1 is needed before anything else is worth building.
    pub priority: u32,
    pub passes: bool,
    pub attempts: u32,
    /// Why the last attempt did not pass.
    pub note: String,
}

impl Goal {
    pub fn blocked(&self) -> bool {
        !self.passes && self.attempts >= MAX_ATTEMPTS
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LogEntry {
    pub at: String,
    /// "plan", "pass", "fail", "blocked" or "restore".
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Checkpoint {
    /// 0 is the project as it was before the run.
    pub goal: u32,
    pub title: String,
    pub at: String,
    pub mark: Mark,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub request: String,
    pub goals: Vec<Goal>,
    pub log: Vec<LogEntry>,
    pub checkpoints: Vec<Checkpoint>,
}

/// What was observed after an attempt. Nothing here is the builder's opinion.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Evidence {
    /// The turn never finished, or failed.
    pub incomplete: bool,
    /// Distinct errors the running preview reported.
    pub runtime_errors: Vec<String>,
    /// The preview rendered nothing.
    pub blank: bool,
    /// Edits that could not be applied, and files that do not parse.
    pub op_errors: Vec<String>,
    /// What a playtest saw that is not an error. For the judge to weigh.
    pub play_notes: Vec<String>,
}

impl Evidence {
    /// Appended to what the judge reads.
    pub fn observed(&self) -> String {
        if self.play_notes.is_empty() {
            return String::new();
        }
        let lines: String = self.play_notes.iter().take(6).map(|n| format!("- {}\n", n.chars().take(300).collect::<String>())).collect();
        format!("\nA playtest observed:\n{lines}")
    }

    /// A failure plain enough that no second opinion is worth paying for.
    pub fn failure(&self) -> Option<String> {
        let list = |v: &[String]| v.iter().take(3).map(|s| s.chars().take(200).collect::<String>()).collect::<Vec<_>>().join("; ");
        if self.incomplete {
            return Some("The reply was never finished.".into());
        }
        if !self.runtime_errors.is_empty() {
            return Some(format!("{} error(s) when it ran: {}", self.runtime_errors.len(), list(&self.runtime_errors)));
        }
        if self.blank {
            return Some("The app showed a blank screen.".into());
        }
        if !self.op_errors.is_empty() {
            return Some(format!("{} edit(s) did not apply or broke a file: {}", self.op_errors.len(), list(&self.op_errors)));
        }
        None
    }
}

/// A second model's reading of the code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Opinion {
    pub score: Option<u32>,
    /// Goals that used to pass and it says no longer do.
    pub regressed: Vec<u32>,
    pub why: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Verdict {
    pub passed: bool,
    pub note: String,
    pub blocked: bool,
}

/// The whole decision. Every condition has to hold.
pub fn verdict(ev: &Evidence, op: Option<&Opinion>) -> (bool, String) {
    if let Some(why) = ev.failure() {
        return (false, why);
    }
    let Some(op) = op else { return (false, "Nothing has checked it yet.".into()) };
    if !op.regressed.is_empty() {
        let ids = op.regressed.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
        return (false, format!("It broke something that worked (goal {ids}). {}", op.why));
    }
    match op.score {
        // A judge that gave no number has not judged.
        None => (false, "The check did not give a score.".into()),
        Some(n) if n < PASS_SCORE => (false, format!("Scored {n} of 100. {}", op.why)),
        Some(_) => (true, String::new()),
    }
}

fn path(pid: &str) -> std::path::PathBuf {
    crate::project::dir(pid).join("goals.json")
}

pub fn load(pid: &str) -> Book {
    std::fs::read_to_string(path(pid)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(pid: &str, b: &Book) -> anyhow::Result<()> {
    let tmp = path(pid).with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(b)?)?;
    std::fs::rename(tmp, path(pid))?;
    Ok(())
}

impl Book {
    pub fn next(&self) -> Option<&Goal> {
        self.goals.iter().filter(|g| !g.passes && !g.blocked()).min_by_key(|g| (g.priority, g.id))
    }

    pub fn say(&mut self, kind: &str, text: impl Into<String>) {
        self.log.push(LogEntry { at: crate::project::now(), kind: kind.into(), text: text.into() });
        let extra = self.log.len().saturating_sub(KEEP_LOG);
        self.log.drain(..extra);
    }

    pub fn keep(&mut self, goal: u32, title: &str, mark: Mark) {
        self.checkpoints.push(Checkpoint { goal, title: title.into(), at: crate::project::now(), mark });
        // The one from before the run is kept, whatever else is let go.
        while self.checkpoints.len() > KEEP_CHECKPOINTS {
            self.checkpoints.remove(1);
        }
    }

    /// Record an attempt. This is the only place a goal can start passing.
    pub fn judge(&mut self, id: u32, ev: &Evidence, op: Option<&Opinion>) -> Option<Verdict> {
        let (passed, note) = verdict(ev, op);
        let g = self.goals.iter_mut().find(|g| g.id == id)?;
        g.attempts += 1;
        g.passes = passed;
        g.note = note.clone();
        let (title, blocked, tries) = (g.title.clone(), g.blocked(), g.attempts);
        for r in op.iter().flat_map(|o| &o.regressed) {
            if let Some(old) = self.goals.iter_mut().find(|g| g.id == *r && g.id != id) {
                old.passes = false;
                old.note = format!("Broken while working on \u{201c}{title}\u{201d}.");
            }
        }
        if passed {
            self.say("pass", title);
        } else {
            self.say(if blocked { "blocked" } else { "fail" }, format!("{title} (attempt {tries}): {note}"));
        }
        Some(Verdict { passed, note, blocked })
    }

    /// The user's own edits. Changing what a goal means makes it unproven.
    pub fn edit(&mut self, next: Vec<Goal>) {
        let mut id = self.goals.iter().map(|g| g.id).max().unwrap_or(0);
        self.goals = next
            .into_iter()
            .filter(|g| !g.title.trim().is_empty())
            .take(MAX_GOALS)
            .map(|g| {
                let same = self.goals.iter().find(|o| o.id == g.id && o.title == g.title && o.done_when == g.done_when);
                match same {
                    Some(o) => Goal { priority: g.priority, ..o.clone() },
                    None => {
                        let known = g.id > 0 && self.goals.iter().any(|o| o.id == g.id);
                        if !known {
                            id += 1;
                        }
                        Goal {
                            id: if known { g.id } else { id },
                            title: g.title, done_when: g.done_when, priority: g.priority.max(1),
                            ..Default::default()
                        }
                    }
                }
            })
            .collect();
    }

    /// What the next turn is told: where things stand, what not to touch, and
    /// exactly one job.
    pub fn brief(&self) -> Option<(u32, String)> {
        let g = self.next()?;
        let done: Vec<&Goal> = self.goals.iter().filter(|g| g.passes).collect();
        let mut s = format!(
            "# Progress\n\n{} of {} goals pass. The whole project: {}\n",
            done.len(), self.goals.len(), self.request.trim()
        );
        let recent: Vec<&LogEntry> = self.log.iter().rev().filter(|l| l.kind == "pass").take(6).collect();
        if !recent.is_empty() {
            s.push_str("\nFinished recently. Do not redo any of this:\n");
            for l in recent.iter().rev() {
                s.push_str(&format!("- {}\n", l.text));
            }
        }
        if !done.is_empty() {
            s.push_str("\nThese work now. Do not break them:\n");
            for d in &done {
                s.push_str(&format!("- [{}] {}\n", d.id, d.title));
            }
        }
        s.push_str(&format!(
            "\n# Your one job: {}\n\nDone when: {}\n\nDo this and nothing else. Attempting several goals \
             at once is the most common way these runs fail: room runs out halfway and everything is \
             left half-built.\n",
            g.title, g.done_when
        ));
        if g.attempts > 0 {
            s.push_str(&format!(
                "\nThis has been tried {} time{} and did not pass. Last time: {}\nTry a different approach.\n",
                g.attempts, if g.attempts == 1 { "" } else { "s" }, g.note
            ));
        }
        s.push_str(
            "\n# Rules\n\n1. You do not decide whether a goal passes. The app runs the result and decides.\n\
             2. You may never change, drop or weaken a goal. If one is hard, that is information, not a \
             reason to redefine it.\n\
             3. Do not say something works unless it does. Saying so falsely is the most damaging thing you \
             can do here, because every later step trusts it.\n\
             4. If you cannot do it, change nothing and say why.\n",
        );
        Some((g.id, s))
    }
}

pub const PLANNER: &str = "You turn a request for an app into a short list of goals that can each be checked by a \
person using the app. Output only the list, in the format asked for.";

pub fn plan_request(request: &str, map: &str) -> String {
    format!(
        "Request: {}\n\nWhat exists already:\n{}\n\n\
         Write 6 to 16 goals that together mean the request is finished. Include the dull ones a \
         developer would forget: empty states, error handling, small screens, saving, pausing.\n\n\
         Each is three lines, with a blank line between goals and nothing else:\n\n\
         GOAL: a few words\n\
         DONE WHEN: what a person would do and see. \"With the network off, the app shows a message \
         instead of a blank screen\", never \"handles errors well\".\n\
         PRIORITY: 1 if nothing else is worth building without it, 2 for the rest, 3 for polish\n",
        request.trim(), map
    )
}

/// A value after `LABEL:`, however the model dressed it up.
fn field<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let l = line.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    let head = l.get(..label.len())?;
    if !head.eq_ignore_ascii_case(label) {
        return None;
    }
    let rest = l[label.len()..].trim_start_matches(['*', '_', ' ']);
    Some(rest.strip_prefix(':')?.trim_matches(|c: char| c == '*' || c.is_whitespace()))
}

pub fn parse_plan(text: &str) -> Vec<Goal> {
    let mut out: Vec<Goal> = Vec::new();
    for line in text.lines() {
        if let Some(t) = field(line, "GOAL") {
            out.push(Goal { id: out.len() as u32 + 1, title: t.into(), priority: 2, ..Default::default() });
        } else if let (Some(t), Some(g)) = (field(line, "DONE WHEN"), out.last_mut()) {
            g.done_when = t.into();
        } else if let (Some(t), Some(g)) = (field(line, "PRIORITY"), out.last_mut()) {
            g.priority = t.chars().find_map(|c| c.to_digit(10)).unwrap_or(2).max(1);
        }
    }
    // A goal nobody can check is not a goal.
    out.retain(|g| !g.title.is_empty() && !g.done_when.is_empty());
    out.truncate(MAX_GOALS);
    out
}

pub fn judge_prompt(source: &str) -> String {
    format!(
        "You check whether one goal has been met by reading an app's code. You did not write it. Assume \
         nothing: if you cannot find the code that does something, it does not do it.\n\n\
         Answer in exactly three lines:\n\
         SCORE: 0 to 100, where 80 means the goal is fully met for a person using the app\n\
         REGRESSED: the numbers of earlier goals this code clearly no longer meets, or none\n\
         WHY: one sentence naming what is missing, or what meets it\n\n{source}"
    )
}

pub fn judge_request(b: &Book, id: u32) -> String {
    let mut s = String::new();
    if let Some(g) = b.goals.iter().find(|g| g.id == id) {
        s.push_str(&format!("The goal: {}\nDone when: {}\n", g.title, g.done_when));
    }
    let old: Vec<&Goal> = b.goals.iter().filter(|g| g.passes && g.id != id).collect();
    if !old.is_empty() {
        s.push_str("\nEarlier goals, already met:\n");
        for g in old {
            s.push_str(&format!("{}. {} (done when: {})\n", g.id, g.title, g.done_when));
        }
    }
    s
}

/// `known` are the goals that were passing. A judge cannot un-pass a goal that
/// does not exist, or the one being judged.
pub fn parse_opinion(text: &str, known: &[u32]) -> Opinion {
    let nums = |t: &str| -> Vec<u32> {
        t.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect()
    };
    let mut o = Opinion::default();
    for line in text.lines() {
        if let Some(t) = field(line, "SCORE") {
            o.score = nums(t).first().copied().filter(|n| *n <= 100);
        } else if let Some(t) = field(line, "REGRESSED") {
            o.regressed = nums(t).into_iter().filter(|n| known.contains(n)).collect();
        } else if let Some(t) = field(line, "WHY") {
            o.why = t.chars().take(400).collect();
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(n: u32) -> Book {
        Book {
            request: "a game".into(),
            goals: (1..=n).map(|id| Goal {
                id, title: format!("goal {id}"), done_when: format!("see {id}"), priority: 2, ..Default::default()
            }).collect(),
            ..Default::default()
        }
    }
    fn says(score: u32) -> Opinion {
        Opinion { score: Some(score), ..Default::default() }
    }

    #[test]
    fn a_perfect_score_with_one_runtime_error_does_not_pass() {
        let mut b = book(1);
        let ev = Evidence { runtime_errors: vec!["x is not defined".into()], ..Default::default() };
        let v = b.judge(1, &ev, Some(&says(100))).unwrap();
        assert!(!v.passed && !b.goals[0].passes);
        assert!(v.note.contains("x is not defined"));
    }

    #[test]
    fn play_notes_alone_are_not_a_failure() {
        let ev = Evidence { play_notes: vec!["Did nothing when tapped: \"Start\".".into()], ..Default::default() };
        assert_eq!(ev.failure(), None);
        assert!(ev.observed().contains("A playtest observed:\n- Did nothing"));
        assert_eq!(Evidence::default().observed(), "");
    }

    #[test]
    fn every_condition_has_to_hold() {
        let ok = Evidence::default();
        assert!(verdict(&ok, Some(&says(80))).0);
        assert!(!verdict(&ok, Some(&says(79))).0);
        assert!(!verdict(&ok, None).0, "unchecked is not passed");
        assert!(!verdict(&ok, Some(&Opinion::default())).0, "no score is not a pass");
        assert!(!verdict(&ok, Some(&Opinion { regressed: vec![2], ..says(100) })).0);
        for bad in [
            Evidence { incomplete: true, ..Default::default() },
            Evidence { blank: true, ..Default::default() },
            Evidence { op_errors: vec!["no match".into()], ..Default::default() },
        ] {
            assert!(!verdict(&bad, Some(&says(100))).0, "{bad:?}");
        }
    }

    #[test]
    fn one_goal_at_a_time_and_it_gives_up_after_three_tries() {
        let mut b = book(2);
        b.goals[1].priority = 1;
        assert_eq!(b.next().unwrap().id, 2, "what matters most first");
        for i in 1..=MAX_ATTEMPTS {
            let v = b.judge(2, &Evidence::default(), Some(&says(10))).unwrap();
            assert_eq!(v.blocked, i == MAX_ATTEMPTS);
        }
        assert_eq!(b.next().unwrap().id, 1, "a blocked goal does not stop the rest");
        b.judge(1, &Evidence::default(), Some(&says(95)));
        assert!(b.next().is_none() && b.brief().is_none());
    }

    #[test]
    fn breaking_an_earlier_goal_reopens_it() {
        let mut b = book(2);
        b.judge(1, &Evidence::default(), Some(&says(90)));
        b.judge(2, &Evidence::default(), Some(&Opinion { regressed: vec![1], ..says(100) }));
        assert!(!b.goals[0].passes && !b.goals[1].passes);
    }

    #[test]
    fn the_brief_names_one_job_and_carries_the_last_failure() {
        let mut b = book(3);
        b.judge(1, &Evidence::default(), Some(&says(90)));
        b.judge(2, &Evidence::default(), Some(&Opinion { why: "no pause button".into(), ..says(40) }));
        let (id, t) = b.brief().unwrap();
        assert_eq!(id, 2);
        assert!(t.contains("Your one job: goal 2") && !t.contains("goal 3"), "{t}");
        assert!(t.contains("Do not break them:\n- [1] goal 1"));
        assert!(t.contains("no pause button") && t.contains("different approach"));
    }

    #[test]
    fn plans_and_opinions_survive_the_ways_models_dress_them_up() {
        let g = parse_plan("Sure!\n\n**GOAL:** Move\nDONE WHEN: arrow keys move it\nPRIORITY: 1\n\n2. Goal: Vague\n\n- GOAL: Save\n- Done when: it is there after a reload\n");
        assert_eq!(g.len(), 2, "{g:?}");
        assert_eq!((g[0].title.as_str(), g[0].priority), ("Move", 1));
        assert!(g.iter().all(|x| !x.passes), "everything starts failing");
        let o = parse_opinion("**SCORE:** 85/100\nREGRESSED: 1, 9\nWHY: fine", &[1]);
        assert_eq!((o.score, o.regressed), (Some(85), vec![1]));
        assert_eq!(parse_opinion("REGRESSED: none\nlooks great, 100%", &[1]).score, None);
    }

    #[test]
    fn rewriting_a_goal_makes_it_unproven_and_reordering_does_not() {
        let mut b = book(2);
        b.judge(1, &Evidence::default(), Some(&says(90)));
        let mut same = b.goals.clone();
        same.reverse();
        b.edit(same);
        assert!(b.goals.iter().any(|g| g.id == 1 && g.passes));
        let mut next = b.goals.clone();
        next.iter_mut().find(|g| g.id == 1).unwrap().done_when = "something else".into();
        next.push(Goal { title: "new".into(), ..Default::default() });
        b.edit(next);
        assert!(b.goals.iter().all(|g| !g.passes));
        assert_eq!(b.goals.iter().map(|g| g.id).max(), Some(3));
    }

    #[test]
    fn the_list_is_out_of_reach_of_anything_a_model_writes() {
        let p = crate::project::create("goals test", "web", "").unwrap();
        let mut b = book(1);
        b.say("plan", "made");
        save(&p.id, &b).unwrap();
        assert_eq!(load(&p.id).goals, b.goals, "it survives a restart");
        let files = crate::project::files_dir(&p.id);
        assert!(!path(&p.id).starts_with(&files));
        let reach = crate::state::safe_join(&files, "../goals.json");
        let _ = crate::project::delete(&p.id);
        assert!(reach.is_err());
    }

    #[test]
    fn the_way_back_to_the_start_is_never_dropped() {
        let mut b = book(1);
        for i in 0..30 {
            b.keep(i, "t", Mark::default());
        }
        assert_eq!(b.checkpoints.len(), KEEP_CHECKPOINTS);
        assert_eq!((b.checkpoints[0].goal, b.checkpoints.last().unwrap().goal), (0, 29));
    }
}
