//! Opt-in typed database tool, separate from the legacy text grid.
use crate::{Admin, btn, engine, heading, muted, panel, row, v1_ui::confirm};
use gpui::{prelude::*, *};

use injekt2::database::{TypedDatabase, Value};
use std::path::Path;
pub fn typed_report(path: &Path, s: &engine::Settings) -> Result<String, String> {
    let d = TypedDatabase::open(path, s.options(true)).map_err(|e| e.to_string())?;
    let rows = d.entries().map_err(|e| e.to_string())?;
    let mut report = format!(
        "INJ3 typed database: {} entries; first 100 keys\n",
        rows.len()
    );
    for (k, v) in rows.iter().take(100) {
        use std::fmt::Write;
        let (kind, n) = match v {
            Value::Text(t) => ("text", t.len()),
            Value::Binary(b) => ("binary", b.len()),
        };
        let _ = writeln!(report, "{} | {kind} | {n} bytes", crate::short(k, 120));
    }
    Ok(report)
}
impl Admin {
    fn typed_target_settings(&self, path: &Path) -> engine::Settings {
        self.databases
            .iter()
            .find(|d| {
                d.path == path
                    || d.path
                        .canonicalize()
                        .ok()
                        .zip(path.canonicalize().ok())
                        .is_some_and(|(a, b)| a == b)
            })
            .map(|d| d.settings.clone())
            .or_else(|| self.active.map(|i| self.databases[i].settings.clone()))
            .unwrap_or_default()
    }
    pub(crate) fn typed_ui(&self, cx: &mut Context<Self>) -> Div {
        panel().child(heading("Native typed databases (INJ3)"))
        .child(muted("Raw binary and UTF-8 text have explicit types. This opt-in format uses atomic snapshots. Open .inj3 files directly in the explorer, or use these tools to create, migrate, inspect, write, export and back up typed files."))
        .child(row().child(btn("typed-new","Create typed file...",false,cx,|a,_,c|{
            if let Some(dest)=rfd::FileDialog::new().add_filter("Typed database",&["inj3"]).set_file_name("typed.inj3").save_file(){
                let s=a.active.map(|i|a.databases[i].settings.clone()).unwrap_or_default();
                let mut o=s.options(false);o.read_only=false;
                a.job(c,"Create typed database",false,move||{TypedDatabase::create_new(&dest,o,&vec![]).map_err(|e|e.to_string())?;Ok(format!("Created {}",dest.display()))});
            }
        })).child(btn("typed-open","Select typed file...",false,cx,|a,_,_|{if let Some(p)=rfd::FileDialog::new().add_filter("Typed database",&["inj3"]).pick_file(){a.typed_path=Some(p);}}))
        .child(btn("typed-copy","Copy text database to typed...",false,cx,|a,_,c|{
            let Some(i)=a.active else{return;};let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();
            if let Some(dest)=rfd::FileDialog::new().add_filter("Typed database",&["inj3"]).set_file_name("converted.inj3").save_file(){
                let decode=confirm("Decode legacy hex values?","Yes interprets all canonical injekt:hex:v1: strings as binary. No preserves every value as literal text. The original is unchanged.");
                a.job(c,"Typed migration",false,move||{let source=s.open(&p,true)?;let mut o=s.options(false);o.read_only=false;TypedDatabase::migrate_text(&source,&dest,o,decode).map_err(|e|e.to_string())?;Ok(format!("Created {}",dest.display()))});
            }
        })))
        .child(muted(self.typed_path.as_ref().map(|p|p.display().to_string()).unwrap_or("No typed file selected".into())))
        .child(row().child(btn("typed-inspect","Inspect typed file",false,cx,|a,_,c|{if let Some(p)=a.typed_path.clone(){let s=a.active.map(|i|a.databases[i].settings.clone()).unwrap_or_default();a.job(c,"Typed inspection",false,move||typed_report(&p,&s));}}))
        .child(btn("typed-backup","Backup typed file...",false,cx,|a,_,c|{if let Some(p)=a.typed_path.clone(){if let Some(dest)=rfd::FileDialog::new().set_file_name("backup.inj3").save_file(){let s=a.active.map(|i|a.databases[i].settings.clone()).unwrap_or_default();a.job(c,"Typed backup",false,move||{TypedDatabase::open(&p,s.options(true)).and_then(|d|d.backup(dest)).map_err(|e|e.to_string())?;Ok("Typed backup saved".into())});}}})))
        .child(muted("Uses the selected text database's settings (including read-only). Keys and input are shared with the binary tools above."))
        .child(row().child(btn("typed-put","Store raw binary...",false,cx,|a,_,c|{
            if !a.writable(){return;}let Some(p)=a.typed_path.clone()else{a.status("Select a typed file first",false);return;};
            let s=a.typed_target_settings(&p);if let Err(e)=s.writable(){a.status(e,false);return;}let k=Self::text(&a.binary_key,c);let h=Self::text(&a.binary_hex,c);
            if k.is_empty(){a.status("Enter a key",false);return;}
            if confirm("Write native binary?","Replace the first matching typed value or insert a new raw binary value."){
                a.job(c,"Native binary write",true,move||{let b=engine::parse_hex(&h)?;let n=b.len();TypedDatabase::open(&p,s.options(false)).and_then(|d|d.put(k,Value::Binary(b))).map_err(|e|e.to_string())?;Ok(format!("Stored {n} raw bytes"))});
            }
        })).child(btn("typed-export","Export raw binary...",false,cx,|a,_,c|{
            if let Some(p)=a.typed_path.clone(){let s=a.active.map(|i|a.databases[i].settings.clone()).unwrap_or_default();let k=Self::text(&a.binary_key,c);
                if let Some(dest)=rfd::FileDialog::new().set_file_name("value.bin").save_file(){a.job(c,"Native binary export",false,move||{
                    let v=TypedDatabase::open(&p,s.options(true)).and_then(|d|d.get(&k)).map_err(|e|e.to_string())?;
                    let Some(Value::Binary(b))=v else{return Err("Key does not contain a native binary value".into());};
                    use std::io::Write;let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e|e.to_string())?;
                    f.write_all(&b).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;Ok(format!("Exported {} raw bytes",b.len()))
                });}
            }
        })))
    }
}

impl Admin {
    fn typed_target_settings(&self, path: &Path) -> engine::Settings {
        self.databases
            .iter()
            .find(|d| {
                d.path == path
                    || d.path
                        .canonicalize()
                        .ok()
                        .zip(path.canonicalize().ok())
                        .is_some_and(|(a, b)| a == b)
            })
            .map(|d| d.settings.clone())
            .or_else(|| self.active.map(|i| self.databases[i].settings.clone()))
            .unwrap_or_default()
    }
    pub(crate) fn typed_active_ui(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let mut out=div().flex().flex_col().gap_3().child(heading("INJ3 typed administration"))
            .child(muted("Native text and binary storage. Full snapshot checksums; no journal or tail recovery. Use the Data tab for typed edits."))
            .child(self.settings_ui(i,cx))
            .child(row().child(btn("typed-active-inspect","Inspect typed file",false,cx,|a,_,c|{
                let Some(i)=a.active else{return;};let d=&a.databases[i];let p=d.path.clone();let s=d.settings.clone();
                a.job(c,"Typed inspection",false,move||typed_report(&p,&s));
            })).child(btn("typed-active-backup","Backup typed snapshot...",false,cx,|a,_,c|{
                let Some(i)=a.active else{return;};let d=&a.databases[i];let p=d.path.clone();let s=d.settings.clone();
                if let Some(dest)=rfd::FileDialog::new().set_file_name("backup.inj3").save_file(){a.job(c,"Typed backup",false,move||{TypedDatabase::open(&p,s.options(true)).and_then(|d|d.backup(dest)).map_err(|e|e.to_string())?;Ok("Typed backup saved".into())});}
            })).child(btn("typed-active-refresh","Refresh",false,cx,|a,_,_|a.refresh())))
            .child(heading("Raw binary export"))
            .child(self.binary_key.element(false))
            .child(btn("typed-active-export","Export binary key...",false,cx,|a,_,c|{
                let Some(i)=a.active else{return;};let d=&a.databases[i];let p=d.path.clone();let s=d.settings.clone();let k=Self::text(&a.binary_key,c);
                if let Some(dest)=rfd::FileDialog::new().set_file_name("value.bin").save_file(){
                    a.job(c,"Binary export",false,move||{
                        let value=TypedDatabase::open(&p,s.options(true)).and_then(|d|d.get(&k)).map_err(|e|e.to_string())?;
                        let Some(Value::Binary(b))=value else{return Err("Key is missing or is not binary".into());};
                        use std::io::Write;let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e|e.to_string())?;
                        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;Ok(format!("Exported {} bytes",b.len()))
                    });
                }
            }));
        if self.busy {
            out = out.child(muted("Operation running"));
        }
        out.child(
            panel()
                .child(heading("Operation output"))
                .children(self.output.lines().map(|s| div().child(s.to_owned()))),
        )
    }
}
