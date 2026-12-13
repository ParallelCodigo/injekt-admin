use injekt2::shard::{Instance, TErrors};
use std::path::Path;
pub type Pair = (String, String);
pub fn open(path: &Path, create: bool) -> Result<Instance, String> {
    if create && path.exists() {
        return Err("Destination already exists. Open it instead.".into());
    }
    if !create && !path.is_file() {
        return Err("Database file does not exist.".into());
    }
    let path = path.to_str().ok_or("Path is not valid UTF-8")?;
    let mut db = Instance::init(path).map_err(|e| e.to_string())?;
    db.set_log(false);
    refresh(&mut db)?;
    Ok(db)
}
pub fn refresh(db: &mut Instance) -> Result<(), String> {
    match db.read_data() {
        Ok(()) | Err(TErrors::ContentsEmpty) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
pub fn insert(db: &mut Instance, key: &str, value: &str) -> Result<(), String> {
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
    .map_err(|e| e.to_string())
}
pub fn change(db: &mut Instance, old: &Pair, value: Option<&str>) -> Result<(), String> {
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
    .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_conflict_and_reopen() {
        let p = std::env::temp_dir().join(format!(
            "injekt-admin-test-{}-{:?}.dat",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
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
        drop(another);
        drop(db);
        let _ = std::fs::remove_file(&p);
    }
}
