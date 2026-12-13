#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod collections;
mod db;
mod tools;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use injekt2::shard::Instance;
use std::{path::PathBuf, time::SystemTime};
const BLUE: Color32 = Color32::from_rgb(65, 145, 220);
const MUTED: Color32 = Color32::from_rgb(160, 178, 198);
const PANEL: Color32 = Color32::from_rgb(30, 40, 54);
const BG: Color32 = Color32::from_rgb(23, 31, 43);
const GREEN: Color32 = Color32::from_rgb(91, 188, 151);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Data,
    Properties,
    Visualization,
    Activity,
    Maintenance,
    Collections,
    Tools,
}
impl Tab {
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "Dashboard",
            Self::Data => "Data",
            Self::Properties => "Properties",
            Self::Visualization => "Visualization",
            Self::Activity => "Activity",
            Self::Maintenance => "Maintenance",
            Self::Collections => "Data Collections",
            Self::Tools => "Administration",
        }
    }
    const ALL: [Self; 8] = [
        Self::Overview,
        Self::Data,
        Self::Properties,
        Self::Visualization,
        Self::Activity,
        Self::Maintenance,
        Self::Collections,
        Self::Tools,
    ];
}
struct Event {
    time: String,
    action: String,
    detail: String,
    ok: bool,
}
struct Database {
    path: PathBuf,
    instance: Instance,
    events: Vec<Event>,
}
impl Database {
    fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    fn size(&self) -> u64 {
        std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
    }
    fn pairs(&self) -> &[db::Pair] {
        self.instance.get_file_content()
    }
    fn event(&mut self, action: &str, detail: &str, ok: bool) {
        let time = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            % 86400;
        self.events.push(Event {
            time: format!(
                "{:02}:{:02}:{:02} UTC",
                time / 3600,
                time / 60 % 60,
                time % 60
            ),
            action: action.into(),
            detail: detail.into(),
            ok,
        });
        if self.events.len() > 1000 {
            self.events.remove(0);
        }
    }
}
#[derive(Clone)]
enum Editor {
    Insert,
    Edit(db::Pair),
    Delete(db::Pair),
}
struct App {
    databases: Vec<Database>,
    active: Option<usize>,
    tab: Tab,
    filter: String,
    key: String,
    value: String,
    editor: Option<Editor>,
    status: String,
    status_ok: bool,
    confirm_checkpoint: bool,
    graph_limit: usize,
    show_values: bool,
    collections: collections::Collections,
    tools: tools::Tools,
    search_mode: usize,
    monitor: bool,
    last_poll: std::time::Instant,
    stamps: std::collections::HashMap<PathBuf, (u64, SystemTime)>,
}
impl Default for App {
    fn default() -> Self {
        Self {
            databases: vec![],
            active: None,
            tab: Tab::Overview,
            filter: String::new(),
            key: String::new(),
            value: String::new(),
            editor: None,
            status: "Ready. Open an Injekt database to begin.".into(),
            status_ok: true,
            confirm_checkpoint: false,
            graph_limit: 16,
            show_values: false,
            collections: collections::Collections::default(),
            tools: tools::Tools::default(),
            search_mode: 0,
            monitor: false,
            last_poll: std::time::Instant::now(),
            stamps: Default::default(),
        }
    }
}
fn bytes(n: u64) -> String {
    if n >= 1_048_576 {
        format!("{:.1} MiB", n as f64 / 1_048_576.)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
fn short(s: &str, max: usize) -> String {
    let mut t: String = s.chars().take(max).collect();
    if s.chars().nth(max).is_some() {
        t.push('…');
    }
    t
}
impl App {
    fn save_workspace(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Workspace", &["json"])
            .set_file_name("injekt-workspace.json")
            .save_file()
        {
            let v = serde_json::json!({"version":1,"databases":self.databases.iter().map(|d|&d.path).collect::<Vec<_>>(),"collections":self.collections.save(),"graph_limit":self.graph_limit,"monitor":self.monitor,"tab":self.tab.name()});
            let result = serde_json::to_vec_pretty(&v)
                .map_err(|e| e.to_string())
                .and_then(|b| {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(p)
                        .and_then(|mut f| std::io::Write::write_all(&mut f, &b))
                        .map_err(|e| e.to_string())
                });
            match result {
                Ok(()) => self.set_status("Workspace saved (paths and settings only).", true),
                Err(e) => self.set_status(e, false),
            }
        }
    }
    fn load_workspace(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("Workspace", &["json"])
            .pick_file()
        else {
            return;
        };
        let result = (|| -> Result<(), String> {
            let v: serde_json::Value =
                serde_json::from_reader(std::fs::File::open(p).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if v["version"] != 1 {
                return Err("Unsupported workspace version".into());
            }
            let paths: Vec<PathBuf> =
                serde_json::from_value(v["databases"].clone()).map_err(|e| e.to_string())?;
            let mut c = collections::Collections::default();
            c.load(v["collections"].clone())?;
            let mut databases = vec![];
            for path in paths {
                if databases.iter().any(|d: &Database| d.path == path) {
                    continue;
                }
                let instance = db::open(&path, false)?;
                databases.push(Database {
                    path,
                    instance,
                    events: vec![],
                });
            }
            self.databases = databases;
            self.collections = c;
            self.active = if self.databases.is_empty() {
                None
            } else {
                Some(0)
            };
            self.graph_limit = v["graph_limit"].as_u64().unwrap_or(16).clamp(4, 32) as usize;
            self.monitor = v["monitor"].as_bool().unwrap_or(false);
            self.tab = Tab::ALL
                .into_iter()
                .find(|t| Some(t.name()) == v["tab"].as_str())
                .unwrap_or(Tab::Overview);
            self.editor = None;
            self.tools = Default::default();
            self.stamps.clear();
            Ok(())
        })();
        match result {
            Ok(()) => self.set_status("Workspace restored", true),
            Err(e) => self.set_status(e, false),
        }
    }
    fn monitor_tick(&mut self, ctx: &egui::Context) {
        self.tools.poll(ctx);
        if self.tools.refresh_needed {
            self.tools.refresh_needed = false;
            for d in &mut self.databases {
                let _ = db::refresh(&mut d.instance);
            }
        }
        if !self.monitor {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        if self.last_poll.elapsed() < std::time::Duration::from_secs(2) {
            return;
        }
        self.last_poll = std::time::Instant::now();
        for d in &mut self.databases {
            if let Ok(m) = std::fs::metadata(&d.path) {
                if let Ok(t) = m.modified() {
                    let stamp = (m.len(), t);
                    if self.stamps.get(&d.path) != Some(&stamp) {
                        match db::refresh(&mut d.instance) {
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
    fn set_status(&mut self, msg: impl Into<String>, ok: bool) {
        self.status = msg.into();
        self.status_ok = ok;
    }
    fn select(&mut self, index: usize) {
        self.active = Some(index);
        self.editor = None;
        self.filter.clear();
        self.confirm_checkpoint = false;
    }
    fn open(&mut self, create: bool) {
        let dialog = rfd::FileDialog::new().add_filter("Injekt database", &["dat"]);
        let path = if create {
            dialog.set_file_name("database.dat").save_file()
        } else {
            dialog.pick_file()
        };
        let Some(path) = path else { return };
        if let Some(i) = self.databases.iter().position(|d| d.path == path) {
            self.select(i);
            return;
        }
        match db::open(&path, create) {
            Ok(instance) => {
                let mut d = Database {
                    path,
                    instance,
                    events: vec![],
                };
                d.event(
                    if create { "Create" } else { "Open" },
                    "Database loaded",
                    true,
                );
                self.databases.push(d);
                self.select(self.databases.len() - 1);
                self.tab = Tab::Overview;
                self.set_status("Database loaded.", true);
            }
            Err(e) => self.set_status(e, false),
        }
    }
    fn close(&mut self) {
        if let Some(i) = self.active {
            self.databases.remove(i);
            self.active = if self.databases.is_empty() {
                None
            } else {
                Some(i.min(self.databases.len() - 1))
            };
            self.editor = None;
            self.confirm_checkpoint = false;
            self.set_status("Database closed.", true);
        }
    }
    fn operation(&mut self, action: &str, result: Result<(), String>) {
        let (msg, ok) = match result {
            Ok(()) => (format!("{action} completed."), true),
            Err(e) => (format!("{action}: {e}"), false),
        };
        if let Some(i) = self.active {
            self.databases[i].event(action, &msg, ok);
        }
        self.set_status(msg, ok);
    }
    fn refresh(&mut self) {
        if let Some(i) = self.active {
            let r = db::refresh(&mut self.databases[i].instance);
            self.operation("Refresh", r);
        }
    }
    fn export(&mut self) {
        let Some(i) = self.active else { return };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Legacy Injekt snapshot", &["dat"])
            .set_file_name("export.dat")
            .save_file()
        {
            let r = self.databases[i]
                .instance
                .export_legacy(path)
                .map_err(|e| e.to_string());
            self.operation("Legacy export", r);
        }
    }
    fn checkpoint(&mut self) {
        if let Some(i) = self.active {
            let r = self.databases[i]
                .instance
                .write_all()
                .map_err(|e| e.to_string());
            self.operation("Checkpoint", r);
        }
        self.confirm_checkpoint = false;
    }
    fn submit(&mut self) {
        let (Some(i), Some(editor)) = (self.active, self.editor.clone()) else {
            return;
        };
        let d = &mut self.databases[i].instance;
        let (action, r) = match editor {
            Editor::Insert => ("Insert", db::insert(d, &self.key, &self.value)),
            Editor::Edit(old) => ("Update", db::change(d, &old, Some(&self.value))),
            Editor::Delete(old) => ("Delete", db::change(d, &old, None)),
        };
        if r.is_ok() {
            self.editor = None;
        }
        self.operation(action, r);
    }
    fn edit(&mut self, editor: Editor) {
        match &editor {
            Editor::Insert => {
                self.key.clear();
                self.value.clear();
            }
            Editor::Edit(p) | Editor::Delete(p) => {
                self.key = p.0.clone();
                self.value = p.1.clone();
            }
        }
        self.editor = Some(editor);
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(7.);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("OBJECT EXPLORER")
                    .small()
                    .strong()
                    .color(MUTED),
            );
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.small_button("+ New").clicked() {
                self.open(true);
            }
            if ui.small_button("Open").clicked() {
                self.open(false);
            }
        });
        ui.add_space(8.);
        ui.label(RichText::new("LOCAL DATABASES").small().color(MUTED));
        let mut choice = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, d) in self.databases.iter().enumerate() {
                let selected = self.active == Some(i);
                if ui
                    .selectable_label(selected, format!("▣  {}", d.name()))
                    .on_hover_text(d.path.display().to_string())
                    .clicked()
                {
                    choice = Some((i, Tab::Overview));
                }
                if selected {
                    ui.indent(i, |ui| {
                        for t in Tab::ALL {
                            if ui
                                .selectable_label(self.tab == t, format!("›  {}", t.name()))
                                .clicked()
                            {
                                choice = Some((i, t));
                            }
                        }
                    });
                }
            }
        });
        if let Some((i, t)) = choice {
            if self.active != Some(i) {
                self.select(i);
            }
            self.tab = t;
        }
        if self.databases.is_empty() {
            ui.add_space(12.);
            ui.label(RichText::new("No databases open").color(MUTED));
        }
    }
    fn metric(ui: &mut egui::Ui, title: &str, value: String) {
        egui::Frame::new()
            .fill(PANEL)
            .corner_radius(5)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_min_width(105.);
                ui.label(RichText::new(title).small().color(MUTED));
                ui.label(RichText::new(value).size(23.).strong().color(BLUE));
            });
    }
    fn dashboard(&self, ui: &mut egui::Ui, i: usize) {
        let d = &self.databases[i];
        let payload: u64 = d
            .pairs()
            .iter()
            .map(|(k, v)| (k.len() + v.len()) as u64)
            .sum();
        ui.heading("Database dashboard");
        ui.label(RichText::new(d.path.display().to_string()).color(MUTED));
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            Self::metric(ui, "ENTRIES", d.pairs().len().to_string());
            Self::metric(ui, "FILE SIZE", bytes(d.size()));
            Self::metric(ui, "KEY + VALUE BYTES", bytes(payload));
            Self::metric(ui, "SESSION OPERATIONS", d.events.len().to_string());
        });
        ui.add_space(20.);
        ui.heading("Database overview");
        ui.label("Embedded local key-value storage");
        ui.label("Injekt2 0.8.0 · UTF-8 strings · durable snapshots");
        ui.add_space(12.);
        ui.heading("Recent activity");
        for e in d.events.iter().rev().take(8) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&e.time).color(MUTED));
                ui.label(RichText::new(&e.action).color(if e.ok {
                    GREEN
                } else {
                    Color32::LIGHT_RED
                }));
                ui.label(&e.detail);
            });
            ui.separator();
        }
    }
    fn data(&mut self, ui: &mut egui::Ui, i: usize) {
        ui.horizontal(|ui| {
            ui.heading("Key / value editor");
            if ui.button("+ Insert").clicked() {
                self.edit(Editor::Insert);
            }
            if ui.button("Refresh").clicked() {
                self.refresh();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Search keys or values")
                    .desired_width(250.),
            );
            ui.checkbox(&mut self.show_values, "Show values");
            egui::ComboBox::from_id_salt("search_mode")
                .selected_text(["Contains", "Exact", "Prefix", "Suffix", "Regex"][self.search_mode])
                .show_ui(ui, |ui| {
                    for (i, s) in ["Contains", "Exact", "Prefix", "Suffix", "Regex"]
                        .iter()
                        .enumerate()
                    {
                        ui.selectable_value(&mut self.search_mode, i, *s);
                    }
                });
        });
        let d = &self.databases[i];
        let query = self.filter.to_lowercase();
        let regex = regex::RegexBuilder::new(&self.filter)
            .case_insensitive(true)
            .build();
        if self.search_mode == 4 {
            if let Err(e) = &regex {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
        let matches_text = |s: &str| {
            let lower = s.to_lowercase();
            match self.search_mode {
                1 => lower == query,
                2 => lower.starts_with(&query),
                3 => lower.ends_with(&query),
                4 => regex.as_ref().is_ok_and(|r| r.is_match(s)),
                _ => lower.contains(&query),
            }
        };
        let matches: Vec<_> = d
            .pairs()
            .iter()
            .filter(|(k, v)| {
                query.is_empty() || matches_text(k) || (self.show_values && matches_text(v))
            })
            .collect();
        ui.label(
            RichText::new(format!("{} of {} entries", matches.len(), d.pairs().len())).color(MUTED),
        );
        let mut edit = None;
        egui::Frame::new()
            .fill(PANEL)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("KEY");
                    ui.add_space(100.);
                    ui.strong("VALUE / UTF-8 SIZE");
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("data_grid").show_rows(
                    ui,
                    32.,
                    matches.len(),
                    |ui, range| {
                        for n in range {
                            let p = matches[n];
                            ui.push_id(n, |ui| {
                                ui.horizontal(|ui| {
                                    let width = (ui.available_width() * 0.30).clamp(85., 230.);
                                    ui.add_sized(
                                        [width, 25.],
                                        egui::Label::new(
                                            RichText::new(short(&p.0, 42)).monospace(),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&p.0);
                                    let width = (ui.available_width() - 115.).max(60.);
                                    let value = if self.show_values {
                                        short(&p.1, 80)
                                    } else {
                                        format!("Hidden · {}", bytes(p.1.len() as u64))
                                    };
                                    ui.add_sized([width, 25.], egui::Label::new(value).truncate());
                                    if ui.small_button("Edit").clicked() {
                                        edit = Some(Editor::Edit(p.clone()));
                                    }
                                    if ui.small_button("Delete").clicked() {
                                        edit = Some(Editor::Delete(p.clone()));
                                    }
                                });
                            });
                        }
                    },
                );
            });
        if let Some(e) = edit {
            self.edit(e);
        }
    }
    fn properties(&self, ui: &mut egui::Ui, i: usize) {
        let d = &self.databases[i];
        ui.heading("Database properties");
        ui.add_space(12.);
        egui::Grid::new("props")
            .striped(true)
            .spacing([24., 12.])
            .show(ui, |ui| {
                for (k, v) in [
                    ("Name", d.name()),
                    ("Path", d.path.display().to_string()),
                    ("Storage engine", "Injekt2 0.8.0".into()),
                    ("Model", "String key / string value".into()),
                    ("File size", bytes(d.size())),
                    ("Entry count", d.pairs().len().to_string()),
                    ("Scope", "Local filesystem".into()),
                    ("Concurrency", "Cooperating Injekt2 processes".into()),
                ] {
                    ui.label(RichText::new(k).color(MUTED));
                    ui.label(v);
                    ui.end_row();
                }
            });
    }
    fn visualization(&mut self, ui: &mut egui::Ui, i: usize) {
        ui.heading("Database visualization");
        ui.label(RichText::new("One database connected to its stored keys. Edges represent membership, not foreign keys.").color(MUTED));
        ui.add(egui::Slider::new(&mut self.graph_limit, 4..=32).text("Maximum visible keys"));
        let d = &self.databases[i];
        let rows = d.pairs();
        let n = rows.len().min(self.graph_limit);
        let w = ui.available_width().max(300.);
        let height = 350.;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 5., PANEL);
        let center = Pos2::new(rect.left() + 90., rect.center().y);
        let root = Rect::from_center_size(center, Vec2::new(145., 54.));
        painter.rect_filled(root, 6., Color32::from_rgb(32, 86, 135));
        painter.text(
            center,
            Align2::CENTER_CENTER,
            short(&d.name(), 21),
            FontId::proportional(13.),
            Color32::WHITE,
        );
        if n == 0 {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "No stored keys",
                FontId::proportional(14.),
                MUTED,
            );
        }
        let cols = if w > 720. {
            4
        } else if w > 530. {
            3
        } else {
            2
        };
        let max_per_col = (n + cols - 1) / cols;
        let span = (w - 190.) / cols as f32;
        for (j, (k, v)) in rows.iter().take(n).enumerate() {
            let c = j % cols;
            let r = j / cols;
            let step = (height - 32.) / max_per_col.max(1) as f32;
            let node = Pos2::new(
                rect.left() + 180. + span * (c as f32 + 0.5),
                rect.top() + 16. + step * (r as f32 + 0.5),
            );
            let nr =
                Rect::from_center_size(node, Vec2::new((span - 8.).max(30.), step.min(42.) - 4.));
            painter.line_segment(
                [root.right_center(), nr.left_center()],
                Stroke::new(1.0_f32, Color32::from_rgb(66, 88, 110)),
            );
            painter.rect_filled(nr, 4., Color32::from_rgb(46, 62, 79));
            let label = if span > 90. {
                format!("{}  ·  {}", short(k, 12), bytes(v.len() as u64))
            } else {
                short(k, 8)
            };
            painter.text(
                node,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.),
                Color32::WHITE,
            );
            let resp = ui
                .interact(nr, ui.id().with(("node", j)), egui::Sense::click())
                .on_hover_text(format!("Key: {}\nValue size: {}", k, bytes(v.len() as u64)));
            if resp.clicked() {
                self.filter = k.clone();
                self.tab = Tab::Data;
            }
        }
        ui.label(format!("Showing {n} of {} keys", rows.len()));
        ui.add_space(15.);
        ui.heading("Largest values by UTF-8 byte length");
        let mut top: Vec<_> = rows.iter().collect();
        top.sort_unstable_by_key(|p| std::cmp::Reverse(p.1.len()));
        let max = top.first().map(|p| p.1.len()).unwrap_or(1).max(1);
        for (k, v) in top.into_iter().take(10) {
            ui.horizontal(|ui| {
                ui.add_sized([145., 20.], egui::Label::new(short(k, 22)).truncate());
                ui.add(
                    egui::ProgressBar::new(v.len() as f32 / max as f32)
                        .desired_width((ui.available_width() - 85.).max(40.))
                        .fill(BLUE),
                );
                ui.label(bytes(v.len() as u64));
            });
        }
    }
    fn activity(&self, ui: &mut egui::Ui, i: usize) {
        ui.heading("Session activity");
        ui.label("Operations performed by this application; not a persistent database audit log.");
        ui.separator();
        for e in self.databases[i].events.iter().rev() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&e.time).color(MUTED));
                ui.label(RichText::new(&e.action).color(if e.ok {
                    GREEN
                } else {
                    Color32::LIGHT_RED
                }));
                ui.label(&e.detail);
            });
            ui.separator();
        }
    }
    fn maintenance(&mut self, ui: &mut egui::Ui) {
        ui.heading("Database maintenance");
        ui.add_space(12.);
        ui.label("Refresh reads committed changes from other cooperating processes.");
        if ui.button("Refresh database").clicked() {
            self.refresh();
        }
        ui.separator();
        ui.label("Checkpoint compacts the database into a durable native snapshot. Keep backups before upgrading older files.");
        if ui.button("Force checkpoint").clicked() {
            self.confirm_checkpoint = true;
        }
        if self.confirm_checkpoint {
            ui.horizontal(|ui| {
                ui.label("Confirm checkpoint?");
                if ui.button("Confirm").clicked() {
                    self.checkpoint();
                }
                if ui.button("Cancel").clicked() {
                    self.confirm_checkpoint = false;
                }
            });
        }
        ui.separator();
        ui.label("Legacy export creates a separate .dat file readable by older Injekt versions. It does not retain checksums or journal history.");
        if ui.button("Export legacy snapshot…").clicked() {
            self.export();
        }
        ui.separator();
        ui.label(
            RichText::new(
                "No SQL, tables, joins, server connections or cross-database transactions.",
            )
            .color(MUTED),
        );
    }
    fn editor_window(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.editor.clone() {
            let mut open = true;
            let title = match e {
                Editor::Insert => "Insert entry",
                Editor::Edit(_) => "Edit entry",
                Editor::Delete(_) => "Delete entry",
            };
            egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(450.)
                .show(ctx, |ui| {
                    ui.label("Key");
                    ui.add_enabled(
                        matches!(e, Editor::Insert),
                        egui::TextEdit::singleline(&mut self.key).desired_width(f32::INFINITY),
                    );
                    if matches!(e, Editor::Delete(_)) {
                        ui.label(
                            RichText::new("Permanently delete this entry?")
                                .color(Color32::LIGHT_RED),
                        );
                    } else {
                        ui.label("Value");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.value)
                                .desired_rows(6)
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(
                            RichText::new("Leading and trailing whitespace is trimmed.")
                                .small()
                                .color(MUTED),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(if matches!(e, Editor::Delete(_)) {
                                "Confirm delete"
                            } else {
                                "Commit"
                            })
                            .clicked()
                        {
                            self.submit();
                        }
                        if ui.button("Cancel").clicked() {
                            self.editor = None;
                        }
                    });
                    if !self.status_ok {
                        ui.label(RichText::new(&self.status).color(Color32::LIGHT_RED));
                    }
                });
            if !open {
                self.editor = None;
            }
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.monitor_tick(ctx);
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.label(RichText::new("INJEKT ADMIN").strong().color(BLUE));
                ui.separator();
                ui.menu_button("File", |ui| {
                    if ui.button("Save workspace as...").clicked() {
                        self.save_workspace();
                        ui.close_menu();
                    }
                    if ui.button("Open workspace...").clicked() {
                        self.load_workspace();
                        ui.close_menu();
                    }
                    if ui.button("New database…").clicked() {
                        self.open(true);
                        ui.close_menu();
                    }
                    if ui.button("Open database…").clicked() {
                        self.open(false);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(self.active.is_some(), egui::Button::new("Close database"))
                        .clicked()
                    {
                        self.close();
                        ui.close_menu();
                    }
                });
                ui.menu_button("Tools", |ui| {
                    if ui
                        .add_enabled(self.active.is_some(), egui::Button::new("Refresh"))
                        .clicked()
                    {
                        self.refresh();
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(self.active.is_some(), egui::Button::new("Maintenance"))
                        .clicked()
                    {
                        self.tab = Tab::Maintenance;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Help", |ui| {
                    ui.label("Injekt Admin 0.2.0");
                    ui.label("Uses the real Injekt2 0.8.0 library.");
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("+ Create").clicked() {
                    self.open(true);
                }
                if ui.button("Open…").clicked() {
                    self.open(false);
                }
                if ui
                    .add_enabled(self.active.is_some(), egui::Button::new("Refresh"))
                    .clicked()
                {
                    self.refresh();
                }
                if ui
                    .add_enabled(self.active.is_some(), egui::Button::new("Close"))
                    .clicked()
                {
                    self.close();
                }
                ui.separator();
                ui.checkbox(&mut self.monitor, "Auto-refresh (2s)");
            });
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if self.status_ok { "●" } else { "!" }).color(
                    if self.status_ok {
                        GREEN
                    } else {
                        Color32::LIGHT_RED
                    },
                ));
                ui.label(&self.status);
            });
        });
        egui::SidePanel::left("browser")
            .resizable(true)
            .default_width(225.)
            .min_width(165.)
            .show(ctx, |ui| self.sidebar(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(i) = self.active {
                ui.horizontal_wrapped(|ui| {
                    for t in Tab::ALL {
                        if ui.selectable_label(self.tab == t, t.name()).clicked() {
                            self.tab = t;
                        }
                    }
                });
                ui.separator();
                ui.add_space(7.);
                if self.tab == Tab::Data {
                    self.data(ui, i);
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                        Tab::Overview => self.dashboard(ui, i),
                        Tab::Properties => self.properties(ui, i),
                        Tab::Visualization => self.visualization(ui, i),
                        Tab::Activity => self.activity(ui, i),
                        Tab::Maintenance => self.maintenance(ui),
                        Tab::Collections => self.collections.ui(ui, &self.databases),
                        Tab::Tools => self.tools.ui(ui, &self.databases, i),
                        Tab::Data => {}
                    });
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(75.);
                    ui.label(RichText::new("Injekt Admin").size(36.).color(BLUE).strong());
                    ui.label("Explore and manage your embedded Injekt databases.");
                    ui.add_space(22.);
                    if ui.button("Open an existing .dat file").clicked() {
                        self.open(false);
                    }
                    if ui.button("Create a new database").clicked() {
                        self.open(true);
                    }
                });
            }
        });
        self.editor_window(ctx);
    }
}
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200., 780.])
            .with_min_inner_size([780., 520.]),
        ..Default::default()
    };
    eframe::run_native(
        "Injekt Admin",
        options,
        Box::new(|cc| {
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG;
            v.window_fill = PANEL;
            v.selection.bg_fill = Color32::from_rgb(37, 76, 115);
            v.widgets.inactive.bg_fill = PANEL;
            cc.egui_ctx.set_visuals(v);
            Ok(Box::new(App::default()))
        }),
    )
}
