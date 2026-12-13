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
fn dialog_selection_drag_and_typed_grid(cx: &mut TestAppContext) {
    use gpui::{MouseButton, point};
    use injekt2::database::{TypedDatabase, Value};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("native.inj3");
    let settings = Settings::default();
    let db = TypedDatabase::create_new(
        &path,
        settings.options(false),
        &vec![("raw".into(), Value::Binary(vec![0, 255, 128]))],
    )
    .unwrap();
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
    cx.simulate_resize(size(px(1400.), px(1800.)));
    cx.run_until_parked();
    click(cx, "Open an existing .dat or .inj3 file");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    cx.update(|_, c| assert!(a.read(c).databases.is_empty()));
    click(cx, "Open an existing .dat or .inj3 file");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    cx.run_until_parked();
    cx.update(|_, c| {
        let a = a.read(c);
        assert_eq!(a.databases[0].value_len(0), 3);
        assert!(a.databases[0].typed_rows.is_some());
    });
    click(cx, "Data");
    click(cx, "+ Insert");
    click(cx, "Text (UTF-8)");
    cx.update(|w, c| {
        a.update(c, |a, c| {
            Admin::set(&a.key, "new".into(), w, c);
            Admin::set(&a.value, "00 ff".into(), w, c);
        })
    });
    click(cx, "Commit");
    assert_eq!(db.get("new").unwrap(), Some(Value::Binary(vec![0, 255])));
    click(cx, "Visualization");
    click(cx, "Data Collections");
    cx.update(|_, c| {
        a.update(c, |a, c| {
            a.collections.items.push(crate::Definition {
                name: "typed collection".into(),
                category: "test".into(),
                sources: vec![],
            });
            a.collections.active = Some(0);
            c.notify();
        })
    });
    cx.run_until_parked();
    let from = cx.debug_bounds("drag-range").expect("drag source").center();
    let to = cx
        .debug_bounds("drop-source")
        .expect("drop target")
        .center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        from + point(px(15.), px(8.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|_, c| {
        let a = a.read(c);
        let def = &a.collections.items[0];
        assert_eq!(def.sources.len(), 1);
        let slices = crate::collections::resolve_mixed(def, &a.databases).unwrap();
        match &slices[0] {
            crate::collections::BorrowedSlice::Typed(r) => {
                assert_eq!(r[0].1, Value::Binary(vec![0, 255, 128]))
            }
            _ => panic!("type lost"),
        };
    });
    click(cx, "+ Typed");
    let created = temp.path().join("created.inj3");
    cx.simulate_new_path_selection(|_| Some(created.clone()));
    cx.run_until_parked();
    assert!(TypedDatabase::open(created, settings.options(true)).is_ok());
}
