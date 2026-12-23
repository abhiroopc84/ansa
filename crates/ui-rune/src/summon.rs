//! The native binding, its stored setting and the setup recorder share one spelling.
use ansa_platform_api::hotkey::HotkeyBinding;
use ansa_storage::{SettingKey, SettingValue};

pub(crate) fn saved(driver: &ansa_alpha::DailyDriver) -> HotkeyBinding {
    driver
        .get_or_default(SettingKey::Hotkey)
        .ok()
        .and_then(|snapshot| match snapshot.value {
            SettingValue::Hotkey(text) => HotkeyBinding::parse(&text).ok(),
            _ => None,
        })
        .unwrap_or(HotkeyBinding::DEFAULT)
}
