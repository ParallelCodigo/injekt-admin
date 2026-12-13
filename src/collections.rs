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
        if db.typed_rows.is_some() {
            return Err("Use typed slice collection for INJ3".into());
        }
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
            typed_rows: None,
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

/// Typed sources retain borrowed raw values; never project binary bytes into Blob strings.
pub enum BorrowedSlice<'a> {
    Text(&'a [crate::db::Pair]),
    Typed(&'a [(String, injekt2::database::Value)]),
}
impl BorrowedSlice<'_> {
    pub fn len(&self) -> usize {
        match self {
            Self::Text(r) => r.len(),
            Self::Typed(r) => r.len(),
        }
    }
    pub fn first_key(&self) -> Option<&str> {
        match self {
            Self::Text(r) => r.first().map(|p| p.0.as_str()),
            Self::Typed(r) => r.first().map(|p| p.0.as_str()),
        }
    }
    pub fn preview(&self, i: usize, shown: bool) -> (&str, String) {
        match self {
            Self::Text(r) => (
                &r[i].0,
                if shown {
                    crate::short(&r[i].1, 100)
                } else {
                    crate::bytes(r[i].1.len() as u64)
                },
            ),
            Self::Typed(r) => (&r[i].0, crate::typed_model::preview(&r[i].1, shown)),
        }
    }
}
pub fn has_typed(def: &Definition, dbs: &[Database]) -> bool {
    def.sources.iter().any(|s| {
        dbs.iter()
            .any(|d| d.path == s.path && d.typed_rows.is_some())
    })
}
pub fn resolve_mixed<'a>(
    def: &Definition,
    dbs: &'a [Database],
) -> Result<Vec<BorrowedSlice<'a>>, String> {
    def.sources
        .iter()
        .map(|s| {
            let d = dbs
                .iter()
                .find(|d| d.path == s.path)
                .ok_or_else(|| format!("Reopen source: {}", s.path.display()))?;
            let (a, b) = s.range.unwrap_or((0, d.pairs().len()));
            let missing = || format!("Range {}..{} no longer exists in {}", a + 1, b, d.name());
            if let Some(r) = &d.typed_rows {
                Ok(BorrowedSlice::Typed(r.get(a..b).ok_or_else(missing)?))
            } else {
                Ok(BorrowedSlice::Text(
                    d.pairs().get(a..b).ok_or_else(missing)?,
                ))
            }
        })
        .collect()
}
pub fn mixed_code(def: &Definition, dbs: &[Database]) -> Result<String, String> {
    resolve_mixed(def, dbs)?;
    let mut code = String::from(
        "use injekt2::database::{Database, TypedDatabase, Options, Value};\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n    enum Slice<'a> { Text(&'a [(String,String)]), Typed(&'a [(String,Value)]) }\n    let options = Options { read_only: true, create_if_missing: false, ..Default::default() };\n",
    );
    for (j, s) in def.sources.iter().enumerate() {
        let db = dbs.iter().find(|d| d.path == s.path).unwrap();
        let constructor = if db.typed_rows.is_some() {
            "TypedDatabase::open"
        } else {
            "Database::open_with"
        };
        code.push_str(&format!(
            "    let rows{j} = {constructor}({:?}, options.clone())?.entries()?;\n",
            s.path.to_string_lossy()
        ));
    }
    code.push_str("    let slices = vec![\n");
    for (j, s) in def.sources.iter().enumerate() {
        let db = dbs.iter().find(|d| d.path == s.path).unwrap();
        let variant = if db.typed_rows.is_some() {
            "Typed"
        } else {
            "Text"
        };
        let range = match s.range {
            Some((a, b)) => format!("rows{j}.get({a}..{b}).ok_or(\"range unavailable\")?"),
            None => format!("&rows{j}"),
        };
        code.push_str(&format!("        Slice::{variant}({range}),\n"));
    }
    code.push_str("    ];\n    for slice in slices { match slice { Slice::Text(r) => println!(\"{} text entries\", r.len()), Slice::Typed(r) => println!(\"{} typed entries\", r.len()) } }\n    Ok(())\n}\n");
    Ok(code)
}
