//! Injekt2 1.0 operations. Cached Instance editing remains conflict-safe.
use crate::db::Pair;
use injekt2::database::{BatchEdit, Database, Limits, Options};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub read_only: bool,
    pub auto_checkpoint: bool,
    pub checkpoint_threshold: u64,
    pub lock_timeout_ms: u64,
    pub max_file_bytes: u64,
    pub max_key_bytes: u64,
    pub max_value_bytes: u64,
    pub max_entries: u64,
    pub max_records: u64,
    pub max_live_bytes: u64,
    pub max_index_key_bytes: u64,
    pub max_batch_edits: u64,
}
impl Default for Settings {
    fn default() -> Self {
        let o = Options::default();
        let l = o.limits;
        Self {
            read_only: false,
            auto_checkpoint: o.auto_checkpoint,
            checkpoint_threshold: o.checkpoint_threshold,
            lock_timeout_ms: 5000,
            max_file_bytes: l.max_file_bytes,
            max_key_bytes: l.max_key_bytes,
            max_value_bytes: l.max_value_bytes,
            max_entries: l.max_entries,
            max_records: l.max_records,
            max_live_bytes: l.max_live_bytes,
            max_index_key_bytes: l.max_index_key_bytes,
            max_batch_edits: l.max_batch_edits,
        }
    }
}
impl Settings {
    pub fn options(&self, read_only: bool) -> Options {
        Options {
            read_only: read_only || self.read_only,
            create_if_missing: false,
            auto_checkpoint: self.auto_checkpoint,
            checkpoint_threshold: self.checkpoint_threshold,
            lock_timeout: Some(Duration::from_millis(self.lock_timeout_ms)),
            limits: Limits {
                max_file_bytes: self.max_file_bytes,
                max_key_bytes: self.max_key_bytes,
                max_value_bytes: self.max_value_bytes,
                max_entries: self.max_entries,
                max_records: self.max_records,
                max_live_bytes: self.max_live_bytes,
                max_index_key_bytes: self.max_index_key_bytes,
                max_batch_edits: self.max_batch_edits,
            },
        }
    }
    pub fn open(&self, path: &Path, read_only: bool) -> Result<Database, String> {
        Database::open_with(path, self.options(read_only)).map_err(|e| e.to_string())
    }
    pub fn writable(&self) -> Result<(), String> {
        if self.read_only {
            Err("Database is open in read-only mode.".into())
        } else {
            Ok(())
        }
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }
    pub fn json(&self) -> String {
        serde_json::to_string_pretty(self).expect("serializable settings")
    }
}
pub fn inspect(path: &Path, s: &Settings) -> Result<String, String> {
    let r = s.open(path, true)?.inspect().map_err(|e| e.to_string())?;
    Ok(format!(
        "Format: {:?}\nIntegrity: {:?}\nEntries: {} | Distinct keys: {} | Records: {}\nFile: {} bytes | Valid: {} bytes\nSnapshot: {} bytes | Journal: {} bytes\nRecoverable tail: {} bytes\nLive payload: {} bytes",
        r.format,
        r.integrity,
        r.entry_count,
        r.distinct_keys,
        r.records,
        r.file_bytes,
        r.valid_bytes,
        r.snapshot_bytes,
        r.journal_bytes,
        r.recoverable_tail_bytes,
        r.live_payload_bytes
    ))
}
pub fn checkpoint(path: &Path, s: &Settings) -> Result<String, String> {
    s.writable()?;
    let d = s.open(path, false)?;
    let b = d.inspect().map_err(|e| e.to_string())?.file_bytes;
    d.checkpoint().map_err(|e| e.to_string())?;
    let a = d.inspect().map_err(|e| e.to_string())?.file_bytes;
    Ok(format!("{b} bytes before, {a} bytes after"))
}
pub fn recover(path: &Path, s: &Settings) -> Result<String, String> {
    s.writable()?;
    let n = s
        .open(path, false)?
        .recover_tail()
        .map_err(|e| e.to_string())?;
    Ok(format!("Removed {n} recoverable trailing bytes"))
}
pub fn backup(path: &Path, dest: &Path, s: &Settings) -> Result<String, String> {
    let d = s.open(path, true)?;
    d.backup(dest).map_err(|e| e.to_string())?;
    Ok("Native snapshot saved".into())
}
pub fn restore(src: &Path, dest: &Path, s: &Settings) -> Result<String, String> {
    let mut o = s.options(false);
    o.read_only = false;
    Database::restore(src, dest, o).map_err(|e| e.to_string())?;
    Ok("Native snapshot restored into a new file".into())
}
pub fn query(path: &Path, s: &Settings, kind: usize, a: &str, b: &str) -> Result<String, String> {
    if kind == 1 && a > b {
        return Err("Range start must not exceed end.".into());
    }
    let d = s.open(path, true)?;
    let mut count = 0u64;
    let mut preview = String::new();
    d.for_each(|k, v| {
        let matches = match kind {
            0 => k.starts_with(a),
            1 => k >= a && k < b,
            2 => k == a,
            _ => true,
        };
        if matches {
            count += 1;
            if count <= 100 {
                use std::fmt::Write;
                let _ = writeln!(&mut preview, "{} | {} bytes", crate::short(k, 120), v.len());
            }
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "{count} matching entries (first 100 keys, values hidden)\n{preview}"
    ))
}
pub fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let s: Vec<_> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if s.len() % 2 != 0 {
        return Err("Hex needs an even number of digits".into());
    }
    fn nib(b: u8) -> Result<u8, String> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            b'A'..=b'F' => Ok(b - b'A' + 10),
            _ => Err("Invalid hexadecimal digit".into()),
        }
    }
    s.chunks_exact(2)
        .map(|x| Ok(nib(x[0])? << 4 | nib(x[1])?))
        .collect()
}
pub fn binary_put(path: &Path, s: &Settings, key: &str, hex: &str) -> Result<String, String> {
    s.writable()?;
    if key.is_empty() {
        return Err("Enter a key".into());
    }
    let bytes = parse_hex(hex)?;
    let n = bytes.len();
    s.open(path, false)?
        .put_bytes(key, &bytes)
        .map_err(|e| e.to_string())?;
    Ok(format!("Stored {n} binary bytes in encoded form"))
}
pub fn binary_info(path: &Path, s: &Settings, key: &str) -> Result<String, String> {
    match s
        .open(path, true)?
        .get_bytes(key)
        .map_err(|e| e.to_string())?
    {
        Some(b) => Ok(format!(
            "Valid binary value: {} decoded bytes. Contents hidden.",
            b.len()
        )),
        None => Ok("Key not found".into()),
    }
}
pub fn binary_export(path: &Path, s: &Settings, key: &str, dest: &Path) -> Result<String, String> {
    use std::io::Write;
    let b = s
        .open(path, true)?
        .get_bytes(key)
        .map_err(|e| e.to_string())?
        .ok_or("Key not found")?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| e.to_string())?;
    f.write_all(&b)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(format!("Exported {} decoded bytes", b.len()))
}
/// JSON edits are explicit modern batch operations, not the legacy conflict-checked editor.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum JsonEdit {
    Insert { key: String, value: String },
    Put { key: String, value: String },
    Remove { key: String },
    Clear,
}
pub fn batch(path: &Path, s: &Settings, json: &str) -> Result<String, String> {
    s.writable()?;
    let edits: Vec<JsonEdit> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let n = edits.len();
    s.open(path, false)?
        .batch(edits.into_iter().map(|e| match e {
            JsonEdit::Insert { key, value } => BatchEdit::Insert(key, value),
            JsonEdit::Put { key, value } => BatchEdit::Put(key, value),
            JsonEdit::Remove { key } => BatchEdit::Remove(key),
            JsonEdit::Clear => BatchEdit::Clear,
        }))
        .map_err(|e| e.to_string())?;
    Ok(format!("{n} batch edits committed atomically"))
}
pub fn read_pairs(path: &Path, s: &Settings) -> Result<Vec<Pair>, String> {
    s.open(path, true)?.entries().map_err(|e| e.to_string())
}
