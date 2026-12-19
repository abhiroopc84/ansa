//! The native binding, its stored setting and the setup recorder share one spelling.
use crate::*;
use ansa_platform_api::{
    host_lifecycle::HostBackend,
    hotkey::{HotkeyBinding, HotkeyRegistration},
};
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

impl Launcher {
    fn registration(&self) -> Option<&HotkeyRegistration> {
        #[cfg(windows)]
        return self.hotkey.as_ref();
        #[cfg(not(windows))]
        self.native_host.registration.as_ref()
    }

    pub(crate) fn summon_binding(&self) -> Option<HotkeyBinding> {
        self.registration().map(HotkeyRegistration::binding)
    }

    pub(crate) fn summon_label(&self) -> String {
        self.registration()
            .map_or(HotkeyBinding::DEFAULT, HotkeyRegistration::binding)
            .display(HostBackend::current())
    }

    pub(crate) fn recording_shortcut(&self) -> bool {
        self.setup.as_ref().is_some_and(|setup| setup.recording)
    }

    // The OS delivers an already-registered chord to the global callback,
    // not the focused key recorder. Don't dismiss setup in that case.
    pub(crate) fn capture_active_shortcut(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.visible || !self.recording_shortcut() {
            return false;
        }
        let label = self.summon_label();
        if let Some(setup) = &mut self.setup {
            setup.candidate = ansa_onboarding::Shortcut::parse(&label).unwrap_or_default();
            setup.recording = false;
            setup.focus_control(daily::SetupControl::Continue);
            cx.notify();
        }
        true
    }

    /// Checks whether a binding can be registered without replacing the
    /// current global shortcut.
    pub(crate) fn validate_hotkey(&self, binding: HotkeyBinding) -> Result<(), String> {
        let registration = self
            .registration()
            .ok_or_else(|| "Global shortcuts are unavailable.".to_owned())?;
        registration
            .probe_binding(binding)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn apply_hotkey(&mut self, binding: HotkeyBinding) -> Result<(), String> {
        if self.hotkey_registered() && self.registration().is_some_and(|r| r.binding() == binding) {
            return Ok(());
        }
        let driver = self.driver.as_ref().ok_or("Storage is busy. Try again.")?;
        let revision = driver
            .get_or_default(SettingKey::Hotkey)
            .map_err(|e| e.to_string())?
            .revision;
        #[cfg(windows)]
        let registration = &mut self.hotkey;
        #[cfg(not(windows))]
        let registration = &mut self.native_host.registration;
        registration
            .as_mut()
            .ok_or("Global shortcuts are unavailable.")?
            .rebind(binding, |chord| {
                driver
                    .set_setting(
                        SettingKey::Hotkey,
                        &SettingValue::Hotkey(chord.canonical()),
                        revision,
                    )
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| error.to_string())?;
        #[cfg(windows)]
        {
            self.hotkey_notice = None;
        }
        #[cfg(not(windows))]
        {
            self.native_host.registration_error = None;
        }
        if let Some(settings) = &mut self.persisted_settings {
            settings.hotkey = binding.canonical();
        }
        Ok(())
    }

    pub(crate) fn apply_shortcut(
        &mut self,
        candidate: ansa_onboarding::Shortcut,
    ) -> Result<(), String> {
        let binding = HotkeyBinding::parse(&candidate.display()).map_err(|e| e.to_string())?;
        self.apply_hotkey(binding)
    }
}
