use crate::db::{self, Pair};
use injekt2::shard::TErrors;
use std::{collections::BTreeSet, io::Write, path::Path};
#[cfg(test)]
pub fn checked_replace(path: &Path, before: &[Pair], after: &[Pair]) -> Result<(), String> {
    checked_replace_with(path, before, after, &Default::default())
}
pub fn checked_replace_with(
    path: &Path,
    before: &[Pair],
    after: &[Pair],
    s: &crate::engine::Settings,
) -> Result<(), String> {
    let mut x = db::open_with(path, false, s)?;
    x.transaction(|rows| {
        if rows.as_slice() != before {
            return Err(TErrors::SnapshotConflict);
        }
        *rows = after.to_vec();
        Ok(())
    })
    .map_err(|e| e.to_string())
}
pub fn validate(rows: &[Pair]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for (k, _) in rows {
        if k.is_empty() || !keys.insert(k) {
            return Err("Empty or duplicate key in input".into());
        }
    }
    Ok(())
}
pub fn snapshot(path: &Path, rows: &[Pair]) -> Result<(), String> {
    snapshot_with(path, rows, &Default::default())
}
pub fn snapshot_with(
    path: &Path,
    rows: &[Pair],
    s: &crate::engine::Settings,
) -> Result<(), String> {
    validate(rows)?;
    let mut options = s.options(false);
    options.read_only = false;
    injekt2::database::Database::create_new(path, options, rows).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn write_file(path: &Path, rows: &[Pair]) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "dat" {
        return snapshot(path, rows);
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    match ext.as_str() {
        "csv" => {
            let mut w = csv::Writer::from_writer(file);
            w.write_record(["key", "value"])
                .map_err(|e| e.to_string())?;
            for (k, v) in rows {
                w.write_record([k, v]).map_err(|e| e.to_string())?;
            }
            w.flush().map_err(|e| e.to_string())?;
        }
        "txt" => {
            for p in rows {
                serde_json::to_writer(&mut file, p).map_err(|e| e.to_string())?;
                writeln!(file).map_err(|e| e.to_string())?;
            }
        }
        "json" => serde_json::to_writer_pretty(file, rows).map_err(|e| e.to_string())?,
        _ => return Err("Use .json, .csv, .txt or .dat".into()),
    }
    Ok(())
}
#[cfg(test)]
pub fn read_file(path: &Path) -> Result<Vec<Pair>, String> {
    read_file_with(path, &Default::default())
}
pub fn read_file_with(path: &Path, s: &crate::engine::Settings) -> Result<Vec<Pair>, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let rows = match ext.as_str() {
        "dat" => crate::engine::read_pairs(path, s)?,
        "csv" => {
            let mut r = csv::Reader::from_path(path).map_err(|e| e.to_string())?;
            if !r
                .headers()
                .map_err(|e| e.to_string())?
                .iter()
                .eq(["key", "value"])
            {
                return Err("CSV must have key,value headers".into());
            }
            r.deserialize::<Pair>()
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
        }
        "txt" => std::fs::read_to_string(path)
            .map_err(|e| e.to_string())?
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(serde_json::from_str::<Pair>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?,
        "json" => serde_json::from_reader(std::fs::File::open(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?,
        _ => return Err("Unsupported file type".into()),
    };
    validate(&rows)?;
    Ok(rows)
}
pub fn apply_commands(rows: &mut Vec<Pair>, script: &str) -> Result<String, String> {
    let mut report = String::new();
    for (line_no, line) in script.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (cmd, args) = line.split_once(' ').unwrap_or((line, ""));
        let err = |s: &str| format!("Line {}: {s}", line_no + 1);
        match cmd.to_uppercase().as_str() {
            "SET" => {
                let (k, v) = args
                    .split_once('\t')
                    .ok_or_else(|| err("SET key<TAB>value"))?;
                if k.is_empty() {
                    return Err(err("Empty key"));
                }
                if let Some(p) = rows.iter_mut().find(|p| p.0 == k) {
                    p.1 = v.into();
                } else {
                    rows.push((k.into(), v.into()));
                }
            }
            "DELETE" => {
                if args.is_empty() {
                    return Err(err("DELETE key"));
                }
                rows.retain(|p| p.0 != args);
            }
            "RENAME" => {
                let (k, n) = args
                    .split_once('\t')
                    .ok_or_else(|| err("RENAME old<TAB>new"))?;
                if n.is_empty() || rows.iter().any(|p| p.0 == n) {
                    return Err(err("Empty or duplicate destination"));
                }
                let p = rows
                    .iter_mut()
                    .find(|p| p.0 == k)
                    .ok_or_else(|| err("Missing key"))?;
                p.0 = n.into();
            }
            "DELETE_PREFIX" => {
                if args.is_empty() {
                    return Err(err("Empty prefix is not allowed"));
                }
                rows.retain(|p| !p.0.starts_with(args));
            }
            "GET" => {
                let v = rows
                    .iter()
                    .find(|p| p.0 == args)
                    .map(|p| format!("{} bytes", p.1.len()))
                    .unwrap_or("missing".into());
                report.push_str(&format!("{args}: {v}\n"));
            }
            "FIND" => {
                let n = rows.iter().filter(|p| p.0.contains(args)).count();
                report.push_str(&format!("{n} matching keys\n"));
            }
            _ => return Err(err("Unknown command")),
        }
    }
    validate(rows)?;
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_and_conflict() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("test.dat");
        let a = vec![("a".into(), "1".into())];
        snapshot(&p, &a).unwrap();
        assert!(snapshot(&p, &a).is_err());
        for ext in ["json", "csv", "txt", "dat"] {
            let q = t.path().join(format!("out.{ext}"));
            write_file(&q, &a).unwrap();
            assert_eq!(read_file(&q).unwrap(), a);
        }
        let mut b = a.clone();
        apply_commands(&mut b, "SET b\t2\nRENAME a\tc").unwrap();
        checked_replace(&p, &a, &b).unwrap();
        assert!(checked_replace(&p, &a, &b).is_err());
        checked_replace(&p, &b, &a).unwrap();
    }
}
