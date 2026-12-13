//! Typed database access and display. Presentation never converts stored types.
use crate::{Database, db::Pair, engine::Settings};
use injekt2::database::{Error, TypedDatabase, TypedRows, Value};
use std::{io::Read, path::Path};
pub fn is_typed(path: &Path) -> Result<bool, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = [0; 8];
    let mut n = 0;
    while n < h.len() {
        let k = f.read(&mut h[n..]).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n == 8 && h[..4] == (u32::MAX - 2).to_le_bytes() && &h[4..] == b"INJ3")
}
pub fn typed_name(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("inj3"))
}
pub fn load(path: &Path, s: &Settings, create: bool) -> Result<TypedRows, String> {
    let d = if create {
        TypedDatabase::create_new(path, s.options(false), &vec![])
    } else {
        TypedDatabase::open(path, s.options(true))
    }
    .map_err(|e| e.to_string())?;
    d.entries().map_err(|e| e.to_string())
}
pub fn projection(rows: &TypedRows) -> Vec<Pair> {
    rows.iter()
        .map(|(k, v)| {
            (
                k.clone(),
                match v {
                    Value::Text(t) => t.clone(),
                    Value::Binary(_) => String::new(),
                },
            )
        })
        .collect()
}
pub fn len(v: &Value) -> usize {
    match v {
        Value::Text(t) => t.len(),
        Value::Binary(b) => b.len(),
    }
}
pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Text(_) => "Text",
        Value::Binary(_) => "Binary",
    }
}
pub fn hex(b: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(b.len().saturating_mul(2));
    for n in b {
        let _ = write!(s, "{n:02x}");
    }
    s
}
pub fn preview(v: &Value, show: bool) -> String {
    match v {
        Value::Text(t) if show => crate::short(t, 100),
        Value::Binary(b) if show => format!(
            "Binary: {}{}",
            hex(&b[..b.len().min(32)]),
            if b.len() > 32 { "..." } else { "" }
        ),
        _ => format!("{} | {} bytes", kind(v), len(v)),
    }
}
pub fn change(
    db: &mut Database,
    old: Option<&(String, Value)>,
    key: &str,
    value: Option<Value>,
) -> Result<(), String> {
    db.settings.writable()?;
    let handle =
        TypedDatabase::open(&db.path, db.settings.options(false)).map_err(|e| e.to_string())?;
    handle
        .transaction(|rows| {
            if let Some(old) = old {
                let mut matches = rows.iter().enumerate().filter(|(_, p)| p.0 == old.0);
                let (i, p) = matches
                    .next()
                    .ok_or(Error::InvalidConfig("snapshot conflict"))?;
                if p != old || matches.next().is_some() {
                    return Err(Error::InvalidConfig("snapshot conflict"));
                }
                if let Some(v) = value {
                    rows[i].1 = v;
                } else {
                    rows.remove(i);
                }
            } else {
                if key.is_empty() || rows.iter().any(|p| p.0 == key) {
                    return Err(Error::InvalidConfig("empty or duplicate key"));
                }
                rows.push((
                    key.to_owned(),
                    value.ok_or(Error::InvalidConfig("missing value"))?,
                ));
            }
            Ok(())
        })
        .map_err(|e| e.to_string())?;
    db.refresh()
}
