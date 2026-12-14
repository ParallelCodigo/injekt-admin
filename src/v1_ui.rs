//! GPUI controls for the 1.0 administration functions, integrated into existing tabs.
use crate::{Admin, FilePrompt, btn, engine, heading, muted, panel, row};
use gpui::{prelude::*, *};
use gpui_component::input::Input;

impl Admin {
    fn update_session_settings(
        &mut self,
        i: usize,
        settings: engine::Settings,
        status: &str,
        w: &mut Window,
        c: &mut Context<Self>,
    ) {
        if let Err(e) = self.databases[i].apply_settings(settings) {
            self.status(e, false);
            return;
        }
        self.editor = None;
        self.confirm_checkpoint = false;
        self.settings_target = Some(self.databases[i].path.clone());
        Self::set(&self.settings_json, self.databases[i].settings.json(), w, c);
        self.status(status, true);
    }
    pub(crate) fn writable(&mut self) -> bool {
        if self.busy {
            self.status("An operation is already running.", false);
            return false;
        }
        if let Some(i) = self.active {
            if let Err(e) = self.databases[i].settings.writable() {
                self.status(e, false);
                return false;
            }
            true
        } else {
            false
        }
    }
    pub(crate) fn engine_ui(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let settings = &self.databases[i].settings;
        let access = if settings.read_only {
            "READ ONLY"
        } else {
            "READ / WRITE"
        };
        panel().child(heading("Injekt2 1.0 engine controls"))
        .child(muted(format!("Session access: {access} | Lock timeout: {} ms | Automatic checkpoint: {}",settings.lock_timeout_ms,settings.auto_checkpoint)))
        .child(row()
            .child(btn("v1-readonly",if settings.read_only{"Enable writes"}else{"Set read-only"},settings.read_only,cx,|a,w,c|{
                if a.busy{return;}
                if let Some(i) = a.active {
                    let mut settings = a.databases[i].settings.clone();
                    settings.read_only = !settings.read_only;
                    if settings.read_only {
                        a.update_session_settings(i, settings, "Database is read-only in this session.", w, c);
                    } else {
                        a.ask(w, c, "Enable database writes?", "This enables modifications to the selected database.", move |a, yes, w, c| {
                            if yes { a.update_session_settings(i, settings, "Database writes enabled.", w, c); }
                        });
                    }
                }
            }))
            .child(btn("v1-settings-load","Load current settings",false,cx,|a,w,c|{if let Some(i)=a.active{a.settings_target=Some(a.databases[i].path.clone());Self::set(&a.settings_json,a.databases[i].settings.json(),w,c);}}))
            .child(btn("v1-settings-default","Load defaults",false,cx,|a,w,c|{let mut s=engine::Settings::default();if let Some(i)=a.active{s.read_only=a.databases[i].settings.read_only;a.settings_target=Some(a.databases[i].path.clone());}Self::set(&a.settings_json,s.json(),w,c);}))
        )
        .child(muted("Settings are per open database and saved in explicit workspaces. Resource limits and lock timeouts apply to database operations, including the conflict-checked editor and undo/redo. The editor publishes atomic snapshots; automatic checkpoints apply to journal writes. Read-only applies to all GUI mutations. Byte limits are logical, not a process RAM limit."))
        .child(div().h(px(230.)).child(Input::new(&self.settings_json)))
        .child(btn("v1-settings-apply","Validate and apply settings",true,cx,|a,w,c|{
            if a.busy{return;}
            let Some(i)=a.active else{return;};
            if a.settings_target.as_ref()!=Some(&a.databases[i].path){a.status("Load settings for the selected database first.",false);return;}let next=match engine::Settings::parse(&Self::text(&a.settings_json,c)){Ok(s)=>s,Err(e)=>{a.status(e,false);return;}};
            if a.databases[i].settings.read_only && !next.read_only {
                a.ask(w, c, "Enable writes?", "The new settings enable database modifications.", move |a, yes, w, c| {
                    if yes { a.update_session_settings(i, next, "Settings validated and applied.", w, c); }
                });
            } else {
                a.update_session_settings(i, next, "Settings validated and applied.", w, c);
            }
        }))
        .child(heading("Streaming queries"))
        .child(muted("Scan the current committed database without loading every value into a new vector. Case-sensitive; lexical range is start-inclusive, end-exclusive. Results show up to 100 keys and byte counts."))
        .child(row().child(div().w(px(240.)).child(Input::new(&self.query_start))).child(div().w(px(240.)).child(Input::new(&self.query_end))))
        .child(row().children(["Prefix","Range","Exact key","All entries"].into_iter().enumerate().map(|(kind,label)|btn(("v1-query",kind),label,false,cx,move|a,_,c|{
            if let Some(i)=a.active{let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();let start=Self::text(&a.query_start,c);let end=Self::text(&a.query_end,c);a.job(c,"Streaming query",false,move||engine::query(&p,&s,kind,&start,&end));}
        }))))
        .child(heading("Binary value tools"))
        .child(muted("Binary data uses Injekt2's explicit hex encoding. Put overwrites the first matching key (or inserts a new key). Values are hidden in inspection; exports never overwrite an existing file."))
        .child(Input::new(&self.binary_key))
        .child(div().h(px(95.)).child(Input::new(&self.binary_hex)))
        .child(row()
            .child(btn("v1-bin-put","Store hex bytes...",false,cx,|a,w,c|{
                if !a.writable(){return;}let i=a.active.unwrap();let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();
                let k=Self::text(&a.binary_key,c);let h=Self::text(&a.binary_hex,c);
                a.ask(w, c, "Store binary value?", "This inserts the key or replaces its first matching value.", move |a, yes, _, c| {
                    if yes { a.job(c, "Binary write", true, move || engine::binary_put(&p, &s, &k, &h)); }
                });
            }))
            .child(btn("v1-bin-check","Inspect binary value",false,cx,|a,_,c|{if let Some(i)=a.active{let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();let k=Self::text(&a.binary_key,c);a.job(c,"Binary inspection",false,move||engine::binary_info(&p,&s,&k));}}))
            .child(btn("v1-bin-export", "Export decoded bytes...", false, cx, |a,w,c| {
                let Some(i) = a.active else { return };
                let p = a.databases[i].path.clone();
                let s = a.databases[i].settings.clone();
                let k = Self::text(&a.binary_key,c);
                a.choose_file(w, c, FilePrompt::save("value.bin"), move |a, dest, _, c| {
                    a.job(c, "Binary export", false, move || engine::binary_export(&p, &s, &k, &dest));
                });
            }))
        )
        .child(self.typed_ui(cx))
        .child(heading("Native atomic batches"))
        .child(muted(r#"JSON array: [{"op":"put","key":"name","value":"Alice"},{"op":"remove","key":"old"}]. Also insert and clear. Unlike the legacy staged editor, this applies to the latest committed data under one lock; no undo revision is created."#))
        .child(div().h(px(130.)).child(Input::new(&self.batch_json)))
        .child(btn("v1-batch","Validate and commit batch...",true,cx,|a,w,c|{
            if !a.writable(){return;}let i=a.active.unwrap();let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();let script=Self::text(&a.batch_json,c);
            a.ask(w, c, "Commit native batch?", "All edits will be applied atomically to the current database. This includes any clear or remove operations and cannot be undone here.", move |a, yes, _, c| {
                if yes { a.job(c, "Native batch", true, move || engine::batch(&p, &s, &script)); }
            });
        }))
    }
    pub(crate) fn integrity_ui(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let access = if self.databases[i].settings.read_only {
            "Read-only"
        } else {
            "Read/write"
        };
        panel().child(heading("Native integrity and storage statistics")).child(muted(format!("{access}. Full validation reports exact snapshot, journal and recoverable-tail bytes.")))
        .child(row()
            .child(btn("v1-inspect","Inspect committed file",false,cx,|a,_,c|{if let Some(i)=a.active{let p=a.databases[i].path.clone();let s=a.databases[i].settings.clone();a.job(c,"Integrity inspection",false,move||engine::inspect(&p,&s));}}))
            .child(btn("v1-recover","Recover incomplete tail...",false,cx,|a,w,c|{
                if !a.writable() { return; }
                let d = &a.databases[a.active.unwrap()];
                let p = d.path.clone();
                let s = d.settings.clone();
                a.ask(w, c, "Recover incomplete tail?", "Only a fully validated incomplete trailing record will be truncated. Complete corruption is not repaired. Keep a backup.", move |a, yes, _, c| {
                    if yes { a.job(c, "Tail recovery", true, move || engine::recover(&p, &s)); }
                });
            }))
            .child(btn("v1-compact","Checkpoint and measure...",false,cx,|a,w,c|{
                if !a.writable() { return; }
                let d = &a.databases[a.active.unwrap()];
                let p = d.path.clone();
                let s = d.settings.clone();
                a.ask(w, c, "Checkpoint?", "Compact the latest committed data into a native snapshot.", move |a, yes, _, c| {
                    if yes { a.job(c, "Checkpoint", true, move || engine::checkpoint(&p, &s)); }
                });
            }))
        )
    }
}
