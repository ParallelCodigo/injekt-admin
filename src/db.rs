//! Cached GUI display with all I/O routed through configured Database operations.
use crate::engine::Settings;
use injekt2::{
    database::{Database, Error},
    shard::TErrors,
};
use std::path::Path;
pub type Pair = (String, String);
pub struct Cached {
    db: Database,
    rows: Vec<Pair>,
}
impl Cached {
    pub fn get_file_content(&self) -> &[Pair] {
        &self.rows
    }
    pub fn transaction<T>(
        &mut self,
        edit: impl FnOnce(&mut Vec<Pair>) -> Result<T, TErrors>,
    ) -> Result<T, String> {
        let mut next = None;
        let value = self
            .db
            .transaction(|rows| {
                let value = edit(rows).map_err(Error::from)?;
                next = Some(rows.clone());
                Ok(value)
            })
            .map_err(|e| e.to_string())?;
        self.rows = next.expect("successful transaction has rows");
        Ok(value)
    }
    pub fn write_all(&mut self) -> Result<(), String> {
        self.db.checkpoint().map_err(|e| e.to_string())?;
        refresh(self)
    }
    #[cfg(test)]
    pub fn export_legacy(&self, path: impl AsRef<Path>) -> Result<(), String> {
        self.db.export_legacy(path).map_err(|e| e.to_string())
    }
    pub fn put(&mut self, k: &str, v: &str) -> Result<(), String> {
        self.db.put(k, v).map_err(|e| e.to_string())?;
        refresh(self)
    }
}
pub fn open_with(path: &Path, create: bool, s: &Settings) -> Result<Cached, String> {
    let db = if create {
        Database::create_new(path, s.options(false), &[]).map_err(|e| e.to_string())?
    } else {
        s.open(path, false)?
    };
    let rows = db.entries().map_err(|e| e.to_string())?;
    Ok(Cached { db, rows })
}
pub fn open(path: &Path, create: bool) -> Result<Cached, String> {
    open_with(path, create, &Settings::default())
}
pub fn refresh(db: &mut Cached) -> Result<(), String> {
    db.rows = db.db.entries().map_err(|e| e.to_string())?;
    Ok(())
}
pub fn insert(db: &mut Cached, key: &str, value: &str) -> Result<(), String> {
    let key = key.trim().to_owned();
    let value = value.trim().to_owned();
    if key.is_empty() {
        return Err("Enter a nonempty key.".into());
    }
    db.transaction(|rows| {
        if rows.iter().any(|p| p.0 == key) {
            return Err(TErrors::SnapshotConflict);
        }
        rows.push((key, value));
        Ok(())
    })
}
pub fn change(db: &mut Cached, old: &Pair, value: Option<&str>) -> Result<(), String> {
    db.transaction(|rows| {
        let mut matches = rows.iter().enumerate().filter(|(_, p)| p.0 == old.0);
        let (i, p) = matches.next().ok_or(TErrors::SnapshotConflict)?;
        if p != old || matches.next().is_some() {
            return Err(TErrors::SnapshotConflict);
        }
        if let Some(v) = value {
            rows[i].1 = v.trim().to_owned();
        } else {
            rows.remove(i);
        }
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_conflict_and_reopen() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("db.dat");
        let mut db = open(&p, true).unwrap();
        insert(&mut db, "foo", "bar").unwrap();
        assert!(insert(&mut db, "foo", "duplicate").is_err());
        let old = ("foo".into(), "bar".into());
        change(&mut db, &old, Some("baz")).unwrap();
        assert!(change(&mut db, &old, None).is_err());
        let mut another = open(&p, false).unwrap();
        assert_eq!(another.get_file_content(), &[("foo".into(), "baz".into())]);
        change(&mut another, &("foo".into(), "baz".into()), None).unwrap();
        refresh(&mut db).unwrap();
        assert!(db.get_file_content().is_empty());
    }
}
