//! GPUI render and event-dispatch tests with a simulated platform.
use crate::{Admin, FilePrompt, TABS};
use gpui::{App, AppContext, Modifiers, Task, TestAppContext, VisualTestContext, Window, px, size};
use gpui_component::{Root, Theme, ThemeMode};
use std::path::{Path, PathBuf};

fn test_picker(prompt: FilePrompt, _: &Window, cx: &App) -> Task<Option<PathBuf>> {
    // The GPUI test platform has a controllable save picker for both outcomes.
    let picked = cx.prompt_for_new_path(Path::new("."), prompt.filename);
    cx.foreground_executor()
        .spawn(async move { picked.await.unwrap().unwrap() })
}

fn click(cx: &mut VisualTestContext, label: &'static str) {
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds(label)
        .unwrap_or_else(|| panic!("missing rendered control: {label}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

fn test_window(cx: &mut TestAppContext) -> (gpui::Entity<Admin>, &mut VisualTestContext) {
    cx.update(|app| {
        gpui_component::init(app);
        Theme::change(ThemeMode::Dark, None, app);
    });
    let mut admin = None;
    let (_, cx) = cx.add_window_view(|w, c| {
        let a = c.new(|c| {
            let mut a = Admin::new(w, c);
            a.file_picker = test_picker;
            a
        });
        admin = Some(a.clone());
        Root::new(a, w, c)
    });
    let a = admin.unwrap();
    cx.simulate_resize(size(px(1400.), px(1000.)));
    cx.run_until_parked();
    (a, cx)
}

fn choose(cx: &mut VisualTestContext, label: &'static str, path: &Path) {
    click(cx, label);
    cx.simulate_new_path_selection(|_| Some(path.to_owned()));
    cx.run_until_parked();
}

#[gpui::test]
fn rendered_tabs_and_edit_workflow(cx: &mut TestAppContext) {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("ui.dat");
    let (a, cx) = test_window(cx);
    click(cx, "+ Create");
    assert!(cx.did_prompt_for_new_path());
    click(cx, "+ New");
    assert!(!path.exists());
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert!(!cx.did_prompt_for_new_path());
    cx.update(|_, c| assert!(a.read(c).databases.is_empty()));

    choose(cx, "Create a new database", &path);
    cx.update(|_, c| {
        let admin = a.read(c);
        assert_eq!(admin.active, Some(0));
        assert_eq!(admin.databases[0].path, path);
        assert!(admin.databases[0].pairs().is_empty());
    });
    for (i, label) in TABS.iter().enumerate() {
        click(cx, label);
        cx.update(|_, c| assert_eq!(a.read(c).tab, i));
    }
    click(cx, "Data");
    click(cx, "+ Insert");
    cx.update(|w, c| {
        a.update(c, |a, c| {
            assert!(a.editor.is_some());
            Admin::set(&a.key, "ui-key".into(), w, c);
            Admin::set(&a.value, "ui-value".into(), w, c);
        });
    });
    click(cx, "Commit");
    cx.update(|_, c| {
        let a = a.read(c);
        assert!(a.editor.is_none());
        assert_eq!(
            a.databases[0].pairs(),
            &[("ui-key".into(), "ui-value".into())]
        );
    });
    click(cx, "Close");
    let committed = std::fs::read(&path).unwrap();
    click(cx, "File");
    choose(cx, "New database...", &path);
    cx.update(|_, c| {
        assert!(!a.read(c).ok);
        assert!(a.read(c).databases.is_empty());
    });
    assert_eq!(std::fs::read(&path).unwrap(), committed);
    choose(cx, "Open read-only...", &path);
    cx.update(|_, c| {
        let db = &a.read(c).databases[0];
        assert!(db.settings.read_only);
        assert_eq!(db.pairs(), &[("ui-key".into(), "ui-value".into())]);
    });
    click(cx, "Data");
    click(cx, "+ Insert");
    cx.update(|_, c| {
        let a = a.read(c);
        assert!(a.editor.is_none());
        assert!(!a.ok);
        assert_eq!(a.databases[0].pairs().len(), 1);
    });
    click(cx, "Administration");
    click(cx, "Engine 1.0");
    click(cx, "Load current settings");
    cx.update(|_, c| {
        let a = a.read(c);
        assert!(Admin::text(&a.settings_json, c).contains("read_only"));
    });
}

#[gpui::test]
fn failed_or_cancelled_create_preserves_session(cx: &mut TestAppContext) {
    let t = tempfile::tempdir().unwrap();
    let first = t.path().join("first.dat");
    let current = t.path().join("second.dat");
    let (a, cx) = test_window(cx);
    choose(cx, "+ New", &first);
    choose(cx, "+ Create", &current);
    let bytes = std::fs::read(&first).unwrap();
    click(cx, "Data");
    click(cx, "+ Insert");
    click(cx, "[ ] Auto-refresh (2s)");
    click(cx, "+ Create");
    // Exercise an update while the dialog is still pending, as on Windows.
    cx.update(|_, c| {
        a.update(c, |admin, c| {
            assert!(admin.dialog_open && admin.monitor);
            admin.tick();
            assert!(admin.stamps.contains_key(&current));
            c.notify();
        });
    });
    click(cx, "Close");
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    cx.update(|_, c| {
        let admin = a.read(c);
        assert!(!admin.dialog_open && admin.editor.is_some());
        assert_eq!(admin.active, Some(1));
    });

    for path in [&first, &t.path().join("missing").join("new.dat")] {
        choose(cx, "+ Create", path);
        cx.update(|_, c| {
            let admin = a.read(c);
            assert!(!admin.ok && !admin.dialog_open);
            assert_eq!(admin.databases.len(), 2);
            assert_eq!(admin.active, Some(1));
            assert!(admin.editor.is_some());
        });
    }
    assert_eq!(std::fs::read(&first).unwrap(), bytes);
    choose(cx, "Open", &first);
    cx.update(|_, c| assert_eq!(a.read(c).active, Some(0)));
}

#[gpui::test]
fn workspace_and_chained_restore_dialogs(cx: &mut TestAppContext) {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("original.dat");
    let workspace = t.path().join("test.json");
    let copy = t.path().join("restored.dat");
    let (a, cx) = test_window(cx);
    choose(cx, "+ Create", &path);
    click(cx, "File");
    choose(cx, "Save workspace as\u{2026}", &workspace);
    click(cx, "Close");
    click(cx, "File");
    choose(cx, "Open workspace\u{2026}", &workspace);
    cx.update(|_, c| assert_eq!(a.read(c).databases[0].path, path));

    click(cx, "Administration");
    choose(cx, "Restore into NEW database\u{2026}", &path);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    cx.update(|_, c| assert!(!a.read(c).dialog_open && !a.read(c).busy));
    assert!(!copy.exists());

    choose(cx, "Restore into NEW database\u{2026}", &path);
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    cx.run_until_parked();
    cx.update(|_, c| {
        let admin = a.read(c);
        assert!(
            admin.ok && !admin.busy && !admin.dialog_open,
            "{}",
            admin.output
        );
    });
    choose(cx, "Open", &copy);
    cx.update(|_, c| assert_eq!(a.read(c).databases[1].path, copy));
}
