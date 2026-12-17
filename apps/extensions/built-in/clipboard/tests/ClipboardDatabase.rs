use nanika_protocol::ClipboardContent;

use crate::{ClipboardConfig, ClipboardDatabase, ClipboardEntry};

#[test]
fn baseline_schema_is_the_only_initial_version() {
    let root = std::env::temp_dir().join(format!("nanika-clipboard-schema-{}", std::process::id()));
    let path = root.join("clipboard.db");
    drop(ClipboardDatabase::open(&path, root.join("payloads")).expect("database"));

    let connection = rusqlite::Connection::open(path).expect("database should reopen");
    let version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("schema version should load");
    assert_eq!(version, 1);
    let columns = connection
        .prepare("SELECT name FROM pragma_table_info('clipboard_entries') ORDER BY cid")
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .expect("clipboard columns should load");
    assert_eq!(
        columns,
        [
            "entry_id",
            "content_kind",
            "text_preview",
            "image_width",
            "image_height",
            "text_payload",
            "files_json",
            "image_path",
            "byte_size",
            "captured_at",
        ]
    );
    let is_strict: bool = connection
        .query_row(
            "SELECT strict FROM pragma_table_list WHERE name = 'clipboard_entries'",
            [],
            |row| row.get(0)
        )
        .expect("table strictness should load");
    assert!(is_strict);
    let error = connection
        .execute(
            "INSERT INTO clipboard_entries (
                entry_id, content_kind, text_preview, text_payload, files_json,
                image_path, byte_size, captured_at
             ) VALUES ('invalid', 'text', 'invalid', 'text', '[]', NULL, 1, 1)",
            []
        )
        .expect_err("mixed payload columns must be rejected");
    assert!(error.to_string().contains("CHECK constraint failed"));
    drop(connection);
    std::fs::remove_dir_all(root).expect("test root should be removable");
}

#[test]
fn clipboard_database_initializes_deduplicates_and_loads_content() {
    let root =
        std::env::temp_dir().join(format!("nanika-clipboard-database-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let database = ClipboardDatabase::open(root.join("clipboard.db"), root.join("payloads"))
        .expect("database");
    let mut entry = ClipboardEntry {
        entry_id: "clipboard.hash".to_owned(),
        image_dimensions: None,
        content: ClipboardContent::Text {
            value: "payload".to_owned()
        },
        byte_size: 7,
        captured_at: 10
    };
    database.upsert(&entry).expect("first capture");
    entry.content = ClipboardContent::Text {
        value: "second".into()
    };
    entry.byte_size = 6;
    entry.captured_at = 20;
    database.upsert(&entry).expect("duplicate capture");
    let loaded = database.load().expect("history");
    assert_eq!(loaded.len(), 1);
    assert_eq!(
        loaded[0].content,
        ClipboardContent::Text {
            value: "second".into()
        }
    );
    assert_eq!(loaded[0].captured_at, 20);
    drop(database);
    std::fs::remove_dir_all(root).expect("test root should be removable");
}

#[test]
fn retention_removes_entries_older_than_the_age_limit() {
    const DAY: u64 = 24 * 60 * 60 * 1_000;
    let root = std::env::temp_dir().join(format!(
        "nanika-clipboard-age-retention-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let database = ClipboardDatabase::open(root.join("clipboard.db"), root.join("payloads"))
        .expect("database");
    database.upsert(&text_entry(1, DAY)).expect("old capture");
    database
        .upsert(&text_entry(2, 8 * DAY))
        .expect("recent capture");

    database
        .apply_retention(
            8 * DAY,
            &ClipboardConfig {
                syntax_highlighting: true,
                max_entries: Some(50),
                max_age_days: Some(7)
            }
        )
        .expect("retention");

    let loaded = database.load().expect("history");
    assert_eq!(loaded.len(), 2, "the cutoff itself remains retained");
    database
        .apply_retention(
            8 * DAY + 1,
            &ClipboardConfig {
                syntax_highlighting: true,
                max_entries: Some(50),
                max_age_days: Some(7)
            }
        )
        .expect("retention after cutoff");
    assert_eq!(database.load().expect("history").len(), 1);
    drop(database);
    std::fs::remove_dir_all(root).expect("test root should be removable");
}

fn text_entry(index: u64, captured_at: u64) -> ClipboardEntry {
    ClipboardEntry {
        entry_id: format!("clipboard.{index}"),
        image_dimensions: None,
        content: ClipboardContent::Text {
            value: format!("entry {index}")
        },
        byte_size: 7,
        captured_at
    }
}

#[test]
fn unlimited_retention_and_independent_limits_preserve_the_requested_history() {
    const DAY: u64 = 24 * 60 * 60 * 1_000;
    for (name, config, expected) in [
        (
            "unlimited",
            ClipboardConfig {
                syntax_highlighting: true,
                max_entries: None,
                max_age_days: None
            },
            vec![3, 2, 1]
        ),
        (
            "count",
            ClipboardConfig {
                syntax_highlighting: true,
                max_entries: Some(2),
                max_age_days: None
            },
            vec![3, 2]
        ),
        (
            "age",
            ClipboardConfig {
                syntax_highlighting: true,
                max_entries: None,
                max_age_days: Some(1)
            },
            vec![3]
        )
    ] {
        let root =
            std::env::temp_dir().join(format!("nanika-clipboard-{name}-{}", std::process::id()));
        let database = ClipboardDatabase::open(root.join("clipboard.db"), root.join("payloads"))
            .expect("database");
        for (index, captured_at) in [(1, DAY), (2, 2 * DAY), (3, 10 * DAY)] {
            database
                .upsert(&text_entry(index, captured_at))
                .expect("capture");
        }
        database
            .apply_retention(10 * DAY, &config)
            .expect("requested retention");
        let ids: Vec<_> = database
            .load()
            .expect("history")
            .iter()
            .map(|entry| entry.entry_id.clone())
            .collect();
        assert_eq!(
            ids,
            expected
                .into_iter()
                .map(|index| format!("clipboard.{index}"))
                .collect::<Vec<_>>()
        );
        database
            .apply_retention(
                10 * DAY,
                &ClipboardConfig {
                    syntax_highlighting: true,
                    max_entries: Some(1),
                    max_age_days: Some(1)
                }
            )
            .expect("reenabled limits");
        assert_eq!(database.load().expect("history").len(), 1);
        drop(database);
        std::fs::remove_dir_all(root).expect("cleanup");
    }
}

#[test]
fn clear_preserves_unmatched_entries_and_retained_image_paths() {
    let root = std::env::temp_dir().join(format!(
        "nanika-clipboard-scoped-clear-{}",
        std::process::id()
    ));
    let database = ClipboardDatabase::open(root.join("clipboard.db"), root.join("payloads"))
        .expect("database");
    let first = text_entry(1, 1);
    let second = text_entry(2, 2);
    let mut image = text_entry(3, 3);
    let image_path = root.join("retained.png");
    image.image_dimensions = Some(crate::ClipboardImageDimensions {
        width: 1,
        height: 1
    });
    image.content = ClipboardContent::PngFile {
        path: image_path.to_string_lossy().into_owned()
    };
    for entry in [&first, &second, &image] {
        database.upsert(entry).expect("capture");
    }
    database.clear(&[]).expect("empty scope");
    assert_eq!(database.load().expect("history").len(), 3);
    let retained = database
        .clear(&[first.entry_id.clone(), "missing".to_owned()])
        .expect("clear one");
    assert_eq!(
        database.retained_images().unwrap(),
        std::collections::HashSet::from([image_path])
    );
    assert!(retained.image_ownership.is_empty());
    let loaded = database.load().expect("history");
    assert_eq!(
        loaded
            .iter()
            .map(|entry| entry.entry_id.as_str())
            .collect::<Vec<_>>(),
        ["clipboard.3", "clipboard.2"]
    );
    database.clear(&[image.entry_id]).expect("clear image");
    assert_eq!(
        database.load().expect("history")[0].entry_id,
        second.entry_id
    );
    drop(database);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn clear_rolls_back_the_entire_scope_on_database_failure() {
    let root = std::env::temp_dir().join(format!(
        "nanika-clipboard-clear-rollback-{}",
        std::process::id()
    ));
    let path = root.join("clipboard.db");
    let database = ClipboardDatabase::open(&path, root.join("payloads")).expect("database");
    for index in 1..=2 {
        database.upsert(&text_entry(index, index)).expect("capture");
    }
    let connection = rusqlite::Connection::open(&path).expect("test connection");
    connection.execute_batch("CREATE TRIGGER reject_delete BEFORE DELETE ON clipboard_entries WHEN OLD.entry_id = 'clipboard.2' BEGIN SELECT RAISE(ABORT, 'test clear failure'); END;").expect("failure trigger");
    let error = database
        .clear(&["clipboard.1".to_owned(), "clipboard.2".to_owned()])
        .expect_err("clear must fail");
    assert!(error.contains("test clear failure"));
    assert_eq!(database.load().expect("history").len(), 2);
    drop(connection);
    drop(database);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn image_ownership_delta_tracks_replacement_and_shared_paths() {
    let root = std::env::temp_dir().join(format!("nanika-image-delta-{}", std::process::id()));
    let database =
        ClipboardDatabase::open(root.join("clipboard.db"), root.join("payloads")).unwrap();
    let config = ClipboardConfig {
        syntax_highlighting: true,
        max_entries: None,
        max_age_days: None
    };
    let image = root.join("image.png");
    let mut first = text_entry(1, 1);
    first.image_dimensions = Some(crate::ClipboardImageDimensions {
        width: 1,
        height: 1
    });
    first.content = ClipboardContent::PngFile {
        path: image.to_string_lossy().into()
    };
    let inserted = database.upsert_with_retention(&first, 1, &config).unwrap();
    assert_eq!(inserted.image_ownership.get(&image), Some(&true));
    let mut second = first.clone();
    second.entry_id = "second".into();
    database.upsert_with_retention(&second, 2, &config).unwrap();
    let replaced = database
        .upsert_with_retention(&text_entry(1, 3), 3, &config)
        .unwrap();
    assert_eq!(replaced.image_ownership.get(&image), Some(&true));
    let cleared = database.clear(&[second.entry_id]).unwrap();
    assert_eq!(cleared.image_ownership.get(&image), Some(&false));
    let text = database
        .upsert_with_retention(&text_entry(4, 4), 4, &config)
        .unwrap();
    assert!(text.image_ownership.is_empty());
    drop(database);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn owned_image_paths_store_relative_filenames_and_survive_directory_relocation() {
    let base =
        std::env::temp_dir().join(format!("nanika-clipboard-portable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root_a = base.join("a");
    let payloads_a = root_a.join("payloads");
    std::fs::create_dir_all(&payloads_a).unwrap();

    let hash = "a".repeat(64);
    let file_name = format!("{hash}.png");
    let png_a = payloads_a.join(&file_name);
    std::fs::write(&png_a, [0x89, b'P', b'N', b'G']).unwrap();

    let db_a = ClipboardDatabase::open(root_a.join("clipboard.db"), &payloads_a).unwrap();
    db_a.upsert(&ClipboardEntry {
        entry_id: hash.clone(),
        image_dimensions: Some(crate::ClipboardImageDimensions {
            width: 1,
            height: 1
        }),
        content: ClipboardContent::PngFile {
            path: png_a.to_string_lossy().into_owned()
        },
        byte_size: 4,
        captured_at: 10
    })
    .unwrap();
    drop(db_a);

    let raw = rusqlite::Connection::open(root_a.join("clipboard.db")).unwrap();
    let stored_path: String = raw
        .query_row(
            "SELECT image_path FROM clipboard_entries WHERE entry_id = ?1",
            [&hash],
            |row| row.get(0)
        )
        .unwrap();
    assert_eq!(stored_path, file_name);
    drop(raw);

    let root_b = base.join("b");
    std::fs::rename(&root_a, &root_b).unwrap();
    let payloads_b = root_b.join("payloads");
    let db_b = ClipboardDatabase::open(root_b.join("clipboard.db"), &payloads_b).unwrap();
    crate::ClipboardPayloads::new(payloads_b.clone())
        .reconcile(db_b.retained_images().unwrap())
        .unwrap();
    assert_eq!(
        db_b.entry(&hash).unwrap().content,
        ClipboardContent::PngFile {
            path: payloads_b.join(&file_name).to_string_lossy().into_owned()
        }
    );
    assert!(payloads_b.join(&file_name).is_file());
    drop(db_b);
    std::fs::remove_dir_all(base).unwrap();
}
