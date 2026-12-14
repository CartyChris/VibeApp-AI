//! What the app has spent, and the limit on it.
//!
//! Every model call reports here from one place (`providers::stream_chat_resilient`),
//! so a call that forgets to count itself cannot exist. Before this, the swarm
//! and the reviewer spent money the Usage panel never showed.

use crate::providers::TokenUsage;
use std::sync::{Mutex, OnceLock};

/// How a refusal starts, so it can be told apart from a provider's own limits.
pub const LIMIT_REACHED: &str = "Session spend limit reached";

#[derive(Debug, Default, Clone, Copy)]
struct Ledger {
    spent: f64,
    /// 0 means no limit.
    limit: f64,
}

impl Ledger {
    fn refuse(&self, paid: bool) -> Option<String> {
        (paid && self.limit > 0.0 && self.spent >= self.limit).then(|| {
            format!(
                "{LIMIT_REACHED} — ${:.2} of ${:.2}. Raise it in Settings, reset the \
                 total in the Usage panel, or pick a free or local model.",
                self.spent, self.limit
            )
        })
    }
}

/// One finished call, for the usage ledger.
pub struct Call<'a> {
    pub kind: String,
    pub project: String,
    pub model: &'a str,
    pub usage: &'a TokenUsage,
    pub cost: f64,
}

type Hook = Box<dyn Fn(&Call) + Send + Sync>;

static LEDGER: Mutex<Ledger> = Mutex::new(Ledger { spent: 0.0, limit: 0.0 });
static HOOK: OnceLock<Hook> = OnceLock::new();

/// Take the total and the limit from the saved settings.
pub fn sync(spent: f64, limit: f64) {
    if let Ok(mut l) = LEDGER.lock() {
        *l = Ledger { spent, limit };
    }
}

/// Why the next call must not be made, if it must not. Free and local models
/// cost nothing, so a spending limit is no reason to refuse them.
pub fn refuse(paid: bool) -> Option<String> {
    LEDGER.lock().ok().and_then(|l| l.refuse(paid))
}

pub fn on_call(hook: Hook) {
    let _ = HOOK.set(hook);
}

pub fn record(model: &str, usage: &TokenUsage, cost: f64) {
    if let Ok(mut l) = LEDGER.lock() {
        l.spent += cost;
    }
    if let Some(h) = HOOK.get() {
        let (kind, project) = crate::trace::whose();
        h(&Call { kind, project, model, usage, cost });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_stops_paid_calls_and_only_paid_calls() {
        let l = Ledger { spent: 5.0, limit: 5.0 };
        assert!(l.refuse(true).unwrap().contains("$5.00 of $5.00"));
        assert!(l.refuse(false).is_none(), "a free model is the way out, not another dead end");
        assert!(Ledger { spent: 4.99, limit: 5.0 }.refuse(true).is_none());
        assert!(Ledger { spent: 900.0, limit: 0.0 }.refuse(true).is_none(), "0 is no limit");
    }

    #[test]
    fn a_refusal_is_not_mistaken_for_a_provider_running_out_of_credit() {
        // That mistake would hand the turn to another paid model.
        let why = Ledger { spent: 2.0, limit: 1.0 }.refuse(true).unwrap();
        let e = crate::providers::ProviderError { status: None, retry_after: None, message: why, transport: false };
        assert!(!e.should_handoff() && !e.retryable());
    }
}
