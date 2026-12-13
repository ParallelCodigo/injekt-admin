#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod collections;
mod db;
mod engine;
mod tools;
mod typed_model;
mod typed_ui;
mod v1_ui;
use collections::{Collections, Definition, Source};
use db::Pair;
use gpui::{prelude::*, *};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{Input, InputState, Textarea, TextareaState},
};

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
const BG: u32 = 0x171f2b;
const PANEL: u32 = 0x1e2836;
const BORDER: u32 = 0x405164;
const BLUE: u32 = 0x4191dc;
const MUTED: u32 = 0xa0b2c6;
const FG: u32 = 0xe2e8f0;
const TABS: [&str; 8] = [
    "Dashboard",
    "Data",
    "Properties",
    "Visualization",
    "Activity",
    "Maintenance",
    "Data Collections",
    "Administration",
];
const MODES: [&str; 6] = [
    "Backup / transfer",
    "Compare",
    "Transactions / console",
    "Integrity / storage",
    "Profiler / benchmark",
    "Engine 1.0",
];
const SEARCH: [&str; 5] = ["Contains", "Exact", "Prefix", "Suffix", "Regex"];
enum Field {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}
impl Field {
    fn element(&self, disabled: bool) -> AnyElement {
        match self {
            Self::Single(x) => Input::new(x).disabled(disabled).into_any_element(),
            Self::Multi(x) => Textarea::new(x).disabled(disabled).into_any_element(),
        }
    }
}
struct Event {
    time: String,
    action: String,
    detail: String,
    ok: bool,
}
struct Database {
    path: PathBuf,
    instance: Option<db::Cached>,
    readonly_rows: Vec<Pair>,
    typed_rows: Option<injekt2::database::TypedRows>,
    events: Vec<Event>,
    settings: engine::Settings,
}
impl Database {
    fn load(path: PathBuf, create: bool, settings: engine::Settings) -> Result<Self, String> {
        if (create && typed_model::typed_name(&path)) || (!create && typed_model::is_typed(&path)?)
        {
            let typed_rows = typed_model::load(&path, &settings, create)?;
            let readonly_rows = typed_model::projection(&typed_rows);
            return Ok(Self {
                path,
                instance: None,
                readonly_rows,
                typed_rows: Some(typed_rows),
                events: vec![],
                settings,
            });
        }
        let (instance, readonly_rows) = if settings.read_only {
            if create {
                return Err("Cannot create a read-only database".into());
            }
            (None, engine::read_pairs(&path, &settings)?)
        } else {
            (Some(db::open_with(&path, create, &settings)?), vec![])
        };
        Ok(Self {
            path,
            instance,
            readonly_rows,
            typed_rows: None,
            events: vec![],
            settings,
        })
    }
    fn refresh(&mut self) -> Result<(), String> {
        if self.typed_rows.is_some() {
            let rows = typed_model::load(&self.path, &self.settings, false)?;
            self.readonly_rows = typed_model::projection(&rows);
            self.typed_rows = Some(rows);
            return Ok(());
        }
        if let Some(instance) = &mut self.instance {
            db::refresh(instance)
        } else {
            self.readonly_rows = engine::read_pairs(&self.path, &self.settings)?;
            Ok(())
        }
    }
    fn apply_settings(&mut self, next: engine::Settings) -> Result<(), String> {
        if self.typed_rows.is_some() {
            let rows = typed_model::load(&self.path, &next, false)?;
            self.readonly_rows = typed_model::projection(&rows);
            self.typed_rows = Some(rows);
            self.settings = next;
            return Ok(());
        }
        if next.read_only {
            let rows = engine::read_pairs(&self.path, &next)?;
            self.instance = None;
            self.readonly_rows = rows;
        } else {
            self.instance = Some(db::open_with(&self.path, false, &next)?);
            self.readonly_rows.clear();
        }
        self.settings = next;
        Ok(())
    }
    fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    fn pairs(&self) -> &[Pair] {
        self.instance
            .as_ref()
            .map(db::Cached::get_file_content)
            .unwrap_or(&self.readonly_rows)
    }
    fn value_len(&self, j: usize) -> usize {
        self.typed_rows
            .as_ref()
            .map(|r| typed_model::len(&r[j].1))
            .unwrap_or_else(|| self.pairs()[j].1.len())
    }
    fn value_preview(&self, j: usize, shown: bool) -> String {
        if let Some(r) = &self.typed_rows {
            typed_model::preview(&r[j].1, shown)
        } else if shown {
            short(&self.pairs()[j].1, 80)
        } else {
            format!("Hidden | {}", bytes(self.value_len(j) as u64))
        }
    }
    fn size(&self) -> u64 {
        std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
    }
    fn event(&mut self, action: &str, detail: &str, ok: bool) {
        let t = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            % 86400;
        self.events.push(Event {
            time: format!("{:02}:{:02}:{:02} UTC", t / 3600, t / 60 % 60, t % 60),
            action: action.into(),
            detail: detail.into(),
            ok,
        });
        if self.events.len() > 1000 {
            self.events.remove(0);
        }
    }
}
fn bytes(n: u64) -> String {
    if n >= 1048576 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
fn short(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().nth(n).is_some() {
        out.push('…')
    }
    out
}
fn panel() -> Div {
    div()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_sm()
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
}
fn heading(s: impl Into<SharedString>) -> Div {
    div()
        .text_lg()
        .font_weight(FontWeight::SEMIBOLD)
        .child(s.into())
}
fn muted(s: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(rgb(MUTED)).child(s.into())
}
fn row() -> Div {
    div().flex().items_center().gap_2().flex_wrap()
}
fn btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    cx: &mut Context<Admin>,
    f: impl Fn(&mut Admin, &mut Window, &mut Context<Admin>) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .debug_selector(|| label.to_string())
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .cursor_pointer()
        .px_2()
        .py_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(if active { 0x254c73 } else { PANEL }))
        .hover(|d| d.bg(rgb(0x33465a)))
        .child(label)
        .on_click(cx.listener(move |a, _, w, c| {
            f(a, w, c);
            c.notify();
        }))
}
#[derive(Clone)]
enum Edit {
    Insert,
    Update(Pair),
    Delete(Pair),
    TypedUpdate((String, injekt2::database::Value)),
    TypedDelete((String, injekt2::database::Value)),
}
#[derive(Clone)]
struct Revision {
    path: PathBuf,
    before: Vec<Pair>,
    after: Vec<Pair>,
}
#[derive(Clone)]
struct DragSource(Source);
impl Render for DragSource {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        panel().child(
            self.0
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        )
    }
}
struct Admin {
    databases: Vec<Database>,
    active: Option<usize>,
    tab: usize,
    menu: usize,
    search: usize,
    show_values: bool,
    show_collection_values: bool,
    sidebar_width: f32,
    resizing: bool,
    filter: Field,
    key: Field,
    value: Field,
    editor: Option<Edit>,
    typed_binary: bool,
    name: Field,
    category: Field,
    category_edit: Field,
    measurements: Vec<(String, f64)>,
    range: Field,
    lookup: Field,
    group_name: Field,
    script: Field,
    bench: Field,
    settings_json: Field,
    settings_target: Option<PathBuf>,
    typed_path: Option<PathBuf>,
    query_start: Field,
    query_end: Field,
    binary_key: Field,
    binary_hex: Field,
    batch_json: Field,
    collections: Collections,
    source: usize,
    group: usize,
    graph_limit: usize,
    mode: usize,
    other: usize,
    status: String,
    ok: bool,
    output: String,
    base: Option<(PathBuf, Vec<Pair>)>,
    draft: Vec<Pair>,
    undo: Vec<Revision>,
    redo: Vec<Revision>,
    monitor: bool,
    stamps: HashMap<PathBuf, (u64, SystemTime)>,
    busy: bool,
    confirm_checkpoint: bool,
}
impl Admin {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut mk = |hint: &str, multi: bool| {
            if multi {
                let x = cx.new(|c| TextareaState::new(w, c).placeholder(hint.to_string()));
                cx.observe(&x, |_, _, c| c.notify()).detach();
                Field::Multi(x)
            } else {
                let x = cx.new(|c| InputState::new(w, c).placeholder(hint.to_string()));
                cx.observe(&x, |_, _, c| c.notify()).detach();
                Field::Single(x)
            }
        };
        Self {
            databases: vec![],
            active: None,
            tab: 0,
            menu: 0,
            search: 0,
            show_values: false,
            show_collection_values: false,
            sidebar_width: 225.,
            resizing: false,
            filter: mk("Search keys or values", false),
            key: mk("Key", false),
            value: mk("Value", true),
            editor: None,
            typed_binary: false,
            name: mk("Collection name", false),
            category: mk("Category", false),
            category_edit: mk("New category", false),
            measurements: vec![],
            range: mk("All rows, or e.g. 1-20", false),
            lookup: mk("Find slice by first key", false),
            group_name: mk("Collection group name", false),
            script: mk("SET key<TAB>value", true),
            bench: mk("Entries (100-10000)", false),
            settings_json: mk("Load current settings before editing", true),
            settings_target: None,
            typed_path: None,
            query_start: mk("Prefix / start / exact key", false),
            query_end: mk("Range end (exclusive)", false),
            binary_key: mk("Binary key", false),
            binary_hex: mk("Hex bytes, e.g. 00 ff 80", true),
            batch_json: mk("JSON array of edits", true),
            collections: Default::default(),
            source: 0,
            group: 0,
            graph_limit: 16,
            mode: 0,
            other: 0,
            status: "Ready. Open an Injekt database to begin.".into(),
            ok: true,
            output: String::new(),
            base: None,
            draft: vec![],
            undo: vec![],
            redo: vec![],
            monitor: false,
            stamps: Default::default(),
            busy: false,
            confirm_checkpoint: false,
        }
    }
    fn text(e: &Field, cx: &App) -> String {
        match e {
            Field::Single(x) => x.read(cx).value().to_string(),
            Field::Multi(x) => x.read(cx).value().to_string(),
        }
    }
    fn set(e: &Field, s: String, w: &mut Window, cx: &mut Context<Self>) {
        match e {
            Field::Single(x) => x.update(cx, |x, c| x.set_value(s, w, c)),
            Field::Multi(x) => x.update(cx, |x, c| x.set_value(s, w, c)),
        };
    }
    fn status(&mut self, s: impl Into<String>, ok: bool) {
        self.status = s.into();
        self.ok = ok;
    }
    fn report(&mut self, action: &str, r: Result<String, String>) {
        let (ok, msg) = match r {
            Ok(s) => (true, s),
            Err(s) => (false, s),
        };
        if let Some(i) = self.active {
            self.databases[i].event(action, &msg, ok)
        }
        self.status(format!("{action}: {msg}"), ok);
    }
    fn select(&mut self, i: usize) {
        self.settings_target = None;
        self.active = Some(i);
        self.editor = None;
        self.confirm_checkpoint = false;
        self.menu = 0;
    }
    fn open(&mut self, create: bool, cx: &mut Context<Self>) {
        self.open_mode(create, false, cx);
    }
    fn open_mode(&mut self, create: bool, read_only: bool, cx: &mut Context<Self>) {
        self.open_dialog(create, read_only, "database.dat", cx);
    }
    fn open_dialog(&mut self, create: bool, read_only: bool, name: &str, cx: &mut Context<Self>) {
        if self.busy {
            self.status("Wait for the current operation to finish.", false);
            return;
        }
        self.busy = true;
        if create {
            let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let receiver = cx.prompt_for_new_path(&dir, Some(name));
            cx.spawn(async move |this, cx| {
                let result = receiver
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|x| x.map_err(|e| e.to_string()));
                let _ = this.update(cx, |a, c| {
                    a.busy = false;
                    match result {
                        Ok(p) => a.open_selected(p, true, read_only),
                        Err(e) => a.status(e, false),
                    }
                    c.notify();
                });
            })
            .detach();
        } else {
            let receiver = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Open Injekt database".into()),
            });
            cx.spawn(async move |this, cx| {
                let result = receiver
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|x| x.map_err(|e| e.to_string()));
                let _ = this.update(cx, |a, c| {
                    a.busy = false;
                    match result {
                        Ok(p) => {
                            a.open_selected(p.and_then(|mut paths| paths.pop()), false, read_only)
                        }
                        Err(e) => a.status(e, false),
                    }
                    c.notify();
                });
            })
            .detach();
        }
    }
    fn open_selected(&mut self, p: Option<PathBuf>, create: bool, read_only: bool) {
        if let Some(path) = p {
            if let Some(i) = self.databases.iter().position(|d| {
                d.path == path
                    || (d
                        .path
                        .canonicalize()
                        .ok()
                        .zip(path.canonicalize().ok())
                        .is_some_and(|(a, b)| a == b))
            }) {
                if read_only && !self.busy {
                    let mut settings = self.databases[i].settings.clone();
                    settings.read_only = true;
                    if let Err(e) = self.databases[i].apply_settings(settings) {
                        self.status(e, false);
                        return;
                    }
                }
                self.select(i);
                return;
            }
            let settings = engine::Settings {
                read_only,
                ..Default::default()
            };
            match Database::load(path, create, settings) {
                Ok(mut d) => {
                    d.event(
                        if create { "Create" } else { "Open" },
                        "Database loaded",
                        true,
                    );
                    self.databases.push(d);
                    self.select(self.databases.len() - 1);
                    self.tab = 0;
                    self.status("Database loaded.", true);
                }
                Err(e) => self.status(e, false),
            }
        }
    }
    fn close(&mut self) {
        if self.busy {
            return;
        }
        self.settings_target = None;
        if let Some(i) = self.active {
            self.databases.remove(i);
            self.source = self.source.min(self.databases.len().saturating_sub(1));
            self.other = self.other.min(self.databases.len().saturating_sub(1));
            self.active = if self.databases.is_empty() {
                None
            } else {
                Some(i.min(self.databases.len() - 1))
            };
            self.editor = None;
            self.confirm_checkpoint = false;
            self.status("Database closed.", true)
        }
    }
    fn refresh(&mut self) {
        if let Some(i) = self.active {
            let r = self.databases[i]
                .refresh()
                .map(|_| "Database refreshed".into());
            self.report("Refresh", r)
        }
    }
    fn refresh_all(&mut self) {
        for d in &mut self.databases {
            if let Err(e) = d.refresh() {
                d.event("Refresh", &e, false);
            }
        }
    }
    fn tick(&mut self) {
        if !self.monitor || self.busy {
            return;
        }
        for d in &mut self.databases {
            if let Ok(m) = std::fs::metadata(&d.path) {
                if let Ok(t) = m.modified() {
                    let stamp = (m.len(), t);
                    if self.stamps.get(&d.path) != Some(&stamp) {
                        match d.refresh() {
                            Ok(()) => {
                                self.stamps.insert(d.path.clone(), stamp);
                                d.event("Monitor", "Refreshed current database", true);
                            }
                            Err(e) => d.event("Monitor", &e, false),
                        }
                    }
                }
            }
        }
    }
    fn save_workspace(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Workspace", &["json"])
            .set_file_name("injekt-workspace.json")
            .save_file()
        {
            let v = serde_json::json!({"version":1,"databases":self.databases.iter().map(|d|&d.path).collect::<Vec<_>>(),"collections":self.collections.save(),"graph_limit":self.graph_limit,"monitor":self.monitor,"tab":TABS[self.tab],"engine_settings":self.databases.iter().map(|d|(&d.path,&d.settings)).collect::<Vec<_>>()});
            let r = (|| -> Result<String, String> {
                use std::io::Write;
                let b = serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(p)
                    .and_then(|mut f| f.write_all(&b))
                    .map_err(|e| e.to_string())?;
                Ok("Workspace saved".into())
            })();
            self.report("Workspace", r)
        }
    }
    fn load_workspace(&mut self) {
        if self.busy {
            return;
        }
        let Some(p) = rfd::FileDialog::new()
            .add_filter("Workspace", &["json"])
            .pick_file()
        else {
            return;
        };
        let r = (|| -> Result<String, String> {
            let v: serde_json::Value =
                serde_json::from_reader(std::fs::File::open(p).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if v["version"] != 1 {
                return Err("Unsupported workspace version".into());
            }
            let paths: Vec<PathBuf> =
                serde_json::from_value(v["databases"].clone()).map_err(|e| e.to_string())?;
            let mut c = Collections::default();
            c.load(v["collections"].clone())?;
            let settings: Vec<(PathBuf, engine::Settings)> = serde_json::from_value(
                v.get("engine_settings")
                    .cloned()
                    .unwrap_or(serde_json::json!([])),
            )
            .map_err(|e| e.to_string())?;
            let mut databases = vec![];
            for path in paths {
                if databases.iter().any(|d: &Database| d.path == path) {
                    continue;
                }
                let selected = settings
                    .iter()
                    .find(|(p, _)| p == &path)
                    .map(|(_, s)| s.clone())
                    .unwrap_or_default();
                databases.push(Database::load(path, false, selected)?);
            }
            self.databases = databases;
            self.settings_target = None;
            self.source = 0;
            self.other = 0;
            self.measurements.clear();
            self.collections = c;
            self.active = if self.databases.is_empty() {
                None
            } else {
                Some(0)
            };
            self.graph_limit = v["graph_limit"].as_u64().unwrap_or(16).clamp(4, 32) as usize;
            self.monitor = v["monitor"].as_bool().unwrap_or(false);
            self.tab = TABS
                .iter()
                .position(|t| Some(*t) == v["tab"].as_str())
                .unwrap_or(0);
            self.editor = None;
            self.base = None;
            self.draft.clear();
            self.undo.clear();
            self.redo.clear();
            self.stamps.clear();
            Ok("Workspace restored".into())
        })();
        self.report("Workspace", r)
    }
    fn edit(&mut self, e: Edit, w: &mut Window, cx: &mut Context<Self>) {
        if !self.writable() {
            return;
        }
        let (k, v) = match &e {
            Edit::Insert => (String::new(), String::new()),
            Edit::Update(p) | Edit::Delete(p) => p.clone(),
            Edit::TypedUpdate((k, v)) | Edit::TypedDelete((k, v)) => (
                k.clone(),
                match v {
                    injekt2::database::Value::Text(t) => t.clone(),
                    injekt2::database::Value::Binary(b) => typed_model::hex(b),
                },
            ),
        };
        Self::set(&self.key, k, w, cx);
        Self::set(&self.value, v, w, cx);
        self.typed_binary = matches!(
            &e,
            Edit::TypedUpdate((_, injekt2::database::Value::Binary(_)))
                | Edit::TypedDelete((_, injekt2::database::Value::Binary(_)))
        );
        self.editor = Some(e);
    }
    fn submit(&mut self, cx: &App) {
        if !self.writable() {
            return;
        }
        let (Some(i), Some(e)) = (self.active, self.editor.clone()) else {
            return;
        };
        let k = Self::text(&self.key, cx);
        let v = Self::text(&self.value, cx);
        if self.databases[i].typed_rows.is_some() {
            use injekt2::database::Value;
            let old = match &e {
                Edit::TypedUpdate(p) | Edit::TypedDelete(p) => Some(p),
                Edit::Insert => None,
                _ => {
                    self.status("Invalid typed editor state", false);
                    return;
                }
            };
            let v = if matches!(e, Edit::TypedDelete(_)) {
                None
            } else if self.typed_binary {
                match engine::parse_hex(&v) {
                    Ok(b) => Some(Value::Binary(b)),
                    Err(e) => {
                        self.status(e, false);
                        return;
                    }
                }
            } else {
                Some(Value::Text(v))
            };
            let r = typed_model::change(&mut self.databases[i], old, &k, v);
            if r.is_ok() {
                self.editor = None;
            }
            self.report("Typed edit", r.map(|_| "Committed".into()));
            return;
        }
        let Some(d) = self.databases[i].instance.as_mut() else {
            self.status("Read-only database", false);
            return;
        };
        let (a, r) = match e {
            Edit::Insert => ("Insert", db::insert(d, &k, &v)),
            Edit::Update(p) => ("Update", db::change(d, &p, Some(&v))),
            Edit::Delete(p) => ("Delete", db::change(d, &p, None)),
            _ => ("Edit", Err("Invalid text editor state".into())),
        };
        if r.is_ok() {
            self.editor = None
        }
        self.report(a, r.map(|_| "Committed".into()));
    }
    fn job(
        &mut self,
        cx: &mut Context<Self>,
        action: &str,
        refresh: bool,
        f: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.output = format!("{action} running...");
        let action = action.to_owned();
        let task = cx.background_executor().spawn(async move {
            let t = Instant::now();
            let r = f();
            (r, t.elapsed())
        });
        cx.spawn(async move |this, cx| {
            let (r, t) = task.await;
            let _ = this.update(cx, |a, cx| {
                a.busy = false;
                let ok = r.is_ok();
                if action == "Cold open" {
                    a.measurements
                        .push((action.clone(), t.as_secs_f64() * 1000.));
                    if a.measurements.len() > 1000 {
                        a.measurements.remove(0);
                    }
                }
                a.output = format!(
                    "{action} ({:.2} ms): {}",
                    t.as_secs_f64() * 1000.,
                    r.unwrap_or_else(|e| e)
                );
                if refresh && ok {
                    a.refresh_all();
                }
                a.status(
                    format!("{action} {}", if ok { "completed" } else { "failed" }),
                    ok,
                );
                cx.notify();
            });
        })
        .detach();
    }
    fn metric(label: &str, v: String) -> Div {
        panel()
            .min_w(px(110.))
            .child(muted(label.to_owned()))
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(BLUE))
                    .child(v),
            )
    }
    fn dashboard(&self, i: usize) -> Div {
        let d = &self.databases[i];
        let payload = d
            .pairs()
            .iter()
            .enumerate()
            .map(|(j, p)| p.0.len() + d.value_len(j))
            .sum::<usize>();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("Database dashboard"))
            .child(muted(d.path.display().to_string()))
            .child(muted(if d.settings.read_only {
                "Read-only session"
            } else {
                "Read/write session"
            }))
            .child(
                row()
                    .child(Self::metric("ENTRIES", d.pairs().len().to_string()))
                    .child(Self::metric("FILE SIZE", bytes(d.size())))
                    .child(Self::metric("KEY + VALUE BYTES", bytes(payload as u64)))
                    .child(Self::metric(
                        "SESSION OPERATIONS",
                        d.events.len().to_string(),
                    )),
            )
            .child(heading("Database overview"))
            .child("Embedded local key-value storage")
            .child(muted(if d.typed_rows.is_some() {
                "Injekt2 1.1.0 | native typed snapshots"
            } else {
                "Injekt2 1.1.0 | UTF-8 strings | durable snapshots"
            }))
            .child(heading("Recent activity"))
            .children(d.events.iter().rev().take(8).map(event_row))
    }
    fn data(&mut self, i: usize, cx: &mut Context<Self>) -> Div {
        let q = Self::text(&self.filter, cx);
        let lower = q.to_lowercase();
        let re = regex::RegexBuilder::new(&q).case_insensitive(true).build();
        let mode = self.search;
        let matcher = |s: &str| {
            let l = s.to_lowercase();
            match mode {
                1 => l == lower,
                2 => l.starts_with(&lower),
                3 => l.ends_with(&lower),
                4 => re.as_ref().is_ok_and(|r| r.is_match(s)),
                _ => l.contains(&lower),
            }
        };
        let indices: Vec<usize> = self.databases[i]
            .pairs()
            .iter()
            .enumerate()
            .filter(|(_, p)| q.is_empty() || matcher(&p.0) || (self.show_values && matcher(&p.1)))
            .map(|(j, _)| j)
            .collect();
        let count = indices.len();
        let total = self.databases[i].pairs().len();
        let controls = row()
            .child(muted(if self.databases[i].settings.read_only {
                "Read-only"
            } else {
                "Read/write"
            }))
            .child(heading("Key / value editor"))
            .child(btn("insert", "+ Insert", false, cx, |a, w, c| {
                a.edit(Edit::Insert, w, c)
            }))
            .child(btn("refresh-data", "Refresh", false, cx, |a, _, _| {
                a.refresh()
            }));
        let filter = row()
            .child("Filter")
            .child(div().w(px(260.)).child(self.filter.element(false)))
            .child(btn(
                "search-mode",
                SEARCH[self.search],
                false,
                cx,
                |a, _, _| a.search = (a.search + 1) % 5,
            ))
            .child(btn(
                "show-values",
                if self.show_values {
                    "Hide values"
                } else {
                    "Show values"
                },
                self.show_values,
                cx,
                |a, _, _| a.show_values = !a.show_values,
            ));
        let mut root = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(controls)
            .child(filter)
            .child(muted(format!("{count} of {total} entries")));
        if mode == 4 {
            if let Err(e) = re {
                root = root.child(div().text_color(rgb(0xff8585)).child(e.to_string()));
            }
        }
        if let Some(e) = self.editor.clone() {
            let delete = matches!(e, Edit::Delete(_) | Edit::TypedDelete(_));
            let insert = matches!(e, Edit::Insert);
            root = root.child(
                panel()
                    .child(heading(if delete {
                        "Confirm delete"
                    } else if insert {
                        "Insert entry"
                    } else {
                        "Edit entry"
                    }))
                    .child("Key")
                    .child(self.key.element(!insert))
                    .when(!delete, |d| {
                        d.child("Value")
                            .child(div().h(px(110.)).child(self.value.element(false)))
                            .when(self.databases[i].typed_rows.is_some(), |d| {
                                d.child(btn(
                                    "typed-kind",
                                    if self.typed_binary {
                                        "Binary (hex)"
                                    } else {
                                        "Text (UTF-8)"
                                    },
                                    self.typed_binary,
                                    cx,
                                    |a, _, _| a.typed_binary = !a.typed_binary,
                                ))
                            })
                            .when(self.databases[i].typed_rows.is_none(), |d| {
                                d.child(muted("Leading and trailing whitespace is trimmed."))
                            })
                    })
                    .when(delete, |d| d.child("Permanently delete this entry?"))
                    .child(
                        row()
                            .child(btn(
                                "commit-edit",
                                if delete { "Confirm delete" } else { "Commit" },
                                true,
                                cx,
                                |a, _, c| a.submit(c),
                            ))
                            .child(btn("cancel-edit", "Cancel", false, cx, |a, _, _| {
                                a.editor = None
                            })),
                    ),
            );
        }
        let shown = self.show_values;
        root.child(
            row()
                .bg(rgb(PANEL))
                .p_2()
                .child(div().w(px(230.)).child("KEY"))
                .child(div().flex_1().child("VALUE / TYPE / SIZE")),
        )
        .child(
            uniform_list(
                "data-grid",
                count,
                cx.processor(move |a, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|n| {
                            let j = *indices.get(n)?;
                            let p = a.databases.get(i)?.pairs().get(j)?.clone();
                            let preview = a.databases[i].value_preview(j, shown);
                            Some(
                                div()
                                    .flex()
                                    .items_center()
                                    .h(px(34.))
                                    .px_2()
                                    .gap_2()
                                    .border_b_1()
                                    .border_color(rgb(BORDER))
                                    .child(
                                        div().w(px(230.)).overflow_hidden().child(short(&p.0, 42)),
                                    )
                                    .child(div().flex_1().overflow_hidden().child(preview))
                                    .child(btn(("edit", j), "Edit", false, cx, move |a, w, c| {
                                        if let Some(e) = a
                                            .databases
                                            .get(i)
                                            .and_then(|d| d.typed_rows.as_ref())
                                            .and_then(|r| r.get(j))
                                            .cloned()
                                            .map(Edit::TypedUpdate)
                                            .or_else(|| {
                                                a.databases
                                                    .get(i)?
                                                    .pairs()
                                                    .get(j)
                                                    .cloned()
                                                    .map(Edit::Update)
                                            })
                                        {
                                            a.edit(e, w, c)
                                        }
                                    }))
                                    .child(btn(
                                        ("delete", j),
                                        "Delete",
                                        false,
                                        cx,
                                        move |a, w, c| {
                                            if let Some(e) = a
                                                .databases
                                                .get(i)
                                                .and_then(|d| d.typed_rows.as_ref())
                                                .and_then(|r| r.get(j))
                                                .cloned()
                                                .map(Edit::TypedDelete)
                                                .or_else(|| {
                                                    a.databases
                                                        .get(i)?
                                                        .pairs()
                                                        .get(j)
                                                        .cloned()
                                                        .map(Edit::Delete)
                                                })
                                            {
                                                a.edit(e, w, c)
                                            }
                                        },
                                    )),
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .h(px(420.)),
        )
    }
    fn properties(&self, i: usize) -> Div {
        let d = &self.databases[i];
        let pairs = [
            ("Name", d.name()),
            ("Path", d.path.display().to_string()),
            ("Storage engine", "Injekt2 1.1.0".into()),
            (
                "Access",
                if d.settings.read_only {
                    "Read-only".into()
                } else {
                    "Read/write".into()
                },
            ),
            (
                "Model",
                if d.typed_rows.is_some() {
                    "INJ3 typed text/binary".into()
                } else {
                    "INJ2 string key/value".into()
                },
            ),
            ("File size", bytes(d.size())),
            ("Entry count", d.pairs().len().to_string()),
            ("Scope", "Local filesystem".into()),
            ("Concurrency", "Cooperating Injekt2 processes".into()),
        ];
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(heading("Database properties"))
            .children(pairs.into_iter().map(|(k, v)| {
                row()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .py_2()
                    .child(div().w(px(160.)).text_color(rgb(MUTED)).child(k))
                    .child(v)
            }))
    }
    fn visual(&self, i: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let d = &self.databases[i];
        let n = d.pairs().len().min(self.graph_limit);
        let width = (f32::from(window.viewport_size().width) - self.sidebar_width - 40.).max(300.);
        let height = 350.;
        let cols = if width > 720. {
            4
        } else if width > 530. {
            3
        } else {
            2
        };
        let per_col = n.div_ceil(cols).max(1);
        let span = (width - 190.) / cols as f32;
        let step = (height - 32.) / per_col as f32;
        let coords: Vec<(f32, f32)> = (0..n)
            .map(|j| {
                (
                    180. + span * (j % cols) as f32,
                    16. + step * (j / cols) as f32 + step / 2.,
                )
            })
            .collect();
        let edges = coords.clone();
        let mut graph = div()
            .relative()
            .h(px(height))
            .w_full()
            .bg(rgb(PANEL))
            .rounded_sm()
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, w, _| {
                        for (x, y) in &edges {
                            let mut p = PathBuilder::stroke(px(1.));
                            p.move_to(bounds.origin + point(px(162.5), px(height / 2.)));
                            p.line_to(bounds.origin + point(px(*x + 4.), px(*y)));
                            if let Ok(p) = p.build() {
                                w.paint_path(p, rgb(BORDER));
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(17.5))
                    .top(px(height / 2. - 27.))
                    .w(px(145.))
                    .h(px(54.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgb(0x205687))
                    .rounded_sm()
                    .child(short(&d.name(), 21)),
            );
        if n == 0 {
            graph = graph.child(
                div()
                    .absolute()
                    .left(px(190.))
                    .top(px(166.))
                    .text_color(rgb(MUTED))
                    .child("No stored keys"),
            );
        }
        for (j, ((k, _v), (x, y))) in d.pairs().iter().take(n).zip(coords).enumerate() {
            let key = k.clone();
            let label = if span > 90. {
                format!("{} · {}", short(k, 12), bytes(d.value_len(j) as u64))
            } else {
                short(k, 8)
            };
            let nh = step.min(42.) - 4.;
            graph = graph.child(
                div()
                    .absolute()
                    .left(px(x + 4.))
                    .top(px(y - nh / 2.))
                    .w(px((span - 8.).max(30.)))
                    .h(px(nh))
                    .child(
                        btn(("node", j), label, false, cx, move |a, w, c| {
                            Self::set(&a.filter, key.clone(), w, c);
                            a.search = 1;
                            a.tab = 1;
                        })
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .text_xs(),
                    ),
            );
        }
        let mut top: Vec<_> = d
            .pairs()
            .iter()
            .enumerate()
            .map(|(j, p)| (&p.0, d.value_len(j)))
            .collect();
        top.sort_unstable_by_key(|p| std::cmp::Reverse(p.1));
        let max = top.first().map(|p| p.1).unwrap_or(1).max(1);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("Database visualization"))
            .child(muted("Database-to-key membership, not foreign keys."))
            .child(
                row()
                    .child(btn("graph-less", "−", false, cx, |a, _, _| {
                        a.graph_limit = a.graph_limit.saturating_sub(4).max(4)
                    }))
                    .child(format!("Maximum visible keys: {}", self.graph_limit))
                    .child(btn("graph-more", "+", false, cx, |a, _, _| {
                        a.graph_limit = (a.graph_limit + 4).min(32)
                    })),
            )
            .child(graph)
            .child(muted(format!("Showing {n} of {} keys", d.pairs().len())))
            .child(heading("Largest values by stored byte length"))
            .children(top.into_iter().take(10).map(|(k, v)| {
                row()
                    .child(div().w(px(145.)).child(short(k, 22)))
                    .child(
                        div()
                            .w(px(220. * v as f32 / max as f32))
                            .h(px(12.))
                            .bg(rgb(BLUE)),
                    )
                    .child(bytes(v as u64))
            }))
    }
    fn maintenance(&self, cx: &mut Context<Self>) -> Div {
        if let Some(i) = self.active {
            if self.databases[i].typed_rows.is_some() {
                return self.typed_active_ui(i, cx);
            }
        }
        let mut out = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("Database maintenance"))
            .child(muted(
                "Refresh reads committed changes from cooperating processes.",
            ))
            .child(btn(
                "maint-refresh",
                "Refresh database",
                false,
                cx,
                |a, _, _| a.refresh(),
            ))
            .child(btn(
                "legacy-export",
                "Export legacy snapshot...",
                false,
                cx,
                |a, _, c| {
                    if let Some(i) = a.active {
                        if let Some(dest) = rfd::FileDialog::new()
                            .add_filter("Legacy DAT", &["dat"])
                            .set_file_name("export.dat")
                            .save_file()
                        {
                            let p = a.databases[i].path.clone();
                            let s = a.databases[i].settings.clone();
                            a.job(c, "Legacy export", false, move || {
                                s.open(&p, true)?
                                    .export_legacy(dest)
                                    .map_err(|e| e.to_string())?;
                                Ok("Exported".into())
                            })
                        }
                    }
                },
            ));
        if let Some(i) = self.active {
            out = out.child(self.integrity_ui(i, cx));
        }
        out.child(
            panel()
                .child(heading("Operation output"))
                .children(self.output.lines().map(|s| div().child(s.to_owned()))),
        )
        .child(muted(
            "No SQL, tables, joins, servers or cross-database transactions.",
        ))
    }
}
fn event_row(e: &Event) -> Div {
    row()
        .border_b_1()
        .border_color(rgb(BORDER))
        .py_1()
        .child(muted(e.time.clone()))
        .child(
            div()
                .text_color(rgb(if e.ok { 0x5bbc97 } else { 0xff8585 }))
                .child(e.action.clone()),
        )
        .child(e.detail.clone())
}
impl Admin {
    fn collections_ui(&self, cx: &mut Context<Self>) -> Div {
        let mut out = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("Data Collections"))
            .child(muted(
                "Build named, ordered collections of borrowed Injekt key-value slices (Blob).",
            ))
            .child(
                row()
                    .child(div().w(px(210.)).child(self.name.element(false)))
                    .child(div().w(px(160.)).child(self.category.element(false)))
                    .child(btn(
                        "new-collection",
                        "+ New collection",
                        false,
                        cx,
                        |a, _, c| {
                            let n = Self::text(&a.name, c).trim().to_owned();
                            if n.is_empty() || a.collections.items.iter().any(|d| d.name == n) {
                                a.status("Enter a unique, nonempty name.", false);
                                return;
                            }
                            a.collections.items.push(Definition {
                                name: n,
                                category: Self::text(&a.category, c),
                                sources: vec![],
                            });
                            a.collections.active = Some(a.collections.items.len() - 1);
                        },
                    )),
            );
        let mut tabs = row();
        for (i, d) in self.collections.items.iter().enumerate() {
            tabs = tabs.child(btn(
                ("collection", i),
                d.name.clone(),
                self.collections.active == Some(i),
                cx,
                move |a, w, c| {
                    a.collections.active = Some(i);
                    Self::set(&a.lookup, String::new(), w, c);
                    Self::set(
                        &a.category_edit,
                        a.collections.items[i].category.clone(),
                        w,
                        c,
                    );
                },
            ));
        }
        out = out.child(tabs);
        let mut groups = panel()
            .child(heading("Collection Groups (BlobCollection)"))
            .child(
                row()
                    .child(div().w(px(220.)).child(self.group_name.element(false)))
                    .child(btn("new-group", "New group", false, cx, |a, _, c| {
                        let n = Self::text(&a.group_name, c).trim().to_owned();
                        if !n.is_empty() && !a.collections.groups.iter().any(|g| g.0 == n) {
                            a.collections.groups.push((n, vec![]));
                            a.group = a.collections.groups.len() - 1;
                        }
                    })),
            );
        for (i, (name, members)) in self.collections.groups.iter().enumerate() {
            let mut g = panel().child(row().child(heading(name.clone())).child(btn(
                ("remove-group", i),
                "Remove group",
                false,
                cx,
                move |a, _, _| {
                    a.collections.groups.remove(i);
                    a.group = 0;
                },
            )));
            for (j, d) in self.collections.items.iter().enumerate() {
                let name = d.name.clone();
                let selected = members.contains(&name);
                g = g.child(btn(
                    SharedString::from(format!("group-{i}-{j}")),
                    format!("{} {name}", if selected { "[x]" } else { "[ ]" }),
                    selected,
                    cx,
                    move |a, _, _| {
                        let m = &mut a.collections.groups[i].1;
                        if m.contains(&name) {
                            m.retain(|n| n != &name);
                        } else {
                            m.push(name.clone());
                        }
                    },
                ));
            }
            let mut blobs = injekt2::local::BlobCollection::new();
            let mut missing = 0;
            let mut typed_count = 0;
            for n in members {
                if let Some(def) = self.collections.items.iter().find(|d| &d.name == n) {
                    if collections::has_typed(def, &self.databases) {
                        if collections::resolve_mixed(def, &self.databases).is_ok() {
                            typed_count += 1;
                        } else {
                            missing += 1;
                        }
                        continue;
                    }
                }
                if let Some(b) = self
                    .collections
                    .items
                    .iter()
                    .find(|d| &d.name == n)
                    .and_then(|d| collections::resolve(d, &self.databases).ok())
                {
                    blobs.push(b)
                } else {
                    missing += 1;
                }
            }
            groups = groups.child(g.child(muted(format!(
                "{} resolved collections · {missing} unavailable",
                blobs.len() + typed_count
            ))));
        }
        out = out.child(groups);
        let Some(i) = self.collections.active else {
            return out.child(muted("Create a collection to add sources."));
        };
        let Some(def) = self.collections.items.get(i) else {
            return out;
        };
        out = out
            .child(
                row()
                    .child(heading(def.name.clone()))
                    .child(muted(format!("Category: {}", def.category)))
                    .child(div().w(px(160.)).child(self.category_edit.element(false)))
                    .child(btn(
                        "update-category",
                        "Update category",
                        false,
                        cx,
                        move |a, w, c| {
                            let value = Self::text(&a.category_edit, c);
                            a.collections.items[i].category = value;
                            Self::set(&a.category_edit, String::new(), w, c);
                        },
                    ))
                    .child(btn(
                        "remove-collection",
                        "Remove collection",
                        false,
                        cx,
                        move |a, _, _| {
                            let old = a.collections.items.remove(i);
                            for (_, m) in &mut a.collections.groups {
                                m.retain(|n| n != &old.name);
                            }
                            a.collections.active = None;
                        },
                    )),
            )
            .child(heading("Source slices"));
        let mut choices = row();
        for (j, d) in self.databases.iter().enumerate() {
            let src = Source {
                path: d.path.clone(),
                range: None,
            };
            choices = choices.child(
                div()
                    .id(("drag-db", j))
                    .cursor_move()
                    .on_drag(DragSource(src), |s: &DragSource, _, _, cx| {
                        cx.new(|_| s.clone())
                    })
                    .child(btn(
                        ("source", j),
                        d.name(),
                        self.source == j,
                        cx,
                        move |a, _, _| a.source = j,
                    )),
            );
        }
        out = out.child(choices);
        out = out.child(
            row()
                .child(div().w(px(250.)).child(self.range.element(false)))
                .child(btn(
                    "add-source",
                    "Add source slice",
                    false,
                    cx,
                    move |a, _, c| {
                        let Some(d) = a.databases.get(a.source) else {
                            return;
                        };
                        let r = Self::text(&a.range, c);
                        let range = match parse_range(&r, d.pairs().len()) {
                            Ok(r) => r,
                            Err(e) => {
                                a.status(e, false);
                                return;
                            }
                        };
                        a.collections.items[i].sources.push(Source {
                            path: d.path.clone(),
                            range,
                        });
                    },
                )),
        );
        if let Some(d) = self.databases.get(self.source) {
            if let Ok(range) = parse_range(&Self::text(&self.range, cx), d.pairs().len()) {
                out = out.child(
                    div()
                        .id("drag-range")
                        .debug_selector(|| "drag-range".into())
                        .p_2()
                        .bg(rgb(PANEL))
                        .cursor_move()
                        .child("Drag selected source / range")
                        .on_drag(
                            DragSource(Source {
                                path: d.path.clone(),
                                range,
                            }),
                            |s: &DragSource, _, _, cx| cx.new(|_| s.clone()),
                        ),
                );
            }
        }
        out = out.child(
            div()
                .id("drop-source")
                .debug_selector(|| "drop-source".into())
                .p_3()
                .border_1()
                .border_color(rgb(BLUE))
                .child("Drop database or range here")
                .on_drop(cx.listener(move |a, s: &DragSource, _, cx| {
                    if let Some(d) = a.collections.items.get_mut(i) {
                        d.sources.push(s.0.clone());
                    }
                    cx.notify();
                })),
        );
        for (j, s) in def.sources.iter().enumerate() {
            let name = s.path.file_name().unwrap_or_default().to_string_lossy();
            let len = def.sources.len();
            let mut r = row().child(format!(
                "{}. {} ({})",
                j + 1,
                name,
                s.range
                    .map(|(a, b)| format!("rows {}–{b}", a + 1))
                    .unwrap_or("all rows".into())
            ));
            if j > 0 {
                r = r.child(btn(("up", j), "Up", false, cx, move |a, _, _| {
                    a.collections.items[i].sources.swap(j, j - 1)
                }));
            }
            if j + 1 < len {
                r = r.child(btn(("down", j), "Down", false, cx, move |a, _, _| {
                    a.collections.items[i].sources.swap(j, j + 1)
                }));
            }
            out = out.child(r.child(btn(
                ("remove-source", j),
                "Remove",
                false,
                cx,
                move |a, _, _| {
                    a.collections.items[i].sources.remove(j);
                },
            )));
        }
        out=out.child(panel().child(heading("Dependency explorer")).children(def.sources.iter().enumerate().map(|(j,s)|muted(format!("{} → {} {:?}",j+1,s.path.display(),s.range)))).child(btn("copy-code","Copy equivalent Rust code",false,cx,move|a,_,c|{let def=&a.collections.items[i];if collections::has_typed(def,&a.databases){match collections::mixed_code(def,&a.databases){Ok(code)=>{c.write_to_clipboard(ClipboardItem::new_string(code));a.status("Typed Rust code copied",true);},Err(e)=>a.status(e,false)}return;}let mut code=String::from("use injekt2::{local::Blob, shard::Instance};\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n");for(j,s)in def.sources.iter().enumerate(){code.push_str(&format!("    let mut db{j} = Instance::init({:?})?;\n    db{j}.read_data()?;\n",s.path.to_string_lossy()));}code.push_str(&format!("    let mut blob = Blob::new({:?}, {:?});\n",def.category,def.name));for(j,s)in def.sources.iter().enumerate(){let expr=match s.range{Some((a,b))=>format!("db{j}.get_file_content().get({a}..{b}).ok_or(\"range unavailable\")?"),None=>format!("db{j}.get_file_content()")};code.push_str(&format!("    blob.append_content({expr});\n"));}code.push_str("    println!(\"{} pairs\", blob.iter_pairs().count());\n    Ok(())\n}\n");c.write_to_clipboard(ClipboardItem::new_string(code));a.status("Rust code copied",true);})));
        out = out.child(heading("Collection preview")).child(
            row()
                .child(div().w(px(250.)).child(self.lookup.element(false)))
                .child(btn(
                    "collection-values",
                    if self.show_collection_values {
                        "Hide values"
                    } else {
                        "Show values"
                    },
                    self.show_collection_values,
                    cx,
                    |a, _, _| a.show_collection_values = !a.show_collection_values,
                )),
        );
        if collections::has_typed(def, &self.databases) {
            return match collections::resolve_mixed(def, &self.databases) {
                Err(e) => out.child(div().text_color(rgb(0xff8585)).child(e)),
                Ok(slices) => {
                    let q = Self::text(&self.lookup, cx);
                    out = out.child(muted(format!(
                        "{} ordered borrowed slices | {} entries | mixed text and typed values",
                        slices.len(),
                        slices.iter().map(|s| s.len()).sum::<usize>()
                    )));
                    if !q.is_empty() {
                        out = out.child(muted(
                            slices
                                .iter()
                                .find(|s| s.first_key() == Some(q.as_str()))
                                .map(|s| format!("First matching slice: {} entries", s.len()))
                                .unwrap_or("No matching slice".into()),
                        ));
                    }
                    for (j, s) in slices.iter().enumerate() {
                        out = out.child(
                            panel()
                                .child(heading(format!(
                                    "Slice {} | {} | {} entries",
                                    j + 1,
                                    s.first_key().unwrap_or("(empty)"),
                                    s.len()
                                )))
                                .children((0..s.len().min(100)).map(|n| {
                                    let (k, v) = s.preview(n, self.show_collection_values);
                                    row().child(div().w(px(180.)).child(short(k, 40))).child(v)
                                }))
                                .when(s.len() > 100, |d| {
                                    d.child(muted("Preview limited to 100 entries."))
                                }),
                        );
                    }
                    out
                }
            };
        }
        match collections::resolve(def, &self.databases) {
            Err(e) => out.child(div().text_color(rgb(0xff8585)).child(e)),
            Ok(blob) => {
                let q = Self::text(&self.lookup, cx);
                out = out.child(muted(format!(
                    "{} ordered slices · {} key-value pairs",
                    blob.get_content().len(),
                    blob.iter_pairs().count()
                )));
                if !q.is_empty() {
                    out = out.child(muted(
                        blob.search_content(&q)
                            .map(|s| format!("First matching slice: {} pairs", s.len()))
                            .unwrap_or("No matching slice".into()),
                    ));
                }
                for (j, s) in blob.get_content().iter().enumerate() {
                    out = out.child(
                        panel()
                            .child(heading(format!(
                                "Slice {} · {} · {} pairs",
                                j + 1,
                                s.first().map(|p| p.0.as_str()).unwrap_or("(empty)"),
                                s.len()
                            )))
                            .children(s.iter().take(100).map(|(k, v)| {
                                row().child(div().w(px(180.)).child(short(k, 40))).child(
                                    if self.show_collection_values {
                                        short(v, 100)
                                    } else {
                                        bytes(v.len() as u64)
                                    },
                                )
                            }))
                            .when(s.len() > 100, |d| {
                                d.child(muted("Preview limited to 100 pairs."))
                            }),
                    );
                }
                out
            }
        }
    }
    fn admin_ui(&self, i: usize, cx: &mut Context<Self>) -> Div {
        if self.databases[i].typed_rows.is_some() {
            return self.typed_active_ui(i, cx);
        }
        let mut out = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("Administration tools"))
            .child(row().children(MODES.iter().enumerate().map(|(j, m)| {
                btn(("mode", j), *m, self.mode == j, cx, move |a, _, _| {
                    a.mode = j
                })
            })));
        if self.busy {
            return out
                .child("Background operation running…")
                .child(muted(self.output.clone()));
        }
        out=match self.mode{
   0=>out.child(muted("Create a logical native snapshot or exchange data. Existing destinations are never overwritten."))
    .child(btn("backup","Backup / export…",false,cx,|a,_,c|{if let(Some(i),Some(dest))=(a.active,rfd::FileDialog::new().add_filter("Injekt / JSON / CSV / TXT",&["dat","json","csv","txt"]).set_file_name("backup.dat").save_file()){let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();a.job(c,"Export",false,move||{if dest.extension().is_some_and(|e|e.eq_ignore_ascii_case("dat")){return engine::backup(&p,&dest,&s);}let rows=engine::read_pairs(&p,&s)?;tools::write_file(&dest,&rows)?;Ok(format!("{} entries exported",rows.len()))});}}))
    .child(btn("restore","Restore into NEW database…",false,cx,|a,_,c|{if let Some(src)=rfd::FileDialog::new().add_filter("Backup",&["dat","json","csv","txt"]).pick_file(){if let Some(dest)=rfd::FileDialog::new().add_filter("Injekt database",&["dat"]).set_file_name("restored.dat").save_file(){let s=a.active.map(|i|a.databases[i].settings.clone()).unwrap_or_default();a.job(c,"Restore",false,move||{if src.extension().is_some_and(|e|e.eq_ignore_ascii_case("dat")){return engine::restore(&src,&dest,&s);}let rows=tools::read_file_with(&src,&s)?;tools::snapshot_with(&dest,&rows,&s)?;Ok(format!("{} entries restored; open the new file",rows.len()))});}}}))
    .child(btn("import","Import into transaction draft…",false,cx,|a,_,_|{if let(Some(i),Some(p))=(a.active,rfd::FileDialog::new().add_filter("Import",&["dat","json","csv","txt"]).pick_file()){match tools::read_file_with(&p,&a.databases[i].settings){Ok(r)=>{a.base=Some((a.databases[i].path.clone(),a.databases[i].pairs().to_vec()));a.draft=r;a.mode=2;a.output="Replacement draft imported; inspect before committing.".into();},Err(e)=>a.output=e}}})).child(muted("TXT uses JSON Lines pairs; CSV uses key,value headers.")),
   1=>{let mut choices=row();for(j,x)in self.databases.iter().enumerate(){choices=choices.child(btn(("compare",j),x.name(),self.other==j,cx,move|a,_,_|a.other=j));}out.child(choices).child(btn("compare-now","Compare committed snapshots",false,cx,|a,_,c|{let(Some(i),Some(other))=(a.active,a.databases.get(a.other))else{return};let p=a.databases[i].path.clone();let q=other.path.clone();let s=a.databases[i].settings.clone();let os=other.settings.clone();a.job(c,"Compare",false,move||compare_with(&p,&q,&s,&os));}))},
   2=>{let mut section=out.child(muted("Stage changes against an exact snapshot; conflicts are rejected."))
    .child(btn("draft-reset","Start / reset transaction from current view",false,cx,|a,_,_|{if let Some(i)=a.active{let d=&a.databases[i];a.base=Some((d.path.clone(),d.pairs().to_vec()));a.draft=d.pairs().to_vec();a.output="Draft created".into();}}))
    .child(muted("SET key<TAB>value | RENAME old<TAB>new | DELETE key | DELETE_PREFIX prefix | GET key | FIND substring"))
    .child(div().h(px(150.)).child(self.script.element(false)))
    .child(row().child(btn("stage","Stage commands",false,cx,|a,_,c|{if a.base.is_none(){a.output="Start a draft first".into();return;}let mut next=a.draft.clone();match tools::apply_commands(&mut next,&Self::text(&a.script,c)){Ok(s)=>{a.draft=next;a.output=format!("Staged only.\n{s}");},Err(e)=>a.output=e}}))
    .child(btn("discard","Discard draft",false,cx,|a,_,_|{a.base=None;a.draft.clear();}))
    .child(btn("commit","Commit staged transaction",true,cx,|a,_,_|a.commit()))
    .child(btn("undo","Undo commit",false,cx,|a,_,_|a.history(false)))
    .child(btn("redo","Redo commit",false,cx,|a,_,_|a.history(true))));
    if let Some((p,b))=&self.base{section=section.child(muted(format!("{}: {} original / {} staged entries",p.display(),b.len(),self.draft.len())));let before:BTreeMap<_,_>=b.iter().map(|p|(&p.0,&p.1)).collect();let after:BTreeMap<_,_>=self.draft.iter().map(|p|(&p.0,&p.1)).collect();let changes:Vec<_>=after.iter().filter(|(k,v)|before.get(*k)!=Some(*v)).map(|(k,_)|format!("+ / ~ {k}")).chain(before.keys().filter(|k|!after.contains_key(*k)).map(|k|format!("- {k}"))).collect();section=section.child(muted(format!("{} changed keys",changes.len()))).children(changes.into_iter().take(100).map(muted));}section},
   3=>out.child(self.integrity_ui(i,cx)),
   5=>out.child(self.engine_ui(i,cx)),
   _=>out.child(btn("time-open","Time cold open",false,cx,|a,_,c|{if let Some(i)=a.active{let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();a.job(c,"Cold open",false,move||{let x=db::open_with(&p,false,&s)?;Ok(format!("{} entries",x.get_file_content().len()))});}})).child(row().child(div().w(px(200.)).child(self.bench.element(false))).child(btn("benchmark","Run isolated benchmark",false,cx,|a,_,c|{let n=Self::text(&a.bench,c).parse::<usize>().unwrap_or(1000).clamp(100,10000);a.job(c,"Benchmark",false,move||benchmark(n));})))
  };
        if self.mode == 4 {
            out = out.children(
                self.measurements
                    .iter()
                    .rev()
                    .take(10)
                    .map(|(name, ms)| muted(format!("{name}: {ms:.2} ms"))),
            );
        }
        out.child(
            panel()
                .child(heading("Operation output"))
                .children(self.output.lines().map(|s| div().child(s.to_owned()))),
        )
        .child(muted(
            "Only local Injekt databases. No SQL or remote server operations.",
        ))
    }
    fn commit(&mut self) {
        if self
            .active
            .is_some_and(|i| self.databases[i].typed_rows.is_some())
        {
            self.status("Use typed editor for INJ3", false);
            return;
        }
        if !self.writable() {
            return;
        }
        let Some((p, b)) = &self.base else {
            self.output = "No draft".into();
            return;
        };
        if self
            .active
            .and_then(|i| self.databases.get(i))
            .is_none_or(|d| &d.path != p)
        {
            self.output = "Select the draft database".into();
            return;
        }
        match tools::checked_replace_with(
            p,
            b,
            &self.draft,
            &self.databases[self.active.unwrap()].settings,
        ) {
            Ok(()) => {
                self.undo.push(Revision {
                    path: p.clone(),
                    before: b.clone(),
                    after: self.draft.clone(),
                });
                if self.undo.len() > 20 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.base = None;
                self.draft.clear();
                self.refresh_all();
                self.output = "Committed atomically".into();
            }
            Err(e) => self.output = e,
        }
    }
    fn history(&mut self, redo: bool) {
        if self
            .active
            .is_some_and(|i| self.databases[i].typed_rows.is_some())
        {
            self.status("Use typed editor for INJ3", false);
            return;
        }
        if !self.writable() {
            return;
        }
        let source = if redo { &mut self.redo } else { &mut self.undo };
        let Some(r) = source.last() else {
            return;
        };
        if self
            .active
            .and_then(|i| self.databases.get(i))
            .is_none_or(|d| d.path != r.path)
        {
            self.output = "Select the revision database".into();
            return;
        }
        let (from, to) = if redo {
            (&r.before, &r.after)
        } else {
            (&r.after, &r.before)
        };
        match tools::checked_replace_with(
            &r.path,
            from,
            to,
            &self.databases[self.active.unwrap()].settings,
        ) {
            Ok(()) => {
                let r = source.pop().unwrap();
                if redo {
                    self.undo.push(r)
                } else {
                    self.redo.push(r)
                }
                self.refresh_all();
                self.output = if redo {
                    "Redo committed".into()
                } else {
                    "Undo committed".into()
                };
            }
            Err(e) => self.output = e,
        }
    }
}
fn parse_range(s: &str, len: usize) -> Result<Option<(usize, usize)>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let (a, b) = s.split_once('-').ok_or("Use first-last, e.g. 1-20")?;
    let a = a.trim().parse::<usize>().map_err(|_| "Invalid first row")?;
    let b = b.trim().parse::<usize>().map_err(|_| "Invalid last row")?;
    if a == 0 || b < a || b > len {
        return Err("Range outside database".into());
    }
    Ok(Some((a - 1, b)))
}
#[cfg(test)]
fn compare(a: &Path, b: &Path) -> Result<String, String> {
    compare_with(a, b, &Default::default(), &Default::default())
}
fn compare_with(
    a: &Path,
    b: &Path,
    sa: &engine::Settings,
    sb: &engine::Settings,
) -> Result<String, String> {
    let a = db::open_with(a, false, sa)?;
    let b = db::open_with(b, false, sb)?;
    let am: BTreeMap<_, _> = a.get_file_content().iter().map(|p| (&p.0, &p.1)).collect();
    let bm: BTreeMap<_, _> = b.get_file_content().iter().map(|p| (&p.0, &p.1)).collect();
    if am.len() != a.get_file_content().len() || bm.len() != b.get_file_content().len() {
        return Err("Duplicate keys prevent unique-key comparison".into());
    }
    let (mut added, mut removed, mut changed) = (0, 0, 0);
    let mut lines = vec![];
    for (k, v) in &bm {
        match am.get(k) {
            None => {
                added += 1;
                if lines.len() < 500 {
                    lines.push(format!("+ {k}"));
                }
            }
            Some(old) if old != v => {
                changed += 1;
                if lines.len() < 500 {
                    lines.push(format!("~ {k}"));
                }
            }
            _ => {}
        }
    }
    for k in am.keys() {
        if !bm.contains_key(k) {
            removed += 1;
            if lines.len() < 500 {
                lines.push(format!("- {k}"));
            }
        }
    }
    Ok(format!(
        "Added {added}, removed {removed}, changed {changed}\n{}",
        lines.join("\n")
    ))
}
fn benchmark(n: usize) -> Result<String, String> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let p = tmp.path().join("benchmark.dat");
    let mut x = db::open(&p, true)?;
    let t = Instant::now();
    x.transaction(|r| {
        r.extend((0..n).map(|i| (format!("key{i}"), "sample value".into())));
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    let write = t.elapsed();
    let t = Instant::now();
    let mut y = db::open(&p, false)?;
    let read = t.elapsed();
    let t = Instant::now();
    y.put("key0", "updated")?;
    let update = t.elapsed();
    let t = Instant::now();
    y.write_all().map_err(|e| e.to_string())?;
    let compact = t.elapsed();
    Ok(format!(
        "{n} entries | batch write {:.2} ms ({:.0}/s) | cold open {:.2} ms | update {:.2} ms | checkpoint {:.2} ms | file {}. RSS not measured.",
        write.as_secs_f64() * 1000.,
        n as f64 / write.as_secs_f64().max(1e-9),
        read.as_secs_f64() * 1000.,
        update.as_secs_f64() * 1000.,
        compact.as_secs_f64() * 1000.,
        bytes(std::fs::metadata(p).map_err(|e| e.to_string())?.len())
    ))
}
impl Render for Admin {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut menu = row()
            .bg(rgb(PANEL))
            .p_2()
            .child(
                div()
                    .text_color(rgb(BLUE))
                    .font_weight(FontWeight::BOLD)
                    .child("INJEKT ADMIN"),
            )
            .child(btn("file-menu", "File", self.menu == 1, cx, |a, _, _| {
                a.menu = if a.menu == 1 { 0 } else { 1 }
            }))
            .child(btn("tools-menu", "Tools", self.menu == 2, cx, |a, _, _| {
                a.menu = if a.menu == 2 { 0 } else { 2 }
            }))
            .child(btn("help-menu", "Help", self.menu == 3, cx, |a, _, _| {
                a.menu = if a.menu == 3 { 0 } else { 3 }
            }));
        menu = match self.menu {
            1 => menu
                .child(btn(
                    "menu-create",
                    "New database...",
                    false,
                    cx,
                    |a, _, c| {
                        a.open(true, c);
                        a.menu = 0;
                    },
                ))
                .child(btn(
                    "menu-open",
                    "Open database...",
                    false,
                    cx,
                    |a, _, c| {
                        a.open(false, c);
                        a.menu = 0;
                    },
                ))
                .child(btn("menu-close", "Close database", false, cx, |a, _, _| {
                    a.close();
                    a.menu = 0;
                }))
                .child(btn(
                    "save-workspace",
                    "Save workspace as…",
                    false,
                    cx,
                    |a, _, _| {
                        a.save_workspace();
                        a.menu = 0;
                    },
                ))
                .child(btn(
                    "open-workspace",
                    "Open workspace…",
                    false,
                    cx,
                    |a, _, _| {
                        a.load_workspace();
                        a.menu = 0;
                    },
                )),
            2 => menu
                .child(btn("menu-refresh", "Refresh", false, cx, |a, _, _| {
                    a.refresh();
                    a.menu = 0;
                }))
                .child(btn("tools-maint", "Maintenance", false, cx, |a, _, _| {
                    a.tab = 5;
                    a.menu = 0;
                }))
                .child(btn(
                    "tools-admin",
                    "Administration",
                    false,
                    cx,
                    |a, _, _| {
                        a.tab = 7;
                        a.menu = 0;
                    },
                )),
            3 => menu.child(muted("Injekt Admin 0.5.0 · GPUI · Injekt2 1.1.0")),
            _ => menu,
        };
        let toolbar = row()
            .p_2()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(btn("create", "+ Create", false, cx, |a, _, c| {
                a.open(true, c)
            }))
            .child(btn("open", "Open…", false, cx, |a, _, c| {
                a.open(false, c)
            }))
            .child(btn("refresh", "Refresh", false, cx, |a, _, _| a.refresh()))
            .child(btn("close", "Close", false, cx, |a, _, _| a.close()))
            .child(btn(
                "monitor",
                if self.monitor {
                    "[x] Auto-refresh (2s)"
                } else {
                    "[ ] Auto-refresh (2s)"
                },
                self.monitor,
                cx,
                |a, _, _| a.monitor = !a.monitor,
            ));
        let toolbar = toolbar
            .child(btn("new-typed", "+ Typed", false, cx, |a, _, c| {
                a.open_dialog(true, false, "database.inj3", c)
            }))
            .child(btn(
                "open-read-only",
                "Open read-only...",
                false,
                cx,
                |a, _, c| a.open_mode(false, true, c),
            ));
        let mut sidebar = div()
            .id("sidebar")
            .w(px(self.sidebar_width))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .overflow_y_scroll()
            .child(muted("OBJECT EXPLORER"))
            .child(
                row()
                    .child(btn("side-new", "+ New", false, cx, |a, _, c| {
                        a.open(true, c)
                    }))
                    .child(btn("side-open", "Open", false, cx, |a, _, c| {
                        a.open(false, c)
                    })),
            )
            .child(muted("LOCAL DATABASES"));
        for (i, d) in self.databases.iter().enumerate() {
            sidebar = sidebar.child(btn(
                ("db", i),
                format!("▣ {}", d.name()),
                self.active == Some(i),
                cx,
                move |a, w, c| {
                    Self::set(&a.filter, String::new(), w, c);
                    a.select(i);
                    a.tab = 0;
                },
            ));
            if self.active == Some(i) {
                for (j, t) in TABS.iter().enumerate() {
                    sidebar = sidebar.child(div().pl_3().child(btn(
                        ("side-tab", j),
                        format!("› {t}"),
                        self.tab == j,
                        cx,
                        move |a, _, _| a.tab = j,
                    )));
                }
            }
        }
        let main = if let Some(i) = self.active {
            let tabs = row().border_b_1().border_color(rgb(BORDER)).p_2().children(
                TABS.iter()
                    .enumerate()
                    .map(|(j, t)| btn(("tab", j), *t, self.tab == j, cx, move |a, _, _| a.tab = j)),
            );
            let content = match self.tab {
                0 => self.dashboard(i),
                1 => self.data(i, cx),
                2 => self.properties(i),
                3 => self.visual(i, window, cx),
                4 => div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(heading("Session activity"))
                    .child(muted(
                        "Operations performed by this application; not a persistent audit log.",
                    ))
                    .children(self.databases[i].events.iter().rev().map(event_row)),
                5 => self.maintenance(cx),
                6 => self.collections_ui(cx),
                _ => self.admin_ui(i, cx),
            };
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(tabs)
                .child(
                    div()
                        .id("workspace")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_3()
                        .child(content),
                )
        } else {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .text_3xl()
                        .text_color(rgb(BLUE))
                        .font_weight(FontWeight::BOLD)
                        .child("Injekt Admin"),
                )
                .child("Explore and manage your embedded Injekt databases.")
                .child(btn(
                    "welcome-open",
                    "Open an existing .dat or .inj3 file",
                    false,
                    cx,
                    |a, _, c| a.open(false, c),
                ))
                .child(btn(
                    "welcome-create",
                    "Create a new database",
                    false,
                    cx,
                    |a, _, c| a.open(true, c),
                ))
        };
        div()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .text_sm()
            .flex()
            .flex_col()
            .child(menu)
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar)
                    .child(
                        div()
                            .id("sidebar-resize")
                            .w(px(4.))
                            .h_full()
                            .bg(rgb(BORDER))
                            .cursor_col_resize()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|a, _, _, c| {
                                    a.resizing = true;
                                    c.notify();
                                }),
                            ),
                    )
                    .child(main),
            )
            .on_mouse_move(cx.listener(|a, e: &MouseMoveEvent, _, c| {
                if a.resizing {
                    a.sidebar_width = f32::from(e.position.x).clamp(165., 450.);
                    c.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|a, _, _, c| {
                    a.resizing = false;
                    c.notify();
                }),
            )
            .child(
                row()
                    .bg(rgb(PANEL))
                    .p_2()
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_color(rgb(if self.ok { 0x5bbc97 } else { 0xff8585 }))
                            .child(if self.ok { "●" } else { "!" }),
                    )
                    .child(self.status.clone()),
            )
    }
}
fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Injekt Admin".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |w, cx| {
                let view = cx.new(|c| {
                    let a = Admin::new(w, c);
                    c.spawn(async move |this, cx| {
                        loop {
                            cx.background_executor().timer(Duration::from_secs(2)).await;
                            if this
                                .update(cx, |a, cx| {
                                    if a.monitor {
                                        a.tick();
                                        cx.notify();
                                    }
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                    a
                });
                cx.new(|cx| Root::new(view, w, cx))
            },
        )
        .detach();
        cx.activate(true);
    });
}
#[cfg(test)]
mod migration_tests {
    use super::parse_range;
    #[test]
    fn ranges() {
        assert_eq!(parse_range("1-3", 3).unwrap(), Some((0, 3)));
        assert!(parse_range("0-2", 3).is_err());
        assert!(parse_range("1-4", 3).is_err());
        assert_eq!(parse_range("", 3).unwrap(), None);
    }
}

#[cfg(test)]
mod parity_tests;

#[cfg(test)]
mod engine_tests;

#[cfg(test)]
mod ui_tests;
