use std::time::{Duration, Instant};

use ansa_storage::{
    ClipboardActivationAction, ExcludedApplication, RetentionPreset, SettingKey, SettingValue,
    StorageConfig, StorageError, Store,
};

fn config(dir: &tempfile::TempDir) -> StorageConfig {
    StorageConfig::new(
        dir.path().join("ansa.sqlite"),
        dir.path().join("cache.sqlite"),
    )
}

fn open(dir: &tempfile::TempDir) -> Store {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match Store::open(config(dir)) {
            Ok(store) => return store,
            Err(StorageError::AlreadyLocked { .. }) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("store should open: {error:?}"),
        }
    }
}

#[test]
fn clipboard_settings_defaults_are_backward_compatible() {
    assert_eq!(
        SettingKey::ClipboardEnabled.default_value(),
        SettingValue::Bool(true)
    );
    assert_eq!(
        SettingKey::ClipboardOcrEnabled.default_value(),
        SettingValue::Bool(false)
    );
    assert_eq!(
        SettingKey::ClipboardDefaultAction.default_value(),
        SettingValue::ClipboardActivation(ClipboardActivationAction::Paste)
    );
    assert_eq!(
        SettingKey::ClipboardRetention.default_value(),
        SettingValue::ClipboardRetention(RetentionPreset::OneWeek)
    );
    let default_excluded = ansa_storage::default_excluded_applications();
    assert!(!default_excluded.is_empty());
    assert!(default_excluded.iter().any(|app| app.id == "KeePassXC"));
    assert_eq!(
        SettingKey::ClipboardExcludedApps.default_value(),
        SettingValue::ClipboardExcludedApps(default_excluded)
    );
    assert!(SettingKey::ClipboardOcrEnabled.excluded_from_backup());
    assert!(SettingKey::ClipboardPaused.excluded_from_backup());
    assert!(SettingKey::ClipboardPrivate.excluded_from_backup());
    assert!(!SettingKey::ClipboardExcludedApps.excluded_from_backup());
    for key in SettingKey::ALL {
        assert_eq!(SettingKey::parse(key.as_str()), Some(key));
        let value = key.default_value();
        assert!(
            key.validate_value(&value).is_ok(),
            "default for {} must validate",
            key.as_str()
        );
    }
    for preset in RetentionPreset::ALL {
        assert_eq!(RetentionPreset::parse(preset.id()), Some(preset));
    }
    for action in ClipboardActivationAction::ALL {
        assert_eq!(ClipboardActivationAction::parse(action.id()), Some(action));
    }
}

#[test]
fn clipboard_settings_persist_round_trip_without_affecting_existing_keys() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    store
        .set_setting(
            SettingKey::Hotkey,
            &SettingValue::Hotkey("Ctrl+Space".into()),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardEnabled,
            &SettingValue::Bool(false),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardHistoryShortcut,
            &SettingValue::Hotkey("Ctrl+Shift+V".into()),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardSequentialShortcut,
            &SettingValue::Hotkey("Ctrl+Alt+V".into()),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardDefaultAction,
            &SettingValue::ClipboardActivation(ClipboardActivationAction::PlainText),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardRetention,
            &SettingValue::ClipboardRetention(RetentionPreset::ThreeMonths),
            None,
        )
        .unwrap();
    let apps = vec![ExcludedApplication {
        id: "KeePassXC".into(),
        name: "KeePassXC".into(),
    }];
    store
        .set_setting(
            SettingKey::ClipboardExcludedApps,
            &SettingValue::ClipboardExcludedApps(apps.clone()),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardOcrEnabled,
            &SettingValue::Bool(true),
            None,
        )
        .unwrap();
    drop(store);

    let reopened = open(&dir);
    assert_eq!(
        reopened
            .get_setting(SettingKey::Hotkey)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::Hotkey("Ctrl+Space".into())
    );
    assert_eq!(
        reopened
            .get_setting(SettingKey::ClipboardEnabled)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::Bool(false)
    );
    assert_eq!(
        reopened
            .get_setting(SettingKey::ClipboardDefaultAction)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::ClipboardActivation(ClipboardActivationAction::PlainText)
    );
    assert_eq!(
        reopened
            .get_setting(SettingKey::ClipboardRetention)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::ClipboardRetention(RetentionPreset::ThreeMonths)
    );
    assert_eq!(
        reopened
            .get_setting(SettingKey::ClipboardExcludedApps)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::ClipboardExcludedApps(apps)
    );
    assert_eq!(
        reopened
            .get_setting(SettingKey::ClipboardOcrEnabled)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::Bool(true)
    );
}

#[test]
fn backup_excludes_device_local_clipboard_settings() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    store
        .set_setting(
            SettingKey::ClipboardEnabled,
            &SettingValue::Bool(false),
            None,
        )
        .unwrap();
    store
        .set_setting(
            SettingKey::ClipboardOcrEnabled,
            &SettingValue::Bool(true),
            None,
        )
        .unwrap();
    store
        .set_setting(SettingKey::ClipboardPaused, &SettingValue::Bool(true), None)
        .unwrap();
    let backup_path = dir.path().join("backup.sqlite");
    let summary = store.backup_to(&backup_path).unwrap();
    assert_eq!(summary.settings_count, 1);
    drop(store);

    let mut reopened = open(&dir);
    reopened.restore_from(&backup_path).unwrap();
    assert_eq!(
        reopened
            .get_setting(SettingKey::ClipboardEnabled)
            .unwrap()
            .unwrap()
            .value,
        SettingValue::Bool(false)
    );
    assert!(
        reopened
            .get_setting(SettingKey::ClipboardOcrEnabled)
            .unwrap()
            .is_none()
    );
    assert!(
        reopened
            .get_setting(SettingKey::ClipboardPaused)
            .unwrap()
            .is_none()
    );
}

#[test]
fn invalid_clipboard_settings_are_rejected_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    assert!(matches!(
        store.set_setting(
            SettingKey::ClipboardHistoryShortcut,
            &SettingValue::Hotkey("not-a-hotkey".into()),
            None
        ),
        Err(StorageError::InvalidSetting { .. })
    ));
    let duplicate = vec![
        ExcludedApplication {
            id: "Code".into(),
            name: "VS Code".into(),
        },
        ExcludedApplication {
            id: "code".into(),
            name: "VS Code 2".into(),
        },
    ];
    assert!(matches!(
        store.set_setting(
            SettingKey::ClipboardExcludedApps,
            &SettingValue::ClipboardExcludedApps(duplicate),
            None
        ),
        Err(StorageError::InvalidSetting { .. })
    ));
    assert!(matches!(
        store.set_setting(
            SettingKey::ClipboardRetention,
            &SettingValue::Bool(true),
            None
        ),
        Err(StorageError::InvalidSetting { .. })
    ));
    let too_many: Vec<ExcludedApplication> = (0..ansa_storage::MAX_EXCLUDED_APPLICATIONS + 1)
        .map(|index| ExcludedApplication {
            id: format!("app{index}"),
            name: format!("App {index}"),
        })
        .collect();
    assert!(matches!(
        store.set_setting(
            SettingKey::ClipboardExcludedApps,
            &SettingValue::ClipboardExcludedApps(too_many),
            None
        ),
        Err(StorageError::InvalidSetting { .. })
    ));
    assert!(
        store
            .get_setting(SettingKey::ClipboardRetention)
            .unwrap()
            .is_none(),
        "rejected values are never persisted"
    );
}
