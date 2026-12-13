use crate::{
    Database, db,
    engine::{self, Settings},
};
use std::{fs, io::Write};

#[test]
fn native_settings_and_read_only_handle() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("db.dat");
    let mut rw = Database::load(p.clone(), true, Settings::default()).unwrap();
    db::insert(rw.instance.as_mut().unwrap(), "k", "v").unwrap();
    let before = fs::read(&p).unwrap();
    let settings = Settings {
        read_only: true,
        ..Default::default()
    };
    let mut ro = Database::load(p.clone(), false, settings.clone()).unwrap();
    assert!(ro.instance.is_none());
    assert_eq!(ro.pairs(), &[("k".into(), "v".into())]);
    assert!(engine::batch(&p, &settings, r#"[{"op":"clear"}]"#).is_err());
    assert!(engine::binary_put(&p, &settings, "k", "ff").is_err());
    assert!(engine::recover(&p, &settings).is_err());
    assert!(engine::checkpoint(&p, &settings).is_err());
    assert_eq!(fs::read(&p).unwrap(), before);
    let missing = t.path().join("missing.dat");
    assert!(Database::load(missing.clone(), false, settings.clone()).is_err());
    assert!(!missing.exists());
    let mut invalid = settings.clone();
    invalid.max_file_bytes = 1;
    assert!(ro.apply_settings(invalid).is_err());
    assert!(ro.instance.is_none());
    ro.apply_settings(Settings::default()).unwrap();
    assert!(ro.instance.is_some());
    rw.apply_settings(settings).unwrap();
    assert!(rw.instance.is_none());
    db::insert(ro.instance.as_mut().unwrap(), "outside", "edit").unwrap();
    rw.refresh().unwrap();
    assert_eq!(rw.pairs().len(), 2);
}
#[test]
fn engine_native_backup_restore_duplicates_and_no_overwrite() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("db.dat");
    let q = t.path().join("backup.dat");
    let r = t.path().join("restore.dat");
    let mut d = db::open(&p, true).unwrap();
    d.transaction(|rows| {
        rows.extend([
            ("dup".into(), "a".into()),
            ("dup".into(), "b".into()),
            ("".into(), "".into()),
        ]);
        Ok(())
    })
    .unwrap();
    let s = Settings {
        read_only: true,
        ..Default::default()
    };
    engine::backup(&p, &q, &s).unwrap();
    assert!(engine::backup(&p, &q, &s).is_err());
    engine::restore(&q, &r, &s).unwrap();
    assert!(engine::restore(&q, &r, &s).is_err());
    assert_eq!(engine::read_pairs(&r, &s).unwrap(), d.get_file_content());
}
#[test]
fn native_integrity_reports_and_repairs_only_torn_tail() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("db.dat");
    let s = Settings::default();
    let d = injekt2::database::Database::open(&p).unwrap();
    d.put("k", "v").unwrap();
    let clean = fs::read(&p).unwrap();
    let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
    f.write_all(&[0xfe, 0xff]).unwrap();
    f.sync_all().unwrap();
    drop(f);
    let report = engine::inspect(&p, &s).unwrap();
    assert!(report.contains("RecoverableTail"));
    assert!(report.contains("Recoverable tail: 2 bytes"));
    engine::recover(&p, &s).unwrap();
    assert_eq!(fs::read(&p).unwrap(), clean);
    let mut bad = clean;
    let n = bad.len() - 1;
    bad[n] ^= 1;
    fs::write(&p, &bad).unwrap();
    assert!(engine::inspect(&p, &s).is_err());
    assert!(engine::recover(&p, &s).is_err());
    assert_eq!(fs::read(&p).unwrap(), bad);
}
#[test]
fn streaming_query_binary_and_batch_workflows() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("db.dat");
    let s = Settings::default();
    injekt2::database::Database::open(&p).unwrap();
    engine::batch(&p,&s,r#"[{"op":"put","key":"prefix:a","value":"private-secret"},{"op":"insert","key":"prefix:b","value":"v"},{"op":"put","key":"z","value":"x"}]"#).unwrap();
    let q = engine::query(&p, &s, 0, "prefix:", "").unwrap();
    assert!(q.contains("2 matching entries"));
    assert!(!q.contains("private-secret"));
    assert!(
        engine::query(&p, &s, 1, "prefix:a", "z")
            .unwrap()
            .contains("2 matching entries")
    );
    assert!(engine::query(&p, &s, 1, "z", "a").is_err());
    assert!(
        engine::query(&p, &s, 2, "z", "")
            .unwrap()
            .contains("1 matching entries")
    );
    engine::binary_put(&p, &s, "bin", "00 FF 80").unwrap();
    assert!(
        engine::binary_info(&p, &s, "bin")
            .unwrap()
            .contains("3 decoded bytes")
    );
    let out = t.path().join("out.bin");
    engine::binary_export(&p, &s, "bin", &out).unwrap();
    assert_eq!(fs::read(&out).unwrap(), [0, 255, 128]);
    assert!(engine::binary_export(&p, &s, "bin", &out).is_err());
    assert!(engine::parse_hex("f").is_err());
    assert!(engine::parse_hex("xx").is_err());
    let mut limited = s.clone();
    limited.max_value_bytes = 32;
    let before = fs::read(&p).unwrap();
    let err = engine::batch(
        &p,
        &limited,
        &format!(
            r#"[{{"op":"clear"}},{{"op":"put","key":"bad","value":"{}"}}]"#,
            "x".repeat(33)
        ),
    );
    assert!(err.is_err());
    assert_eq!(fs::read(&p).unwrap(), before);
}
#[test]
fn settings_json_roundtrip() {
    let s = Settings {
        read_only: true,
        lock_timeout_ms: 42,
        max_batch_edits: 4,
        ..Default::default()
    };
    let round = Settings::parse(&s.json()).unwrap();
    assert!(round.read_only);
    assert_eq!(round.lock_timeout_ms, 42);
    assert_eq!(round.options(false).limits.max_batch_edits, 4);
    assert!(Settings::parse(r#"{"read_onli":true}"#).is_err());
}

#[test]
fn configured_cached_editor_limits_and_timeout() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("db.dat");
    let s = Settings {
        max_value_bytes: 3,
        lock_timeout_ms: 15,
        ..Default::default()
    };
    let mut d = Database::load(p.clone(), true, s.clone()).unwrap();
    db::insert(d.instance.as_mut().unwrap(), "k", "old").unwrap();
    let before = fs::read(&p).unwrap();
    assert!(
        db::change(
            d.instance.as_mut().unwrap(),
            &("k".into(), "old".into()),
            Some("long")
        )
        .is_err()
    );
    assert_eq!(fs::read(&p).unwrap(), before);
    let mut side = p.as_os_str().to_os_string();
    side.push(".injekt-lock");
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(side)
        .unwrap();
    lock.lock().unwrap();
    assert!(
        db::change(
            d.instance.as_mut().unwrap(),
            &("k".into(), "old".into()),
            Some("new")
        )
        .unwrap_err()
        .contains("timeout")
    );
    assert!(d.refresh().is_err());
    drop(lock);
    db::change(
        d.instance.as_mut().unwrap(),
        &("k".into(), "old".into()),
        Some("new"),
    )
    .unwrap();
    assert_eq!(d.pairs(), &[("k".into(), "new".into())]);
}
#[test]
fn typed_report_hides_values() {
    use injekt2::database::{TypedDatabase, Value};
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("typed.inj3");
    let s = Settings::default();
    TypedDatabase::create_new(
        &p,
        s.options(false),
        &vec![
            ("a".into(), Value::Text("secret".into())),
            ("b".into(), Value::Binary(vec![0, 255, 128])),
        ],
    )
    .unwrap();
    let r = crate::typed_ui::typed_report(&p, &s).unwrap();
    assert!(r.contains("a | text | 6 bytes"));
    assert!(r.contains("b | binary | 3 bytes"));
    assert!(!r.contains("secret"));
}

#[test]
fn typed_grid_mixed_slices_preserve_raw_values_and_conflicts() {
    use crate::{
        Definition, Source,
        collections::{self, BorrowedSlice},
        typed_model,
    };
    use injekt2::database::{TypedDatabase, Value};
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("native.inj3");
    let text = t.path().join("text.dat");
    let s = Settings::default();
    let native = TypedDatabase::create_new(
        &path,
        s.options(false),
        &vec![
            ("k".into(), Value::Binary(vec![0, 255, 128])),
            ("literal".into(), Value::Text("injekt:hex:v1:ff".into())),
        ],
    )
    .unwrap();
    let typed = Database::load(path.clone(), false, s.clone()).unwrap();
    assert_eq!(typed.value_len(0), 3);
    assert_eq!(typed.value_len(1), "injekt:hex:v1:ff".len());
    assert!(typed.value_preview(0, false).contains("Binary | 3 bytes"));
    let mut plain = Database::load(text.clone(), true, s.clone()).unwrap();
    db::insert(plain.instance.as_mut().unwrap(), "text", "hello").unwrap();
    let mut databases = vec![plain, typed];
    let def = Definition {
        name: "mixed".into(),
        category: "test".into(),
        sources: vec![
            Source {
                path: text,
                range: None,
            },
            Source {
                path: path.clone(),
                range: Some((0, 1)),
            },
        ],
    };
    let slices = collections::resolve_mixed(&def, &databases).unwrap();
    assert!(matches!(slices[0], BorrowedSlice::Text(_)));
    match &slices[1] {
        BorrowedSlice::Typed(r) => {
            assert_eq!(r[0].1, Value::Binary(vec![0, 255, 128]));
            assert!(std::ptr::eq(
                &r[0],
                &databases[1].typed_rows.as_ref().unwrap()[0]
            ));
        }
        _ => panic!("typed value lost"),
    }
    let code = collections::mixed_code(&def, &databases).unwrap();
    assert!(code.contains("TypedDatabase::open"));
    assert!(code.contains("Slice::Typed"));
    assert!(collections::resolve(&def, &databases).is_err());
    drop(slices);
    let old = databases[1].typed_rows.as_ref().unwrap()[0].clone();
    native.put("k", Value::Binary(vec![1])).unwrap();
    assert!(
        typed_model::change(
            &mut databases[1],
            Some(&old),
            "k",
            Some(Value::Text("bad".into()))
        )
        .is_err()
    );
    databases[1].refresh().unwrap();
    let old = databases[1].typed_rows.as_ref().unwrap()[0].clone();
    typed_model::change(
        &mut databases[1],
        Some(&old),
        "k",
        Some(Value::Binary(vec![9, 0])),
    )
    .unwrap();
    assert_eq!(native.get("k").unwrap(), Some(Value::Binary(vec![9, 0])));
    let ro = Settings {
        read_only: true,
        ..s
    };
    databases[1].apply_settings(ro).unwrap();
    assert!(
        typed_model::change(&mut databases[1], None, "no", Some(Value::Text("v".into()))).is_err()
    );
}
