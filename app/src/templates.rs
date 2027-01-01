//! The Templates page: lists of ready-made entries kept on the web
//! (kenon_core::templates), their pictures, and adding them to the mod.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine;
use kenon_core::templates::{self, Picks, Plan, Report, Template};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};

use crate::{reload_project, AppState};

/// Where the lists are: `index.json`, `<id>.json`, `<id>.png` (every
/// Pokemon's and form's icon in one picture) and `pics/<key>/<file>`.
const HOME: &str = "https://raw.githubusercontent.com/OukilIl/kenon-templates/main";
/// Pictures fetched at the same time.
const AT_ONCE: usize = 8;

/// The template that is open.
#[derive(Default)]
pub struct Open(Mutex<Option<(String, Arc<Template>)>>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// What it holds, by list ("species": 72).
    #[serde(default)]
    pub counts: std::collections::BTreeMap<String, usize>,
    /// As a mod's tags: lower case, the first one counts most.
    #[serde(default)]
    pub tags: Vec<String>,
    /// The colour behind the cover, "#3f78c9".
    #[serde(default)]
    pub color: String,
    /// The cover's file; the page gets the picture as a data URL.
    #[serde(default)]
    pub cover: String,
}

#[derive(Deserialize)]
struct Index {
    format: u32,
    templates: Vec<Listed>,
}

/// Gets the files: from the web, kept in the app's cache, or from a folder
/// on this computer (`KENON_TEMPLATES`, to try a list before it is out).
struct Source {
    folder: Option<PathBuf>,
    cache: PathBuf,
    web: reqwest::Client,
}

fn safe(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c))
        && !name.contains("..")
}

impl Source {
    fn new(app: &tauri::AppHandle) -> Result<Self, String> {
        // As the updater does: reqwest comes without one.
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        Ok(Source {
            folder: std::env::var_os("KENON_TEMPLATES").map(PathBuf::from),
            cache: app
                .path()
                .app_cache_dir()
                .map_err(|e| e.to_string())?
                .join("templates"),
            web: reqwest::Client::builder()
                .user_agent("kenon")
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|e| e.to_string())?,
        })
    }

    /// A file by its path. `fresh`: from the web when that works, the kept
    /// one otherwise; else the kept one first.
    async fn get(&self, rel: &str, fresh: bool) -> Result<Vec<u8>, String> {
        if !rel.split('/').all(safe) {
            return Err(format!("{rel} is not a template's file"));
        }
        if let Some(f) = &self.folder {
            return std::fs::read(f.join(rel)).map_err(|e| format!("{rel}: {e}"));
        }
        let kept = self.cache.join(rel);
        if !fresh {
            if let Ok(b) = std::fs::read(&kept) {
                return Ok(b);
            }
        }
        let got = async {
            let r = self
                .web
                .get(format!("{HOME}/{rel}"))
                .send()
                .await?
                .error_for_status()?;
            r.bytes().await
        }
        .await;
        match got {
            Ok(b) => {
                if let Some(dir) = kept.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                // Not kept is fine: it is fetched again.
                let _ = std::fs::write(&kept, &b);
                Ok(b.to_vec())
            }
            Err(e) => std::fs::read(&kept).map_err(|_| {
                if e.is_connect() || e.is_timeout() {
                    "No internet connection.".to_string()
                } else {
                    format!("{rel}: {e}")
                }
            }),
        }
    }
}

fn picture(png: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{b64}")
}

/// The templates there are.
#[tauri::command]
pub async fn templates_list(app: tauri::AppHandle) -> Result<Vec<Listed>, String> {
    let source = Source::new(&app)?;
    let b = source.get("index.json", true).await?;
    let index: Index = serde_json::from_slice(&b).map_err(|e| format!("index.json: {e}"))?;
    if index.format != templates::FORMAT {
        return Err("These templates need a newer kenon.".into());
    }
    let mut out = Vec::new();
    for mut t in index.templates.into_iter().filter(|t| safe(&t.id)) {
        t.cover = match source.get(&t.cover, true).await {
            Ok(b) => picture(&b),
            Err(_) => String::new(),
        };
        // It goes into the page's style.
        let hex = t.color.strip_prefix('#').unwrap_or_default();
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            t.color.clear();
        }
        out.push(t);
    }
    Ok(out)
}

/// A template as the page shows it.
#[derive(Serialize)]
pub struct Shown {
    template: Arc<Template>,
    /// The icons as a data URL, each 32 x 32, in the order of `icons`.
    sheet: Option<String>,
    icons: Vec<String>,
    /// Entries the mod has from templates: "moves/moonblast".
    have: BTreeSet<String>,
}

fn have(state: &AppState) -> BTreeSet<String> {
    let bridge = state.bridge();
    let Some(project) = bridge.as_ref().and_then(|b| b.project()) else {
        return BTreeSet::new();
    };
    templates::notes(project)
        .into_iter()
        .flat_map(|(list, keys)| {
            keys.into_keys()
                .map(move |k| format!("{list}/{k}"))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[tauri::command]
pub async fn template_open(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    open: State<'_, Open>,
    id: String,
) -> Result<Shown, String> {
    let source = Source::new(&app)?;
    let b = source.get(&format!("{id}.json"), true).await?;
    let t = Arc::new(Template::parse(&b).map_err(|e| e.to_string())?);
    let sheet = source.get(&format!("{id}.png"), true).await.ok();
    *open.0.lock().unwrap() = Some((id, t.clone()));
    Ok(Shown {
        icons: t
            .species
            .iter()
            .map(|s| s.entry.key.clone())
            .chain(t.forms.iter().map(|f| f.entry.key.clone()))
            .chain(t.items.iter().map(|i| format!("items/{}", i.key)))
            .collect(),
        sheet: sheet.map(|b| picture(&b)),
        have: have(&state),
        template: t,
    })
}

fn current(open: &Open) -> Result<Arc<Template>, String> {
    open.0
        .lock()
        .unwrap()
        .as_ref()
        .map(|(_, t)| t.clone())
        .ok_or_else(|| "open a template first".to_string())
}

/// What adding the picks would do, and what it would meet.
#[tauri::command]
pub fn template_plan(
    state: State<AppState>,
    open: State<Open>,
    picks: Picks,
) -> Result<Plan, String> {
    let bridge = state.need_bridge()?;
    templates::plan(&bridge, &*current(&open)?, &picks).map_err(|e| e.to_string())
}

/// Adds the picks: their pictures first, then the entries.
#[tauri::command]
pub async fn template_apply(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    open: State<'_, Open>,
    picks: Picks,
) -> Result<Report, String> {
    let bridge = state.need_bridge()?;
    let t = current(&open)?;
    let plan = templates::plan(&bridge, &t, &picks).map_err(|e| e.to_string())?;
    if !plan.refused.is_empty() {
        return Err(plan.refused.join("; "));
    }
    let source = Arc::new(Source::new(&app)?);
    let files: Vec<String> = templates::pictures(&bridge, &t, &plan.picks)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(key, file)| format!("pics/{key}/{file}"))
        .collect();
    let say = |what: &str, done: usize, all: usize| {
        let _ = app.emit("template-progress", (what, done, all));
    };
    let mut done = 0;
    for some in files.chunks(AT_ONCE) {
        say("Pictures", done, files.len());
        let jobs: Vec<_> = some
            .iter()
            .cloned()
            .map(|f| {
                let source = source.clone();
                tauri::async_runtime::spawn(async move { source.get(&f, false).await.err() })
            })
            .collect();
        for j in jobs {
            if let Ok(Some(why)) = j.await {
                // A picture that is not there is left out and reported;
                // without a connection there is nothing to go on with.
                if why.starts_with("No internet") {
                    return Err(why);
                }
            }
            done += 1;
        }
    }
    let app2 = app.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        templates::apply(
            &bridge,
            &t,
            &picks,
            &mut |name, done, all| {
                let _ = app2.emit("template-progress", (name, done, all));
            },
            &mut |key, file| {
                let rel = format!("pics/{key}/{file}");
                let dir = source.folder.as_ref().unwrap_or(&source.cache);
                std::fs::read(dir.join(rel)).ok()
            },
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    // Also after a failure: what was added until then is in the mod.
    reload_project(&state)?;
    report
}
