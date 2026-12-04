//! 搜索 › 知识库: when a deployment root is set, the dialog asks `ops-kb` too.
//!
//! The process runs off the main thread, one pause after typing, and an answer
//! that arrives for an older query is dropped (`generation`). Nothing here runs
//! unless a root is set: the setting is the switch.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};
use std::time::Duration;

use gpui::*;

use crate::app::Workspace;

/// One entry the knowledge base matched, as `ops-kb query --json` reports it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Hit {
    pub kb_id: String,
    pub entry_id: String,
    pub title: String,
    /// Relative to the KB root.
    pub path: String,
    pub excerpt: String,
    pub status: String,
}

#[derive(Default)]
struct State {
    /// The query `hits` answers.
    query: String,
    /// Bumped per request: an answer carrying an older one is dropped.
    generation: u64,
    hits: Vec<Hit>,
    /// Why there are no hits, when the run could not answer.
    status: Option<String>,
    /// KB id → the folder its entries live in, from `catalog list`.
    roots: HashMap<String, PathBuf>,
}

static STATE: LazyLock<RwLock<State>> = LazyLock::new(|| RwLock::new(State::default()));

/// Whether a deployment root is set: unset means no process, no delay.
pub(crate) fn configured() -> bool { !crate::settings::ops_kb_home().trim().is_empty() }

/// The last answer, for the dialog.
pub(crate) fn snapshot() -> (String, Vec<Hit>, Option<String>) {
    let s = STATE.read().unwrap();
    (s.query.clone(), s.hits.clone(), s.status.clone())
}

pub(crate) fn clear() {
    let mut s = STATE.write().unwrap();
    s.query.clear();
    s.hits.clear();
    s.status = None;
}

/// Where a hit's file is, once `catalog list` has said where its KB lives.
pub(crate) fn path_of(hit: &Hit) -> Option<PathBuf> {
    let root = STATE.read().unwrap().roots.get(&hit.kb_id).cloned()?;
    Some(root.join(&hit.path))
}

fn command() -> String {
    let bin = crate::settings::ops_kb_bin();
    if bin.trim().is_empty() { "ops-kb".to_string() } else { bin.trim().to_string() }
}

/// `catalog list` once, then a query per registered KB: `(hits, why none, roots)`.
fn run(home: &str, exe: &str, q: &str) -> (Vec<Hit>, Option<String>, HashMap<String, PathBuf>) {
    let mut roots = HashMap::new();
    let listed = std::process::Command::new(exe).args(["catalog", "list", "--json"]).env("OPS_KB_HOME", home).output();
    let text = match listed {
        Ok(o) if o.status.success() => o.stdout,
        Ok(o) => return (Vec::new(), Some(format!("catalog list: {}", o.status.code().unwrap_or(-1))), roots),
        Err(e) => return (Vec::new(), Some(format!("{exe}: {e}")), roots),
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return (Vec::new(), Some("catalog list: unreadable JSON".to_string()), roots);
    };
    let mut ids: Vec<String> = Vec::new();
    for l in v["libraries"].as_array().into_iter().flatten() {
        if let (Some(id), Some(p)) = (l["kb_id"].as_str(), l["wiki_path"].as_str()) {
            roots.insert(id.to_string(), PathBuf::from(p));
            ids.push(id.to_string());
        }
    }
    if ids.is_empty() {
        return (Vec::new(), Some("no KB is registered there".to_string()), roots);
    }
    let mut hits = Vec::new();
    for id in ids {
        let out = std::process::Command::new(exe)
            .args(["query", "--kb-id", &id, "--query", q, "--json"])
            .env("OPS_KB_HOME", home)
            .output();
        let Ok(o) = out else { continue };
        if !o.status.success() {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) else { continue };
        for r in v["results"].as_array().into_iter().flatten() {
            hits.push(Hit {
                kb_id: r["kb_id"].as_str().unwrap_or_default().to_string(),
                entry_id: r["entry_id"].as_str().unwrap_or_default().to_string(),
                title: r["title"].as_str().unwrap_or_default().to_string(),
                path: r["path"].as_str().unwrap_or_default().to_string(),
                excerpt: r["excerpt"].as_str().unwrap_or_default().to_string(),
                status: r["status"].as_str().unwrap_or_default().to_string(),
            });
        }
    }
    (hits, None, roots)
}

/// Ask after the typing pauses; an answer for an older query never lands.
pub(crate) fn schedule(q: String, cx: &mut Context<Workspace>) {
    if !configured() {
        clear();
        return;
    }
    let (home, exe) = (crate::settings::ops_kb_home(), command());
    let generation = {
        let mut s = STATE.write().unwrap();
        s.generation += 1;
        s.generation
    };
    if q.trim().is_empty() {
        let mut s = STATE.write().unwrap();
        s.query.clear();
        s.hits.clear();
        s.status = None;
        return;
    }
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(Duration::from_millis(250)).await;
        let asked = q.clone();
        let (hits, status, roots) = cx.background_executor().spawn(async move { run(&home, &exe, &asked) }).await;
        let _ = this.update(cx, |_, cx| {
            let mut s = STATE.write().unwrap();
            if s.generation != generation {
                return;
            }
            s.query = q;
            s.hits = hits;
            s.status = status;
            s.roots = roots;
            cx.notify();
        });
    })
    .detach();
}
