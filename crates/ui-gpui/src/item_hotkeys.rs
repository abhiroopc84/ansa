//! Global bindings for launcher items that can open without changing views.
use crate::*;
use ansa_platform_api::{
    host_lifecycle::HostBackend,
    hotkey::{HotkeyBinding, HotkeyRegistration},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct ItemHotkeys {
    catalog_revision: Option<u64>,
    active: BTreeMap<CommandId, HotkeyRegistration>,
}

fn launchable(command: &Command) -> bool {
    matches!(
        command.kind,
        CommandKind::Application { .. } | CommandKind::Quicklink { .. }
    )
}

pub(crate) fn supports(command: &Command) -> bool {
    launchable(command)
        && matches!(
            HostBackend::current(),
            HostBackend::Windows | HostBackend::X11 | HostBackend::MacOs
        )
}

impl Launcher {
    pub(crate) fn sync_item_hotkeys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let revision = self.registry.catalog_revision();
        if self.item_hotkeys.catalog_revision == Some(revision)
            || self.launcher_history().hotkeys.is_empty()
        {
            return;
        }
        self.item_hotkeys.catalog_revision = Some(revision);
        let desired: BTreeMap<_, _> = self
            .registry
            .commands()
            .into_iter()
            .filter_map(|command| {
                let binding = self.launcher_history().hotkeys.get(command.id.as_str())?;
                if supports(command) && self.can_favorite(command) {
                    Some((command.id.clone(), HotkeyBinding::parse(binding)))
                } else {
                    None
                }
            })
            .collect();
        self.item_hotkeys.active.retain(|id, registration| {
            let desired = desired
                .get(id)
                .and_then(|binding| binding.as_ref().ok())
                .copied();
            desired == Some(registration.binding())
        });
        for (id, binding) in desired {
            if self.item_hotkeys.active.contains_key(&id) {
                continue;
            }
            match binding
                .map_err(|error| error.to_string())
                .and_then(|binding| self.register_item_hotkey(&id, binding, window, cx))
            {
                Ok(registration) => {
                    self.item_hotkeys.active.insert(id, registration);
                }
                Err(error) => {
                    self.notify_collection(format!("Item hotkey unavailable: {error}"), cx)
                }
            }
        }
    }

    fn register_item_hotkey(
        &mut self,
        id: &CommandId,
        binding: HotkeyBinding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<HotkeyRegistration, String> {
        let (sender, receiver) = async_channel::bounded(1);
        let registration = HotkeyRegistration::register_binding(binding, move |event| {
            let _ = sender.try_send((Instant::now(), event));
        })
        .map_err(|error| error.to_string())?;
        let id = id.clone();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok((pressed, event)) = receiver.recv().await {
                if pressed.elapsed() > Duration::from_secs(1) {
                    continue;
                }
                if this
                    .update_in(cx, |this, window, cx| {
                        if this
                            .item_hotkeys
                            .active
                            .get(&id)
                            .is_none_or(|binding| !binding.accepts(event))
                            || this.form_open()
                            || this.is_composing(cx)
                        {
                            return;
                        }
                        #[cfg(windows)]
                        if this.local.window_config.editor.is_some() {
                            return;
                        }
                        let command = this
                            .registry
                            .commands()
                            .into_iter()
                            .find(|command| {
                                command.id == id
                                    && launchable(command)
                                    && this.can_favorite(command)
                            })
                            .cloned();
                        if let Some(command) = command {
                            this.execute_root_command(command, window, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Ok(registration)
    }

    pub(crate) fn save_item_hotkey(
        &mut self,
        id: CommandId,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut history = self.launcher_history().clone();
        if value.is_empty() {
            history.hotkeys.remove(id.as_str());
            self.save_history(history)?;
            self.item_hotkeys.active.remove(&id);
        } else {
            let binding = HotkeyBinding::parse(value).map_err(|error| error.to_string())?;
            if self
                .item_hotkeys
                .active
                .get(&id)
                .is_some_and(|registration| registration.binding() == binding)
            {
                return Ok(());
            }
            // Acquire the new chord before saving or dropping the old one.
            let registration = self.register_item_hotkey(&id, binding, window, cx)?;
            history.hotkeys.insert(id.to_string(), binding.canonical());
            self.save_history(history)?;
            self.item_hotkeys.active.insert(id, registration);
        }
        self.resync_search();
        Ok(())
    }
}
