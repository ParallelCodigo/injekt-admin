use crate::{BLUE, Database, MUTED, short};
use eframe::egui::{self, RichText};
use injekt2::local::Blob;
use std::path::PathBuf;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Source {
    path: PathBuf,
    range: Option<(usize, usize)>,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Definition {
    name: String,
    category: String,
    sources: Vec<Source>,
}
#[derive(Default)]
pub struct Collections {
    groups: Vec<(String, Vec<String>)>,
    group_name: String,
    items: Vec<Definition>,
    active: Option<usize>,
    name: String,
    category: String,
    source_index: usize,
    use_range: bool,
    start: usize,
    end: usize,
    lookup: String,
    message: String,
    show_values: bool,
}
fn resolve<'a>(def: &Definition, databases: &'a [Database]) -> Result<Blob<'a>, String> {
    let mut blob = Blob::new(&def.category, &def.name);
    for s in &def.sources {
        let db = databases
            .iter()
            .find(|d| d.path == s.path)
            .ok_or_else(|| format!("Reopen source: {}", s.path.display()))?;
        let rows = db.pairs();
        let slice = if let Some((a, b)) = s.range {
            rows.get(a..b).ok_or_else(|| {
                format!("Range {}..{} no longer exists in {}", a + 1, b, db.name())
            })?
        } else {
            rows
        };
        blob.append_content(slice);
    }
    Ok(blob)
}
impl Collections {
    pub fn save(&self) -> serde_json::Value {
        serde_json::json!({"definitions":self.items,"groups":self.groups})
    }
    pub fn load(&mut self, v: serde_json::Value) -> Result<(), String> {
        let items: Vec<Definition> =
            serde_json::from_value(v.get("definitions").cloned().ok_or("Missing definitions")?)
                .map_err(|e| e.to_string())?;
        let groups =
            serde_json::from_value(v.get("groups").cloned().unwrap_or(serde_json::json!([])))
                .map_err(|e| e.to_string())?;
        self.items = items;
        self.groups = groups;
        self.active = if self.items.is_empty() { None } else { Some(0) };
        Ok(())
    }
    fn group_ui(&mut self, ui: &mut egui::Ui, databases: &[Database]) {
        egui::CollapsingHeader::new("Collection Groups (BlobCollection)").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.group_name);
                if ui.button("New group").clicked() {
                    let n = self.group_name.trim();
                    if !n.is_empty() && !self.groups.iter().any(|g| g.0 == n) {
                        self.groups.push((n.into(), vec![]));
                        self.group_name.clear();
                    }
                }
            });
            let mut remove = None;
            for (i, (name, members)) in self.groups.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(name.as_str());
                        if ui.button("Remove group").clicked() {
                            remove = Some(i);
                        }
                    });
                    for def in &self.items {
                        let mut selected = members.contains(&def.name);
                        if ui.checkbox(&mut selected, &def.name).changed() {
                            if selected {
                                members.push(def.name.clone());
                            } else {
                                members.retain(|n| n != &def.name);
                            }
                        }
                    }
                    let mut group = injekt2::local::BlobCollection::new();
                    let mut missing = 0;
                    for n in members.iter() {
                        match self
                            .items
                            .iter()
                            .find(|d| &d.name == n)
                            .and_then(|d| resolve(d, databases).ok())
                        {
                            Some(b) => group.push(b),
                            None => missing += 1,
                        }
                    }
                    ui.label(format!(
                        "{} resolved collections, {} unavailable",
                        group.len(),
                        missing
                    ));
                });
            }
            if let Some(i) = remove {
                self.groups.remove(i);
            }
        });
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, databases: &[Database]) {
        ui.heading("Data Collections");
        self.group_ui(ui, databases);
        ui.label(
            RichText::new(
                "Build named, ordered collections of borrowed Injekt key-value slices (Blob).",
            )
            .color(MUTED),
        );
        ui.label("Definitions can be saved in a workspace. Source data is borrowed, not copied.");
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .hint_text("e.g. User preferences")
                    .desired_width(160.),
            );
            ui.label("Category");
            ui.add(
                egui::TextEdit::singleline(&mut self.category)
                    .hint_text("e.g. settings")
                    .desired_width(120.),
            );
            if ui.button("+ New collection").clicked() {
                let name = self.name.trim();
                if name.is_empty() || self.items.iter().any(|d| d.name == name) {
                    self.message = "Enter a unique, nonempty collection name.".into();
                } else {
                    self.items.push(Definition {
                        name: name.into(),
                        category: self.category.trim().into(),
                        sources: vec![],
                    });
                    self.active = Some(self.items.len() - 1);
                    self.name.clear();
                    self.category.clear();
                    self.message = "Collection created.".into();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, d) in self.items.iter().enumerate() {
                if ui
                    .selectable_label(self.active == Some(i), &d.name)
                    .clicked()
                {
                    self.active = Some(i);
                    self.lookup.clear();
                }
            }
        });
        if !self.message.is_empty() {
            ui.label(RichText::new(&self.message).color(BLUE));
        }
        let Some(i) = self.active else {
            ui.label("Create a collection to add sources.");
            return;
        };
        ui.separator();
        let mut delete = false;
        let def = &mut self.items[i];
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.label(RichText::new(&def.name).strong());
            ui.label("Category");
            ui.text_edit_singleline(&mut def.category);
            if ui
                .button("Remove collection")
                .on_hover_text("Removes only this session definition, never database contents.")
                .clicked()
            {
                delete = true;
            }
        });
        if delete {
            let old = self.items.remove(i);
            for (_, members) in &mut self.groups {
                members.retain(|n| n != &old.name);
            }
            self.active = None;
            self.message = "Collection removed. Databases unchanged.".into();
            return;
        }
        ui.heading("Source slices");
        if databases.is_empty() {
            ui.label("Open a database to add a source.");
        } else {
            self.source_index = self.source_index.min(databases.len() - 1);
            egui::ComboBox::from_id_salt("collection_source")
                .selected_text(databases[self.source_index].name())
                .show_ui(ui, |ui| {
                    for (j, d) in databases.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.source_index,
                            j,
                            d.path.display().to_string(),
                        );
                    }
                });
            let db = &databases[self.source_index];
            let len = db.pairs().len();
            ui.checkbox(&mut self.use_range, "Select contiguous row range");
            if self.use_range {
                self.start = self.start.max(1).min(len.max(1));
                self.end = self.end.max(self.start).min(len.max(1));
                ui.horizontal(|ui| {
                    ui.label("First row");
                    ui.add(egui::DragValue::new(&mut self.start).range(1..=len.max(1)));
                    ui.label("Last row");
                    ui.add(egui::DragValue::new(&mut self.end).range(self.start..=len.max(1)));
                });
                ui.label(RichText::new("Ranges use current row positions, not stable key identities; refresh can change their membership.").small().color(MUTED));
            }
            if ui
                .add_enabled(
                    !self.use_range || len > 0,
                    egui::Button::new("Add source slice"),
                )
                .clicked()
            {
                def.sources.push(Source {
                    path: db.path.clone(),
                    range: self.use_range.then(|| (self.start - 1, self.end)),
                });
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (j, d) in databases.iter().enumerate() {
                let source = Source {
                    path: d.path.clone(),
                    range: None,
                };
                ui.dnd_drag_source(ui.id().with(("drag_db", j)), source, |ui| {
                    ui.button(d.name())
                        .on_hover_text("Drag entire database into the source zone");
                });
            }
            if let Some(d) = databases.get(self.source_index) {
                if self.use_range && self.start > 0 && self.end <= d.pairs().len() {
                    ui.dnd_drag_source(
                        ui.id().with("drag_range"),
                        Source {
                            path: d.path.clone(),
                            range: Some((self.start - 1, self.end)),
                        },
                        |ui| {
                            let _ = ui.button("Drag selected range");
                        },
                    );
                }
            }
        });
        let (_, dropped) = ui.dnd_drop_zone::<Source, _>(egui::Frame::group(ui.style()), |ui| {
            ui.label("Drop database or range here");
        });
        if let Some(s) = dropped {
            def.sources.push((*s).clone());
        }
        egui::CollapsingHeader::new("Dependency explorer").show(ui, |ui| {
            ui.strong(&def.name);
            for (j, s) in def.sources.iter().enumerate() {
                ui.label(format!(
                    "  |-- {}. {} {:?}",
                    j + 1,
                    s.path.display(),
                    s.range
                ));
            }
        });
        if ui.button("Copy equivalent Rust code").clicked() {
            let mut code = String::from(
                "use injekt2::{local::Blob, shard::Instance};\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n",
            );
            for (j, s) in def.sources.iter().enumerate() {
                code.push_str(&format!(
                    "    let mut db{j} = Instance::init({:?})?;\n    db{j}.read_data()?;\n",
                    s.path.to_string_lossy()
                ));
            }
            code.push_str(&format!(
                "    let mut blob = Blob::new({:?}, {:?});\n",
                def.category, def.name
            ));
            for (j, s) in def.sources.iter().enumerate() {
                let expr = match s.range {
                    Some((a, b)) => format!(
                        "db{j}.get_file_content().get({a}..{b}).ok_or(\"range unavailable\")?"
                    ),
                    None => format!("db{j}.get_file_content()"),
                };
                code.push_str(&format!("    blob.append_content({expr});\n"));
            }
            code.push_str(
                "    println!(\"{} pairs\", blob.iter_pairs().count());\n    Ok(())\n}\n",
            );
            ui.ctx().copy_text(code);
        }
        let mut action = None;
        for (j, s) in def.sources.iter().enumerate() {
            ui.push_id(j, |ui| {
                ui.horizontal(|ui| {
                    let name = s.path.file_name().unwrap_or_default().to_string_lossy();
                    ui.label(format!(
                        "{}  {}  ({})",
                        j + 1,
                        name,
                        s.range
                            .map(|(a, b)| format!("rows {}–{}", a + 1, b))
                            .unwrap_or("all rows".into())
                    ))
                    .on_hover_text(s.path.display().to_string());
                    if ui.add_enabled(j > 0, egui::Button::new("Up")).clicked() {
                        action = Some((j, 0));
                    }
                    if ui
                        .add_enabled(j + 1 < def.sources.len(), egui::Button::new("Down"))
                        .clicked()
                    {
                        action = Some((j, 1));
                    }
                    if ui.small_button("Remove").clicked() {
                        action = Some((j, 2));
                    }
                });
            });
        }
        if let Some((j, op)) = action {
            match op {
                0 => def.sources.swap(j, j - 1),
                1 => def.sources.swap(j, j + 1),
                _ => {
                    def.sources.remove(j);
                }
            }
        }
        ui.separator();
        ui.heading("Collection preview");
        let blob = match resolve(def, databases) {
            Ok(b) => b,
            Err(e) => {
                ui.colored_label(egui::Color32::LIGHT_RED, e);
                return;
            }
        };
        ui.label(format!(
            "{} ordered slices · {} key-value pairs",
            blob.get_content().len(),
            blob.iter_pairs().count()
        ));
        ui.horizontal(|ui| {
            ui.label("Find slice by first key");
            ui.text_edit_singleline(&mut self.lookup);
            ui.checkbox(&mut self.show_values, "Show values");
        });
        if !self.lookup.is_empty() {
            if let Some(slice) = blob.search_content(&self.lookup) {
                ui.label(format!("First matching slice: {} pairs", slice.len()));
            } else {
                ui.label("No matching slice.");
            }
        }
        for (j, slice) in blob.get_content().iter().enumerate() {
            let title = slice
                .first()
                .map(|p| p.0.as_str())
                .unwrap_or("(empty slice)");
            egui::CollapsingHeader::new(format!(
                "Slice {} · {} · {} pairs",
                j + 1,
                short(title, 40),
                slice.len()
            ))
            .id_salt(("collection_slice", j))
            .show(ui, |ui| {
                for (k, v) in slice.iter().take(100) {
                    ui.horizontal(|ui| {
                        ui.monospace(short(k, 45));
                        if self.show_values {
                            ui.label(short(v, 100));
                        } else {
                            ui.label(format!("{} bytes", v.len()));
                        }
                    });
                }
                if slice.len() > 100 {
                    ui.label("Preview limited to first 100 pairs in this slice.");
                }
            });
        }
        ui.separator();
        ui.label(
            RichText::new(
                "Rust API: injekt2::local::Blob::new(category, name) + append_content(slice)",
            )
            .monospace()
            .color(MUTED),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_borrow_order_lookup_and_missing_source() {
        let p = std::env::temp_dir().join(format!(
            "injekt-collections-{}-{}.dat",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut instance = crate::db::open(&p, true).unwrap();
        crate::db::insert(&mut instance, "alpha", "one").unwrap();
        crate::db::insert(&mut instance, "beta", "two").unwrap();
        let db = Database {
            path: p.clone(),
            instance,
            events: vec![],
        };
        let databases = vec![db];
        let def = Definition {
            name: "test".into(),
            category: "demo".into(),
            sources: vec![
                Source {
                    path: p.clone(),
                    range: Some((1, 2)),
                },
                Source {
                    path: p.clone(),
                    range: None,
                },
            ],
        };
        let blob = resolve(&def, &databases).unwrap();
        assert_eq!(blob.get_title(), "test");
        assert_eq!(blob.get_label(), "demo");
        assert_eq!(blob.iter_pairs().count(), 3);
        assert_eq!(blob.search_content("beta").unwrap()[0].1, "two");
        assert!(std::ptr::eq(
            &blob.get_content()[0][0],
            &databases[0].pairs()[1]
        ));
        assert!(resolve(&def, &[]).is_err());
        drop(blob);
        drop(databases);
        let _ = std::fs::remove_file(p);
    }
}
