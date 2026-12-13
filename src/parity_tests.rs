use crate::{Collections, Database, benchmark, collections, compare, db, tools};
use std::path::PathBuf;
fn db_at(path: PathBuf, rows: &[(&str, &str)]) -> Database {
    let mut instance = db::open(&path, true).unwrap();
    for (k, v) in rows {
        db::insert(&mut instance, k, v).unwrap();
    }
    Database {
        path,
        instance: Some(instance),
        readonly_rows: vec![],
        typed_rows: None,
        events: vec![],
        settings: Default::default(),
    }
}
#[test]
fn compare_and_restore_native() {
    let t = tempfile::tempdir().unwrap();
    let a = db_at(
        t.path().join("a.dat"),
        &[("same", "1"), ("changed", "old"), ("removed", "x")],
    );
    let b = db_at(
        t.path().join("b.dat"),
        &[("same", "1"), ("changed", "new"), ("added", "x")],
    );
    let result = compare(&a.path, &b.path).unwrap();
    assert!(result.contains("Added 1, removed 1, changed 1"));
    for marker in ["+ added", "- removed", "~ changed"] {
        assert!(result.contains(marker));
    }
    let backup = t.path().join("backup.dat");
    tools::write_file(&backup, a.pairs()).unwrap();
    let rows = tools::read_file(&backup).unwrap();
    assert_eq!(rows, a.pairs());
    let restored = t.path().join("restored.dat");
    tools::snapshot(&restored, &rows).unwrap();
    let mut restored = db::open(&restored, false).unwrap();
    assert_eq!(restored.get_file_content(), a.pairs());
    restored.write_all().unwrap();
    db::refresh(&mut restored).unwrap();
    assert_eq!(restored.get_file_content(), a.pairs());
    let legacy = t.path().join("legacy.dat");
    restored.export_legacy(&legacy).unwrap();
    assert_eq!(
        db::open(&legacy, false).unwrap().get_file_content(),
        a.pairs()
    );
}
#[test]
fn collection_workspace_compatibility() {
    let t = tempfile::tempdir().unwrap();
    let a = db_at(t.path().join("a.dat"), &[("alpha", "one"), ("beta", "two")]);
    let b = db_at(t.path().join("b.dat"), &[("gamma", "three")]);
    let databases = vec![a, b];
    // Same on-disk structure emitted by 0.2.0.
    let old = serde_json::json!({"definitions":[{"name":"settings","category":"demo","sources":[{"path":databases[0].path,"range":[1,2]},{"path":databases[1].path,"range":null}]},{"name":"other","category":"demo","sources":[{"path":databases[0].path,"range":null}]}],"groups":[["group",["settings","other"]]]});
    let mut c = Collections::default();
    c.load(old.clone()).unwrap();
    assert_eq!(c.save(), old);
    c.items[0].category = "updated".into();
    let blob = collections::resolve(&c.items[0], &databases).unwrap();
    assert_eq!(blob.get_label(), "updated");
    assert_eq!(blob.iter_pairs().count(), 2);
    assert_eq!(blob.search_content("beta").unwrap()[0].1, "two");
    let mut group = injekt2::local::BlobCollection::new();
    for d in &c.items {
        group.push(collections::resolve(d, &databases).unwrap());
    }
    assert_eq!(group.len(), 2);
    assert!(collections::resolve(&c.items[0], &databases[..1]).is_err());
}
#[test]
fn transaction_undo_redo_bulk_and_atomic_rejection() {
    let t = tempfile::tempdir().unwrap();
    let a = db_at(
        t.path().join("a.dat"),
        &[("cache:a", "a"), ("cache:b", "b"), ("name", "old")],
    );
    let before = a.pairs().to_vec();
    let mut after = before.clone();
    let output = tools::apply_commands(
        &mut after,
        "DELETE_PREFIX cache:\nRENAME name\tuser\nSET user\tnew\nGET user\nFIND us",
    )
    .unwrap();
    assert_eq!(after, vec![("user".into(), "new".into())]);
    assert!(output.contains("3 bytes"));
    tools::checked_replace(&a.path, &before, &after).unwrap();
    assert!(tools::checked_replace(&a.path, &before, &after).is_err());
    tools::checked_replace(&a.path, &after, &before).unwrap(); // undo
    tools::checked_replace(&a.path, &before, &after).unwrap(); // redo
    assert_eq!(db::open(&a.path, false).unwrap().get_file_content(), after);
    let mut external = db::open(&a.path, false).unwrap();
    db::insert(&mut external, "outside", "edit").unwrap();
    assert!(tools::checked_replace(&a.path, &after, &before).is_err());
}
#[test]
fn refresh_observes_external_writes() {
    let t = tempfile::tempdir().unwrap();
    let mut a = db_at(t.path().join("a.dat"), &[("name", "old")]);
    let mut b = db::open(&a.path, false).unwrap();
    db::change(&mut b, &("name".into(), "old".into()), Some("new")).unwrap();
    a.refresh().unwrap();
    assert_eq!(a.pairs()[0].1, "new");
}
#[test]
fn isolated_benchmark_runs() {
    let output = benchmark(100).unwrap();
    for term in [
        "100 entries",
        "batch write",
        "cold open",
        "update",
        "checkpoint",
    ] {
        assert!(output.contains(term));
    }
}
