//! Thumbs up and down, kept per project outside its files, and fed back into
//! the prompt when the user left a note.

use serde::{Deserialize, Serialize};

const KEEP: usize = 60;
const NOTE_MAX: usize = 240;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub at: String,
    pub good: bool,
    pub note: String,
}

fn path(pid: &str) -> std::path::PathBuf {
    crate::project::dir(pid).join("feedback.json")
}

pub fn list(pid: &str) -> Vec<Entry> {
    std::fs::read_to_string(path(pid)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(pid: &str, all: &[Entry]) -> anyhow::Result<()> {
    let tmp = path(pid).with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(all)?)?;
    std::fs::rename(tmp, path(pid))?;
    Ok(())
}

pub fn add(pid: &str, good: bool, note: &str) -> anyhow::Result<Entry> {
    let entry = Entry {
        id: uuid::Uuid::new_v4().to_string(),
        at: chrono::Utc::now().to_rfc3339(),
        good,
        note: note.trim().chars().take(NOTE_MAX).collect(),
    };
    let mut all = list(pid);
    all.push(entry.clone());
    let drop = all.len().saturating_sub(KEEP);
    all.drain(..drop);
    save(pid, &all)?;
    Ok(entry)
}

pub fn remove(pid: &str, id: &str) -> anyhow::Result<()> {
    let mut all = list(pid);
    all.retain(|e| e.id != id);
    save(pid, &all)
}

pub fn block(pid: &str) -> String {
    render(&list(pid))
}

/// Only entries with a note say anything; newest first.
fn render(all: &[Entry]) -> String {
    let section = |good: bool, max: usize, head: &str| {
        let lines: String = all.iter().rev()
            .filter(|e| e.good == good && !e.note.trim().is_empty())
            .take(max)
            .map(|e| format!("- {}\n", e.note.split_whitespace().collect::<Vec<_>>().join(" ")))
            .collect();
        if lines.is_empty() { lines } else { format!("{head}\n{lines}") }
    };
    let body = section(false, 6, "They marked these wrong:") + &section(true, 3, "They marked these right:");
    if body.is_empty() {
        return body;
    }
    format!("What this user has told you about earlier builds. Treat as standing instructions:\n{body}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(good: bool, note: &str) -> Entry {
        Entry { good, note: note.into(), ..Default::default() }
    }

    #[test]
    fn empty_without_notes() {
        assert_eq!(render(&[]), "");
        assert_eq!(render(&[e(true, ""), e(false, "  ")]), "");
    }

    #[test]
    fn keeps_the_newest_six_bad_and_three_good() {
        let mut all: Vec<Entry> = (0..10).map(|i| e(false, &format!("bad{i}"))).collect();
        all.extend((0..5).map(|i| e(true, &format!("good{i}"))));
        let out = render(&all);
        assert_eq!(out.matches("- bad").count(), 6);
        assert_eq!(out.matches("- good").count(), 3);
        assert!(out.contains("bad4") && !out.contains("bad3"));
        assert!(out.contains("good2") && !out.contains("good1"));
        assert!(out.find("marked these wrong").unwrap() < out.find("marked these right").unwrap());
    }
}
