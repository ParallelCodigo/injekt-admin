//! GPUI render and event-dispatch tests with a simulated platform.
use crate::{Admin, Database, TABS, engine::Settings};
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};
use gpui_component::{Root, Theme, ThemeMode};

fn click(cx: &mut VisualTestContext, label: &'static str) {
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds(label)
        .unwrap_or_else(|| panic!("missing rendered control: {label}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}
#[gpui::test]
fn rendered_tabs_and_edit_workflow(cx: &mut TestAppContext) {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("ui.dat");
    cx.update(|app| {
        gpui_component::init(app);
        Theme::change(ThemeMode::Dark, None, app);
    });
    let mut admin = None;
    let (_, cx) = cx.add_window_view(|w, c| {
        let a = c.new(|c| {
            let mut a = Admin::new(w, c);
            a.databases
                .push(Database::load(path.clone(), true, Settings::default()).unwrap());
            a.active = Some(0);
            a
        });
        admin = Some(a.clone());
        Root::new(a, w, c)
    });
    let a = admin.unwrap();
    cx.simulate_resize(size(px(1400.), px(1000.)));
    cx.run_until_parked();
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
    cx.update(|_, c| {
        a.update(c, |a, c| {
            a.databases[0]
                .apply_settings(Settings {
                    read_only: true,
                    ..Default::default()
                })
                .unwrap();
            c.notify();
        });
    });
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
fn create_database_from_selected_path(cx: &mut TestAppContext) {
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join("new.dat");
    cx.update(|app| {
        gpui_component::init(app);
        Theme::change(ThemeMode::Dark, None, app);
    });
    let mut admin = None;
    let (_, cx) = cx.add_window_view(|w, c| {
        let a = c.new(|c| Admin::new(w, c));
        admin = Some(a.clone());
        Root::new(a, w, c)
    });
    let a = admin.unwrap();
    cx.simulate_resize(size(px(1400.), px(1000.)));
    cx.update(|_, c| {
        a.update(c, |a, c| {
            a.open_selected(None, true, false);
            assert!(a.databases.is_empty());
            a.open_selected(Some(path.clone()), true, false);
            assert!(a.ok, "{}", a.output);
            assert_eq!(a.active, Some(0));
            assert!(a.databases[0].pairs().is_empty());
            c.notify();
        });
    });
    cx.run_until_parked();
    let original = std::fs::read(&path).unwrap();
    click(cx, "Data");
    cx.update(|_, c| {
        a.update(c, |a, c| {
            a.open_selected(Some(path.clone()), true, false);
            assert!(!a.ok);
            assert_eq!(a.databases.len(), 1);
            a.open_selected(Some(temporary.path().join("missing").join("new.dat")), true, false);
            assert!(!a.ok);
            assert_eq!(a.databases.len(), 1);
            c.notify();
        });
    });
    cx.run_until_parked();
    assert_eq!(std::fs::read(&path).unwrap(), original);
}
