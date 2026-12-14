//! Local model runtimes: Ollama, LM Studio, llama.cpp, Unsloth Studio, KoboldCpp,
//! text-generation-webui and Jan.
//!
//! **This module never starts a runtime and never loads a model.** It asks a
//! server that is *already running* what it has, and it writes down what the
//! user chose. Loading a large model is what takes a laptop's RAM to zero, and
//! that decision belongs to the person sitting in front of it — the app only
//! talks to a runtime the user started themselves.
//!
//! Every one of these servers speaks the OpenAI wire format on localhost, so a
//! discovered model becomes an ordinary `ModelCard` and flows through the same
//! streaming path as everything else. No new transport.

use crate::catalog::ModelCard;
use crate::providers::ChatMessage;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Runtime {
    pub id: String,
    pub name: String,
    /// OpenAI-compatible base URL.
    pub base_url: String,
    /// Where to list models. Ollama has its own richer endpoint.
    pub list_url: String,
    pub hint: String,
}

/// The runtimes we know how to talk to, with their default local ports.
pub fn runtimes() -> Vec<Runtime> {
    vec![
        Runtime {
            id: "ollama".into(),
            name: "Ollama".into(),
            base_url: "http://127.0.0.1:11434/v1".into(),
            list_url: "http://127.0.0.1:11434/api/tags".into(),
            hint: "Start it with `ollama serve`, then pull a model with `ollama pull <name>`."
                .into(),
        },
        Runtime {
            id: "lmstudio".into(),
            name: "LM Studio".into(),
            base_url: "http://127.0.0.1:1234/v1".into(),
            list_url: "http://127.0.0.1:1234/v1/models".into(),
            hint: "Open LM Studio and start the local server from the Developer tab.".into(),
        },
        Runtime {
            id: "llamacpp".into(),
            name: "llama.cpp".into(),
            base_url: "http://127.0.0.1:8080/v1".into(),
            list_url: "http://127.0.0.1:8080/v1/models".into(),
            hint: "Run `llama-server -m <model.gguf>`.".into(),
        },
        Runtime {
            id: "unsloth".into(),
            name: "Unsloth Studio".into(),
            base_url: "http://127.0.0.1:8000/v1".into(),
            list_url: "http://127.0.0.1:8000/v1/models".into(),
            hint: "Start the Unsloth Studio OpenAI-compatible server on port 8000.".into(),
        },
        Runtime {
            id: "koboldcpp".into(),
            name: "KoboldCpp".into(),
            base_url: "http://127.0.0.1:5001/v1".into(),
            list_url: "http://127.0.0.1:5001/v1/models".into(),
            hint: "Run KoboldCpp with a GGUF model; its OpenAI-compatible API is on port 5001. Popular for interactive fiction.".into(),
        },
        Runtime {
            id: "textgen".into(),
            name: "text-generation-webui".into(),
            base_url: "http://127.0.0.1:5000/v1".into(),
            list_url: "http://127.0.0.1:5000/v1/models".into(),
            hint: "Start text-generation-webui with `--api`; the OpenAI-compatible API is on port 5000.".into(),
        },
        Runtime {
            id: "jan".into(),
            name: "Jan".into(),
            base_url: "http://127.0.0.1:1337/v1".into(),
            list_url: "http://127.0.0.1:1337/v1/models".into(),
            hint: "Open Jan and turn on the Local API Server (port 1337).".into(),
        },
    ]
}

pub fn runtime(id: &str) -> Option<Runtime> {
    runtimes().into_iter().find(|r| r.id == id)
}

/// Names of the models a running server reports.
///
/// Ollama's `/api/tags` and the OpenAI `/v1/models` shape are both accepted,
/// so one function covers every runtime above.
pub fn parse_models(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return vec![];
    };
    let mut out: Vec<String> = Vec::new();
    // Ollama: {"models":[{"name":"qwen3:8b", …}]}
    if let Some(arr) = v.get("models").and_then(|m| m.as_array()) {
        for m in arr {
            if let Some(n) = m.get("name").or_else(|| m.get("model")).and_then(|x| x.as_str()) {
                out.push(n.to_string());
            } else if let Some(n) = m.get("id").and_then(|x| x.as_str()) {
                out.push(n.to_string());
            }
        }
    }
    // OpenAI: {"data":[{"id":"…"}]}
    if let Some(arr) = v.get("data").and_then(|m| m.as_array()) {
        for m in arr {
            if let Some(n) = m.get("id").and_then(|x| x.as_str()) {
                out.push(n.to_string());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Rough parameter count parsed out of a model name, in billions.
///
/// Used only to warn: a 70B model on a 16GB laptop is what puts the machine on
/// its knees, and the user deserves to be told before they pick it, not after
/// the fans come on.
pub fn params_b(name: &str) -> Option<f32> {
    let l = name.to_lowercase();
    let bytes = l.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'b' && i > 0 {
            // walk back over digits and a decimal point
            let end = i;
            let mut start = i;
            while start > 0
                && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.')
            {
                start -= 1;
            }
            let after_ok = bytes.get(i + 1).map_or(true, |c| !c.is_ascii_alphanumeric());
            if start < end && after_ok {
                if let Ok(n) = l[start..end].parse::<f32>() {
                    if n > 0.0 && n < 2000.0 {
                        return Some(n);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

/// The warning shown next to a local model, or `None` when it is unremarkable.
///
/// Deliberately phrased as information rather than a block. It is the user's
/// machine and the user's call; the app's job is to make the cost visible.
pub fn size_warning(name: &str, ram_gb: f32) -> Option<String> {
    let b = params_b(name)?;
    // ~0.6 GB per billion parameters at 4-bit, plus context and the OS.
    let need = b * 0.7 + 2.0;
    if need > ram_gb * 0.7 {
        Some(format!(
            "≈{b:.0}B parameters needs roughly {need:.0} GB free. This Mac has {ram_gb:.0} GB \
             total — loading it may swap hard or run the machine out of memory."
        ))
    } else {
        None
    }
}

/// Turn a discovered local model into a catalog entry.
///
/// Price is zero because it is running on hardware the user already owns, and
/// `route` carries the runtime id so the transport knows which localhost port
/// to post to.
pub fn as_model_card(runtime_id: &str, runtime_name: &str, model: &str) -> ModelCard {
    let size = params_b(model);
    ModelCard {
        id: format!("local/{runtime_id}/{model}"),
        name: model.to_string(),
        vendor: runtime_name.to_string(),
        tier: "Local".into(),
        badge: "local".into(),
        context: known_window(&format!("local/{runtime_id}/{model}")) as u64,
        max_out: 0,
        in_mod: vec!["text".into()],
        out_mod: vec!["text".into()],
        price_in: 0.0,
        price_out: 0.0,
        price_cached: 0.0,
        price_img: 0.0,
        tools: false,
        reasoning: false,
        structured: false,
        desc: match size {
            Some(b) => format!("Runs on your Mac via {runtime_name} · ≈{b:.0}B parameters"),
            None => format!("Runs on your Mac via {runtime_name}"),
        },
        route: format!("local:{runtime_id}"),
        seeded: false,
    }
}

/// How local models are run. Mirrors the Local settings.
#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// Context window in tokens; 0 works it out from this machine's memory.
    pub ctx: u32,
    /// How long Ollama keeps a model in memory after a reply.
    pub keep_minutes: u32,
    /// Ceiling on temperature. Small models start inventing names above ~0.3.
    pub temperature: f32,
    /// Let a model load that probably will not fit in memory.
    pub allow_large: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { ctx: 0, keep_minutes: 10, temperature: 0.3, allow_large: false }
    }
}

static CONFIG: RwLock<Option<Config>> = RwLock::new(None);
static WINDOWS: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

pub fn config() -> Config {
    CONFIG.read().ok().and_then(|c| *c).unwrap_or_default()
}

pub fn configure(c: Config) {
    if let Ok(mut g) = CONFIG.write() {
        *g = Some(c);
    }
}

/// Remember the window a model will really get, for sizing the next prompt.
pub fn remember_window(id: &str, window: u32) {
    if let Ok(mut w) = WINDOWS.lock() {
        w.retain(|(k, _)| k != id);
        w.push((id.to_string(), window));
    }
}

fn known_window(id: &str) -> u32 {
    let hit = WINDOWS.lock().ok().and_then(|w| w.iter().find(|(k, _)| k == id).map(|(_, n)| *n));
    // Nothing known yet: assume a small one. Too small wastes a little room;
    // too big and the runtime silently drops the instructions.
    hit.unwrap_or_else(|| plan_window(&Facts::default(), config().ctx, ram_gb()))
}

/// Physical memory in GB, or 0 when it cannot be read.
pub fn ram_gb() -> f32 {
    static RAM: OnceLock<f32> = OnceLock::new();
    *RAM.get_or_init(|| {
        if let Ok(m) = std::fs::read_to_string("/proc/meminfo") {
            return m
                .lines()
                .find_map(|l| l.strip_prefix("MemTotal:"))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f32>().ok())
                .map(|kb| kb / 1_048_576.0)
                .unwrap_or(0.0);
        }
        std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(|b| b as f32 / 1_073_741_824.0)
            .unwrap_or(0.0)
    })
}

/// What a running server says about one model. Reading this loads nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Facts {
    pub model: String,
    /// Set only for Ollama, whose own API can be given a window.
    pub ollama_root: String,
    /// The most the model supports.
    pub max_ctx: Option<u32>,
    /// What it is running with now.
    pub loaded_ctx: Option<u32>,
    pub loaded: bool,
    pub size_gb: Option<f32>,
}

/// The window to run a model with.
///
/// Bigger costs memory, and asking a loaded model for a different size makes
/// it reload, so a loaded one keeps what it has unless that is uselessly small.
pub fn plan_window(f: &Facts, setting: u32, ram_gb: f32) -> u32 {
    let fixed_by_server = f.ollama_root.is_empty() && f.loaded;
    if let (true, Some(n)) = (fixed_by_server, f.loaded_ctx) {
        return n.max(1_024);
    }
    let want = if setting > 0 {
        setting
    } else if let Some(n) = f.loaded_ctx.filter(|n| *n >= 8_192) {
        n
    } else {
        match ram_gb {
            r if r >= 48.0 => 32_768,
            r if r >= 15.0 => 16_384,
            _ => 8_192,
        }
    };
    want.min(f.max_ctx.unwrap_or(want)).max(1_024)
}

/// Why a model should not be loaded on this machine, if it should not.
///
/// A model that does not fit does not fail: it pushes the whole Mac into swap
/// and can take it down. So this stops rather than warns, until the user says
/// otherwise. One that is already loaded has already been paid for.
pub fn too_big(f: &Facts, ram_gb: f32, allow: bool) -> Option<String> {
    if allow || f.loaded || ram_gb <= 0.0 {
        return None;
    }
    let need = match f.size_gb {
        Some(gb) => gb * 1.15 + 1.5,
        None => params_b(&f.model)? * 0.7 + 2.0,
    };
    (need > ram_gb * 0.75).then(|| format!(
        "{} needs about {need:.0} GB of memory and this machine has {ram_gb:.0} GB, so loading it \
         could freeze everything. Pick a smaller model, or turn on \u{201c}Allow models that may not \
         fit\u{201d} in the Local models panel.",
        f.model
    ))
}

/// What to say when nothing is listening.
pub fn not_running(route: &str) -> String {
    match route.strip_prefix("local:").and_then(runtime) {
        Some(r) => format!("{} is not running. {}", r.name, r.hint),
        None => "Nothing is listening at that address. Start the server, then try again.".into(),
    }
}

pub struct Fit {
    pub system: String,
    pub msgs: Vec<ChatMessage>,
    /// What was left out, for the user.
    pub note: Option<String>,
}

/// Trim a request to a model's window: oldest messages first, then project
/// source. Left alone, the runtime cuts from the front instead, and the front
/// is the instructions — which looks like a model that ignores what it is told.
pub fn fit(system: &str, msgs: &[ChatMessage], window: u32) -> Fit {
    let reply = (window / 4).clamp(1_024, 8_192);
    let room = (window.saturating_sub(reply) as f32 * 3.4) as usize;
    let mut msgs = msgs.to_vec();
    let mut system = system.to_string();
    let size = |m: &[ChatMessage]| m.iter().map(|x| x.content.len()).sum::<usize>();
    let mut notes = Vec::new();

    let before = msgs.len();
    // Three are kept: a cut-off turn is ask, partial reply, "continue".
    while msgs.len() > 3 && system.len() + size(&msgs) > room {
        msgs.remove(0);
    }
    while msgs.len() > 1 && before != msgs.len() && msgs[0].role == "assistant" {
        msgs.remove(0);
    }
    if msgs.len() < before {
        notes.push(format!("{} older messages", before - msgs.len()));
    }

    if system.len() + size(&msgs) > room {
        // The instructions stay whole for as long as the project can give way.
        let keep = system.find(crate::providers::CACHE_SPLIT).unwrap_or(0).max(1_500);
        let target = room.saturating_sub(size(&msgs)).max(keep.min(room / 2));
        if target < system.len() {
            let mut cut = target;
            while cut > 0 && !system.is_char_boundary(cut) {
                cut -= 1;
            }
            system.truncate(cut);
            system.push_str("\n\n[The rest of the project did not fit in this model's window. Ask for a file you need with <vibe:read path=\"…\" />.]");
            notes.push("some project source".into());
        }
    }
    let note = (!notes.is_empty()).then(|| format!(
        "Left out {} to fit this model's {}K window.", notes.join(" and "), window / 1024
    ));
    Fit { system, msgs, note }
}

async fn ask(http: &reqwest::Client, url: &str, post: Option<serde_json::Value>) -> serde_json::Value {
    let req = match post {
        Some(b) => http.post(url).json(&b),
        None => http.get(url),
    };
    let body = match req.timeout(std::time::Duration::from_secs(3)).send().await {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        _ => String::new(),
    };
    serde_json::from_str(&body).unwrap_or(serde_json::Value::Null)
}

/// Ask a running server about a model. Never starts or loads one.
pub async fn facts(http: &reqwest::Client, route: &str, model: &str) -> Facts {
    let mut f = Facts { model: model.to_string(), ..Default::default() };
    let base = crate::providers::resolve_base(route);
    let root = base.trim_end_matches("/v1").to_string();
    let find = |v: &serde_json::Value, list: &str, key: &str| {
        v.get(list)
            .and_then(|a| a.as_array())
            .and_then(|a| a.iter().find(|m| m.get(key).and_then(|x| x.as_str()) == Some(model)))
            .cloned()
    };
    let num = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_u64()).map(|n| n as u32);
    match route.strip_prefix("local:").unwrap_or("") {
        rt if rt == "ollama" || rt.starts_with("mock-") => {
            f.ollama_root = root.clone();
            if let Some(m) = find(&ask(http, &format!("{root}/api/ps"), None).await, "models", "name") {
                f.loaded = true;
                f.loaded_ctx = num(&m, "context_length");
            }
            if let Some(m) = find(&ask(http, &format!("{root}/api/tags"), None).await, "models", "name") {
                f.size_gb = m.get("size").and_then(|x| x.as_f64()).map(|b| (b / 1e9) as f32);
            }
            let v = ask(http, &format!("{root}/api/show"), Some(serde_json::json!({"model": model}))).await;
            f.max_ctx = v.get("model_info").and_then(|x| x.as_object()).and_then(|o| {
                o.iter().find(|(k, _)| k.ends_with(".context_length")).and_then(|(_, n)| n.as_u64()).map(|n| n as u32)
            });
        }
        "lmstudio" => {
            if let Some(m) = find(&ask(http, &format!("{root}/api/v0/models"), None).await, "data", "id") {
                f.max_ctx = num(&m, "max_context_length");
                f.loaded_ctx = num(&m, "loaded_context_length");
                f.loaded = m.get("state").and_then(|x| x.as_str()) == Some("loaded");
            }
        }
        "llamacpp" => {
            let v = ask(http, &format!("{root}/props"), None).await;
            f.loaded_ctx = v.pointer("/default_generation_settings/n_ctx").and_then(|x| x.as_u64()).map(|n| n as u32);
            f.loaded = f.loaded_ctx.is_some();
        }
        "koboldcpp" => {
            let v = ask(http, &format!("{root}/api/extra/true_max_context_length"), None).await;
            f.loaded_ctx = num(&v, "value");
            f.loaded = f.loaded_ctx.is_some();
        }
        // Anything else is already running with whatever it was started with.
        _ => f.loaded = true,
    }
    f
}

/// Learn a model's window before a prompt is built for it.
pub async fn prepare(http: &reqwest::Client, route: &str, id: &str) {
    if let (true, Some((_, name))) = (route.starts_with("local:"), split_id(id)) {
        let f = facts(http, route, &name).await;
        remember_window(id, plan_window(&f, config().ctx, ram_gb()));
    }
}

/// Free a model's memory now instead of when `keep_alive` runs out. Asking
/// Ollama to unload one that is not loaded would load it first, so check.
pub async fn unload(http: &reqwest::Client, route: &str, model: &str) -> Result<(), String> {
    let f = facts(http, route, model).await;
    if f.ollama_root.is_empty() {
        return Err("This runtime has no way to unload a model from outside. Use its own window.".into());
    }
    if !f.loaded {
        return Ok(());
    }
    ask(http, &format!("{}/api/generate", f.ollama_root),
        Some(serde_json::json!({"model": model, "keep_alive": 0}))).await;
    Ok(())
}

/// Split `local/<runtime>/<model>` back into its parts.
pub fn split_id(id: &str) -> Option<(String, String)> {
    let rest = id.strip_prefix("local/")?;
    let (rt, model) = rest.split_once('/')?;
    if rt.is_empty() || model.is_empty() {
        return None;
    }
    Some((rt.to_string(), model.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, n: usize) -> ChatMessage {
        ChatMessage { role: role.into(), content: "x".repeat(n), images: vec![] }
    }

    #[test]
    fn the_window_follows_memory_the_model_and_what_is_already_loaded() {
        let f = Facts { ollama_root: "u".into(), ..Default::default() };
        assert_eq!(plan_window(&f, 0, 8.0), 8_192);
        assert_eq!(plan_window(&f, 0, 16.0), 16_384);
        assert_eq!(plan_window(&f, 0, 64.0), 32_768);
        assert_eq!(plan_window(&Facts { max_ctx: Some(4_096), ..f.clone() }, 0, 64.0), 4_096);
        assert_eq!(plan_window(&f, 24_000, 8.0), 24_000, "the user's number wins");
        // Asking for another size would make it reload.
        let loaded = Facts { loaded: true, loaded_ctx: Some(20_000), ..f.clone() };
        assert_eq!(plan_window(&loaded, 0, 8.0), 20_000);
        // Unless what it has is too small to work in.
        assert_eq!(plan_window(&Facts { loaded_ctx: Some(2_048), ..loaded }, 0, 16.0), 16_384);
        // Other servers cannot be told, so theirs is simply the answer.
        let lm = Facts { loaded: true, loaded_ctx: Some(4_096), ..Default::default() };
        assert_eq!(plan_window(&lm, 32_000, 64.0), 4_096);
    }

    #[test]
    fn a_model_that_would_swamp_the_machine_is_refused_before_it_loads() {
        let big = Facts { model: "qwen3:70b".into(), size_gb: Some(40.0), ..Default::default() };
        assert!(too_big(&big, 16.0, false).unwrap().contains("freeze"));
        assert!(too_big(&big, 16.0, true).is_none(), "the user may insist");
        assert!(too_big(&Facts { loaded: true, ..big.clone() }, 16.0, false).is_none());
        assert!(too_big(&big, 0.0, false).is_none(), "unknown memory is not a reason to refuse");
        let small = Facts { model: "qwen3:8b".into(), size_gb: Some(5.2), ..Default::default() };
        assert!(too_big(&small, 16.0, false).is_none());
    }

    #[test]
    fn a_prompt_is_cut_from_the_project_and_the_past_never_the_instructions() {
        let split = crate::providers::CACHE_SPLIT;
        let sys = format!("RULES{}{split}{}", "r".repeat(4_000), "s".repeat(60_000));
        let msgs = vec![msg("user", 9_000), msg("assistant", 9_000), msg("user", 500), msg("assistant", 500), msg("user", 300)];
        let f = fit(&sys, &msgs, 8_192);
        let total = f.system.len() + f.msgs.iter().map(|m| m.content.len()).sum::<usize>();
        assert!(total < (8_192f32 * 3.4) as usize, "{total}");
        assert!(f.system.starts_with(&format!("RULES{}", "r".repeat(4_000))), "instructions whole");
        assert_eq!(f.msgs.last().unwrap().content.len(), 300, "the request whole");
        assert_eq!(f.msgs[0].role, "user");
        assert!(f.note.unwrap().contains("older message"));
        // Nothing to do, nothing done.
        let ok = fit("short", &msgs[4..], 8_192);
        assert!(ok.note.is_none() && ok.system == "short");
    }

    #[test]
    fn a_local_model_always_has_a_card_so_it_is_never_sent_to_the_cloud() {
        let c = crate::catalog::lookup_cached("local/ollama/qwen3:8b").expect("a card");
        assert!(c.route.starts_with("local:"), "{}", c.route);
        assert!(c.is_free() && c.context > 0);
    }


    #[test]
    fn ollama_tags_are_parsed() {
        let body = r#"{"models":[{"name":"qwen3:8b","size":1},{"name":"llama3.2:3b"}]}"#;
        assert_eq!(parse_models(body), vec!["llama3.2:3b", "qwen3:8b"]);
    }

    #[test]
    fn openai_style_model_lists_are_parsed() {
        let body = r#"{"object":"list","data":[{"id":"mistral-7b"},{"id":"phi-4"}]}"#;
        assert_eq!(parse_models(body), vec!["mistral-7b", "phi-4"]);
    }

    #[test]
    fn a_server_that_is_not_running_yields_nothing_rather_than_panicking() {
        assert!(parse_models("").is_empty());
        assert!(parse_models("<html>404</html>").is_empty());
        assert!(parse_models("{}").is_empty());
    }

    #[test]
    fn parameter_counts_are_read_out_of_the_usual_name_shapes() {
        assert_eq!(params_b("qwen3:8b"), Some(8.0));
        assert_eq!(params_b("llama-3.3-70B-instruct"), Some(70.0));
        assert_eq!(params_b("gemma-2-2b-it"), Some(2.0));
        assert_eq!(params_b("Qwen2.5-1.5B"), Some(1.5));
    }

    #[test]
    fn a_name_with_no_size_in_it_is_not_guessed_at() {
        assert_eq!(params_b("phi-4"), None);
        assert_eq!(params_b("mistral-nemo"), None);
        // "b" inside a word is not a size.
        assert_eq!(params_b("bagel"), None);
    }

    #[test]
    fn a_model_too_big_for_the_machine_is_flagged_before_it_is_picked() {
        // The exact case that put this Mac on the floor.
        let w = size_warning("llama-3.3-70b", 16.0).expect("70B on 16GB must warn");
        assert!(w.contains("70B"), "{w}");
        assert!(w.contains("out of memory") || w.contains("swap"), "{w}");
    }

    #[test]
    fn a_small_model_on_a_big_machine_is_not_nagged_about() {
        assert!(size_warning("qwen3:8b", 64.0).is_none());
        assert!(size_warning("gemma-2-2b", 16.0).is_none());
        // No size in the name means no basis for a warning; do not invent one.
        assert!(size_warning("phi-4", 8.0).is_none());
    }

    #[test]
    fn a_local_model_card_is_free_and_routes_to_its_runtime() {
        let c = as_model_card("ollama", "Ollama", "qwen3:8b");
        assert_eq!(c.id, "local/ollama/qwen3:8b");
        assert!(c.is_free(), "it runs on hardware the user already owns");
        assert_eq!(c.route, "local:ollama");
        assert!(c.desc.contains("8B"));
    }

    #[test]
    fn a_local_id_round_trips_even_when_the_model_name_has_a_colon() {
        let c = as_model_card("ollama", "Ollama", "qwen3:8b");
        assert_eq!(split_id(&c.id), Some(("ollama".into(), "qwen3:8b".into())));
        assert_eq!(split_id("anthropic/claude-opus-5"), None);
        assert_eq!(split_id("local/ollama/"), None);
    }

    #[test]
    fn every_runtime_points_at_loopback_only() {
        // A local runtime must never be reachable off this machine, and a
        // typo here would send the user's project to a stranger's server.
        for r in runtimes() {
            assert!(
                r.base_url.contains("127.0.0.1"),
                "{} must be loopback: {}",
                r.id,
                r.base_url
            );
            assert!(r.list_url.contains("127.0.0.1"), "{}", r.id);
            assert!(!r.hint.is_empty(), "{} needs a hint for when it is offline", r.id);
        }
    }
}
