//! 搜索 › 知识库: when a deployment root is set, the dialog asks `ops-kb` too.
//!
//! The process runs off the main thread, one pause after typing, and an answer
//! that arrives for an older query is dropped (`generation`). Nothing here runs
//! unless a root is set: the setting is the switch.
//!
//! `catalog list` is read once and kept for a minute (`LIST_TTL`): a query then
//! costs one process per KB, not one more for the catalog every time.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use gpui::*;

use crate::app::Workspace;

/// How long the catalog's answer is trusted before it is read again.
const LIST_TTL: Duration = Duration::from_secs(60);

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
    /// The KB ids `catalog list` named, and where each one lives.
    ids: Vec<String>,
    roots: HashMap<String, PathBuf>,
    listed: Option<Instant>,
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

/// Where a hit's file is, once the catalog has said where its KB lives.
pub(crate) fn path_of(hit: &Hit) -> Option<PathBuf> {
    let root = STATE.read().unwrap().roots.get(&hit.kb_id).cloned()?;
    Some(root.join(&hit.path))
}

fn command() -> String {
    let bin = crate::settings::ops_kb_bin();
    if bin.trim().is_empty() { "ops-kb".to_string() } else { bin.trim().to_string() }
}

/// `catalog list`: the KB ids, where each lives, and why not when it failed.
fn catalog(home: &str, exe: &str) -> (Vec<String>, HashMap<String, PathBuf>, Option<String>) {
    let mut roots = HashMap::new();
    let listed = std::process::Command::new(exe).args(["catalog", "list", "--json"]).env("OPS_KB_HOME", home).output();
    let text = match listed {
        Ok(o) if o.status.success() => o.stdout,
        Ok(o) => return (Vec::new(), roots, Some(format!("catalog list: {}", o.status.code().unwrap_or(-1)))),
        Err(e) => return (Vec::new(), roots, Some(format!("{exe}: {e}"))),
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return (Vec::new(), roots, Some("catalog list: unreadable JSON".to_string()));
    };
    let mut ids: Vec<String> = Vec::new();
    for l in v["libraries"].as_array().into_iter().flatten() {
        if let (Some(id), Some(p)) = (l["kb_id"].as_str(), l["wiki_path"].as_str()) {
            roots.insert(id.to_string(), PathBuf::from(p));
            ids.push(id.to_string());
        }
    }
    if ids.is_empty() {
        return (ids, roots, Some("no KB is registered there".to_string()));
    }
    (ids, roots, None)
}

/// One `query` per KB, run one after another: a KB that fails is left out.
fn query_all(home: &str, exe: &str, q: &str, ids: &[String]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for id in ids {
        let out = std::process::Command::new(exe)
            .args(["query", "--kb-id", id, "--query", q, "--json"])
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
    hits
}

/// Read the catalog before it is needed (opening 搜索), so the first query costs one
/// process instead of two.
pub(crate) fn prime(cx: &mut Context<Workspace>) {
    if !configured() {
        return;
    }
    if STATE.read().unwrap().listed.is_some_and(|t| t.elapsed() < LIST_TTL) {
        return;
    }
    let (home, exe) = (crate::settings::ops_kb_home(), command());
    cx.spawn(async move |this, cx| {
        let (ids, roots, _) = cx.background_executor().spawn(async move { catalog(&home, &exe) }).await;
        if ids.is_empty() {
            return;
        }
        let _ = this.update(cx, |_, _| {
            let mut s = STATE.write().unwrap();
            s.ids = ids;
            s.roots = roots;
            s.listed = Some(Instant::now());
        });
    })
    .detach();
}

/// Ask after the typing pauses; an answer for an older query never lands.
pub(crate) fn schedule(q: String, cx: &mut Context<Workspace>) {
    if !configured() {
        clear();
        return;
    }
    let (home, exe) = (crate::settings::ops_kb_home(), command());
    let (generation, cached) = {
        let mut s = STATE.write().unwrap();
        s.generation += 1;
        let fresh = s.listed.is_some_and(|t| t.elapsed() < LIST_TTL);
        (s.generation, if fresh { s.ids.clone() } else { Vec::new() })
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
        // A newer keystroke came while this one waited: ask nothing at all, rather than
        // start processes whose answers are going to be dropped.
        if STATE.read().unwrap().generation != generation {
            return;
        }
        let asked = q.clone();
        let (hits, status, ids, roots) = cx
            .background_executor()
            .spawn(async move {
                if cached.is_empty() {
                    let (ids, roots, why) = catalog(&home, &exe);
                    if let Some(why) = why {
                        return (Vec::new(), Some(why), ids, roots);
                    }
                    let hits = query_all(&home, &exe, &asked, &ids);
                    (hits, None, ids, roots)
                } else {
                    let hits = query_all(&home, &exe, &asked, &cached);
                    (hits, None, cached, HashMap::new())
                }
            })
            .await;
        let _ = this.update(cx, |_, cx| {
            let mut s = STATE.write().unwrap();
            if s.generation != generation {
                return;
            }
            if !ids.is_empty() {
                s.ids = ids;
                s.listed = Some(Instant::now());
            }
            if !roots.is_empty() {
                s.roots = roots;
            }
            s.query = q;
            s.hits = hits;
            s.status = status;
            cx.notify();
        });
    })
    .detach();
}
