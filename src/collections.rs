use crate::Database;
use injekt2::local::Blob;
use std::path::PathBuf;
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Source {
    pub path: PathBuf,
    pub range: Option<(usize, usize)>,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Definition {
    pub name: String,
    pub category: String,
    pub sources: Vec<Source>,
}
#[derive(Default)]
pub struct Collections {
    pub groups: Vec<(String, Vec<String>)>,
    pub items: Vec<Definition>,
    pub active: Option<usize>,
}
pub fn resolve<'a>(def: &Definition, databases: &'a [Database]) -> Result<Blob<'a>, String> {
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
            instance: Some(instance),
            readonly_rows: vec![],
            events: vec![],
            settings: Default::default(),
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
