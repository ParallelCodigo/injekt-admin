use crate::{
    BLUE, Database, MUTED, bytes,
    db::{self, Pair},
};
use eframe::egui::{self, RichText};
use injekt2::shard::TErrors;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::Instant,
};
#[derive(Default)]
pub struct Tools {
    mode: usize,
    input: String,
    output: String,
    base: Option<(PathBuf, Vec<Pair>)>,
    draft: Vec<Pair>,
    undo: Vec<Revision>,
    redo: Vec<Revision>,
    other: usize,
    job: Option<Receiver<(String, bool)>>,
    pub refresh_needed: bool,
    measurements: Vec<(String, f64)>,
    bench_count: usize,
}
#[derive(Clone)]
struct Revision {
    path: PathBuf,
    before: Vec<Pair>,
    after: Vec<Pair>,
}
fn checked_replace(path: &Path, before: &[Pair], after: &[Pair]) -> Result<(), String> {
    let mut x = db::open(path, false)?;
    x.transaction(|rows| {
        if rows.as_slice() != before {
            return Err(TErrors::SnapshotConflict);
        }
        *rows = after.to_vec();
        Ok(())
    })
    .map_err(|e| e.to_string())
}
fn validate(rows: &[Pair]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for (k, _) in rows {
        if k.is_empty() || !keys.insert(k) {
            return Err("Empty or duplicate key in input".into());
        }
    }
    Ok(())
}
fn snapshot(path: &Path, rows: &[Pair]) -> Result<(), String> {
    validate(rows)?;
    if path.exists() {
        return Err("Destination exists; choose a new file.".into());
    }
    // Create exclusively to prevent overwriting a concurrent creator.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let mut x = db::open(path, false)?;
    x.transaction(|r| {
        if !r.is_empty() {
            return Err(TErrors::SnapshotConflict);
        }
        *r = rows.to_vec();
        Ok(())
    })
    .map_err(|e| e.to_string())
}
fn write_file(path: &Path, rows: &[Pair]) -> Result<(), String> {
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
fn read_file(path: &Path) -> Result<Vec<Pair>, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let rows = match ext.as_str() {
        "dat" => db::open(path, false)?.get_file_content().to_vec(),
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
fn apply_commands(rows: &mut Vec<Pair>, script: &str) -> Result<String, String> {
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
impl Tools {
    fn start(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        refresh: bool,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        let ctx = ctx.clone();
        let name = name.to_owned();
        std::thread::spawn(move || {
            let t = Instant::now();
            let result = work();
            let msg = format!(
                "{name} ({:.2} ms): {}",
                t.elapsed().as_secs_f64() * 1000.,
                result
                    .as_ref()
                    .map(String::as_str)
                    .unwrap_or_else(|e| e.as_str())
            );
            let _ = tx.send((msg, refresh && result.is_ok()));
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok((s, r)) => {
                    self.output = s;
                    self.refresh_needed |= r;
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.output = "Worker terminated".into();
                    self.job = None;
                }
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, databases: &[Database], active: usize) {
        let d = &databases[active];
        let path = d.path.clone();
        ui.heading("Administration tools");
        ui.horizontal_wrapped(|ui| {
            for (i, name) in [
                "Backup / transfer",
                "Compare",
                "Transactions / console",
                "Integrity / storage",
                "Profiler / benchmark",
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.mode, i, *name);
            }
        });
        if self.job.is_some() {
            ui.spinner();
            ui.label("Background operation running");
        }
        ui.add_enabled_ui(self.job.is_none(),|ui|match self.mode{
            0=>{ui.label("Create a consistent logical native snapshot or exchange data. Existing destinations are never overwritten.");
                if ui.button("Backup / export…").clicked(){if let Some(dest)=rfd::FileDialog::new().add_filter("Injekt / JSON / CSV / JSON Lines",&["dat","json","csv","txt"]).set_file_name("backup.dat").save_file(){let source=path.clone();self.start(ui.ctx(),"Export",false,move||{let x=db::open(&source,false)?;write_file(&dest,x.get_file_content())?;Ok(format!("{} entries exported",x.get_file_content().len()))});}}
                if ui.button("Restore into NEW database…").clicked(){if let Some(src)=rfd::FileDialog::new().add_filter("Backup",&["dat","json","csv","txt"]).pick_file(){if let Some(dest)=rfd::FileDialog::new().add_filter("Injekt database",&["dat"]).set_file_name("restored.dat").save_file(){self.start(ui.ctx(),"Restore",false,move||{let r=read_file(&src)?;snapshot(&dest,&r)?;Ok(format!("{} entries restored; open the new file",r.len()))});}}}
                if ui.button("Import into transaction draft…").clicked(){if let Some(src)=rfd::FileDialog::new().add_filter("Import",&["dat","json","csv","txt"]).pick_file(){match read_file(&src){Ok(r)=>{self.base=Some((path.clone(),d.pairs().to_vec()));self.draft=r;self.mode=2;self.output="Replacement draft imported; inspect before committing.".into();},Err(e)=>self.output=e}}}
                ui.label("TXT uses JSON Lines pairs; CSV header is key,value. Backup is a native snapshot, not a byte-for-byte journal copy.");
            },
            1=>{self.other=self.other.min(databases.len()-1);egui::ComboBox::from_id_salt("compare").selected_text(databases[self.other].name()).show_ui(ui,|ui|{for(i,x)in databases.iter().enumerate(){ui.selectable_value(&mut self.other,i,x.name());}});
                if ui.button("Compare committed snapshots").clicked(){let other=databases[self.other].path.clone();let source=path.clone();self.start(ui.ctx(),"Compare",false,move||{let a=db::open(&source,false)?;let b=db::open(&other,false)?;let am:BTreeMap<_,_>=a.get_file_content().iter().map(|p|(&p.0,&p.1)).collect();let bm:BTreeMap<_,_>=b.get_file_content().iter().map(|p|(&p.0,&p.1)).collect();if am.len()!=a.get_file_content().len()||bm.len()!=b.get_file_content().len(){return Err("Duplicate keys prevent unique-key comparison".into());}
                    let mut lines=vec![];let(mut added,mut removed,mut changed)=(0,0,0);for(k,v)in &bm{match am.get(k){None=>{added+=1;if lines.len()<500{lines.push(format!("+ {k}"));}},Some(old)if old!=v=>{changed+=1;if lines.len()<500{lines.push(format!("~ {k}"));}},_=>{}}}for k in am.keys(){if !bm.contains_key(k){removed+=1;if lines.len()<500{lines.push(format!("- {k}"));}}}Ok(format!("Added {added}, removed {removed}, changed {changed}\n{}",lines.join("\n")))});}
            },
            2=>{ui.label("Stage changes against a fixed snapshot. Commit refuses if another process changes any row.");
                if ui.button("Start / reset transaction from current view").clicked(){self.base=Some((path.clone(),d.pairs().to_vec()));self.draft=d.pairs().to_vec();self.output="Draft created".into();}
                if let Some((p,b))=&self.base{ui.label(format!("{}: {} original / {} staged entries",p.display(),b.len(),self.draft.len()));}
                ui.label("SET key<TAB>value | RENAME old<TAB>new | DELETE key | DELETE_PREFIX prefix | GET key | FIND substring");
                ui.add(egui::TextEdit::multiline(&mut self.input).desired_rows(7).desired_width(f32::INFINITY).code_editor());
                ui.horizontal_wrapped(|ui|{if ui.add_enabled(self.base.is_some(),egui::Button::new("Stage commands")).clicked(){let mut next=self.draft.clone();match apply_commands(&mut next,&self.input){Ok(s)=>{self.draft=next;self.output=format!("Staged only.\n{s}");},Err(e)=>self.output=e}}
                    if ui.button("Discard draft").clicked(){self.base=None;self.draft.clear();}
                    if ui.add_enabled(self.base.as_ref().is_some_and(|(p,_)|p==&path),egui::Button::new("Commit staged transaction")).clicked(){if let Some((p,b))=&self.base{match checked_replace(p,b,&self.draft){Ok(())=>{self.undo.push(Revision{path:p.clone(),before:b.clone(),after:self.draft.clone()});if self.undo.len()>20{self.undo.remove(0);}self.redo.clear();self.base=None;self.draft.clear();self.refresh_needed=true;self.output="Committed atomically".into();},Err(e)=>self.output=e}}}
                    if ui.add_enabled(self.undo.last().is_some_and(|r|r.path==path),egui::Button::new("Undo commit")).clicked(){let r=self.undo.last().unwrap();match checked_replace(&r.path,&r.after,&r.before){Ok(())=>{self.redo.push(self.undo.pop().unwrap());self.refresh_needed=true;self.output="Undo committed".into();},Err(e)=>self.output=e}}
                    if ui.add_enabled(self.redo.last().is_some_and(|r|r.path==path),egui::Button::new("Redo commit")).clicked(){let r=self.redo.last().unwrap();match checked_replace(&r.path,&r.before,&r.after){Ok(())=>{self.undo.push(self.redo.pop().unwrap());self.refresh_needed=true;self.output="Redo committed".into();},Err(e)=>self.output=e}}
                });
                if let Some((_,b))=&self.base{let before:BTreeMap<_,_>=b.iter().map(|p|(&p.0,&p.1)).collect();let after:BTreeMap<_,_>=self.draft.iter().map(|p|(&p.0,&p.1)).collect();let mut n=0;for(k,v)in &after{if before.get(k)!=Some(v){if n<100{ui.label(format!("+ / ~ {k}"));}n+=1;}}for k in before.keys(){if !after.contains_key(k){if n<100{ui.label(format!("- {k}"));}n+=1;}}ui.label(format!("{n} changed keys (first 100 displayed)"));}
            },
            3=>{let keys:u64=d.pairs().iter().map(|p|p.0.len()as u64).sum();let values:u64=d.pairs().iter().map(|p|p.1.len()as u64).sum();
                ui.label(format!("File: {} | Keys: {} | Values: {} | Residual format overhead / history: {}",bytes(d.size()),bytes(keys),bytes(values),bytes(d.size().saturating_sub(keys+values))));
                ui.label("Residual is an estimate, not a parsed journal size. Engine exposes validation errors but not exact journal offsets.");
                if ui.button("Cold-open integrity check").clicked(){let p=path.clone();self.start(ui.ctx(),"Integrity",false,move||{let x=db::open(&p,false)?;Ok(format!("Engine read succeeded; {} entries. Recoverable incomplete tails are not reported separately.",x.get_file_content().len()))});}
                if ui.button("Checkpoint and measure size change").clicked(){let p=path.clone();self.start(ui.ctx(),"Checkpoint",true,move||{let before=std::fs::metadata(&p).map_err(|e|e.to_string())?.len();let mut x=db::open(&p,false)?;x.write_all().map_err(|e|e.to_string())?;let after=std::fs::metadata(&p).map_err(|e|e.to_string())?.len();Ok(format!("{} before, {} after",bytes(before),bytes(after)))});}
            },
            _=>{if ui.button("Time cold open").clicked(){let t=Instant::now();let r=db::open(&path,false);let ms=t.elapsed().as_secs_f64()*1000.;self.measurements.push(("Open".into(),ms));self.output=match r{Ok(x)=>format!("Read {} entries in {ms:.2} ms",x.get_file_content().len()),Err(e)=>e};}
                self.bench_count=self.bench_count.max(100);ui.add(egui::Slider::new(&mut self.bench_count,100..=10000).text("Test entries"));
                if ui.button("Run isolated benchmark").clicked(){let n=self.bench_count;self.start(ui.ctx(),"Benchmark",false,move||{let tmp=tempfile::tempdir().map_err(|e|e.to_string())?;let p=tmp.path().join("benchmark.dat");let mut x=db::open(&p,true)?;let t=Instant::now();x.transaction(|r|{r.extend((0..n).map(|i|(format!("key{i}"),"sample value".into())));Ok(())}).map_err(|e|e.to_string())?;let write=t.elapsed();let t=Instant::now();let mut y=db::open(&p,false)?;let read=t.elapsed();let t=Instant::now();y.set_key_value("key0".into(),"updated".into());y.update_pair().map_err(|e|e.to_string())?;let update=t.elapsed();let t=Instant::now();y.write_all().map_err(|e|e.to_string())?;let compact=t.elapsed();Ok(format!("{n} entries | batch write {:.2} ms ({:.0}/s) | cold open {:.2} ms | single update {:.2} ms | checkpoint {:.2} ms | file {}. RSS not measured.",write.as_secs_f64()*1000.,n as f64/write.as_secs_f64().max(1e-9),read.as_secs_f64()*1000.,update.as_secs_f64()*1000.,compact.as_secs_f64()*1000.,bytes(std::fs::metadata(&p).map_err(|e|e.to_string())?.len()))) });}
                for (name,ms) in self.measurements.iter().rev().take(10){ui.label(format!("{name}: {ms:.2} ms"));}
            }
        });
        ui.separator();
        ui.label(RichText::new("Operation output").color(BLUE));
        ui.label(&self.output);
        ui.label(
            RichText::new("Only local Injekt databases. No SQL or remote server operations.")
                .color(MUTED),
        );
    }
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
