//! macOS native insertion host.
use crate::foreground::foreground_application;
use ansa_clipboard::{
    ClipboardContent, ClipboardOwner, FocusOutcome, HostFailure, InsertionEvidence, InsertionHost,
    InsertionTarget, ObservedTarget, PasteAttempt, TargetPermission,
};
use std::process::{Command, Stdio};

#[derive(Debug, Default)]
pub struct MacInsertionHost {
    last_write_sequence: Option<u64>,
}

impl MacInsertionHost {
    pub fn new() -> Self {
        Self::default()
    }
}

fn change_count() -> u64 {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSPasteboard;
    autoreleasepool(|_| u64::try_from(NSPasteboard::generalPasteboard().changeCount()).unwrap_or(0))
}

fn running_process(pid: u32) -> Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> {
    use objc2_app_kit::NSRunningApplication;
    let pid = i32::try_from(pid).ok()?;
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
}

fn is_foreground(pid: u32) -> bool {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    autoreleasepool(|_| {
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|app| app.processIdentifier() == pid)
    })
}

/// Resolve a stable application identifier (bundle ID or executable name) for
/// a process id so terminal destinations can be detected cross-platform.
pub fn application_identifier(pid: u32) -> Option<String> {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSRunningApplication;
    let pid = i32::try_from(pid).ok()?;
    autoreleasepool(|pool| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        if let Some(bundle) = app.bundleIdentifier() {
            return Some(unsafe { bundle.to_str(pool) }.to_owned());
        }
        let url = app.executableURL()?;
        url.lastPathComponent()
            .map(|name| unsafe { name.to_str(pool) }.to_owned())
    })
}

pub fn capture_target(generation: u64) -> Option<InsertionTarget> {
    let app = foreground_application()?;
    let pid = app.process_id?;
    if pid == std::process::id() {
        return None;
    }
    Some(InsertionTarget {
        process_id: pid,
        process_created_at: 0,
        window_handle: isize::try_from(pid).ok()?,
        window_thread_id: 0,
        generation,
        permission: TargetPermission::Allowed,
        foreground: true,
    })
}

impl InsertionHost for MacInsertionHost {
    fn write_clipboard(&mut self, content: &ClipboardContent) -> Result<u64, HostFailure> {
        ansa_clipboard::write_clipboard_content(content)
            .map_err(|_| HostFailure::ClipboardWrite)?;
        let mut sequence = change_count();
        if sequence == 0 {
            sequence = 1;
        }
        self.last_write_sequence = Some(sequence);
        Ok(sequence)
    }

    fn clipboard_sequence(&mut self) -> u64 {
        change_count()
    }

    fn clipboard_owner(&mut self) -> ClipboardOwner {
        let current = change_count();
        match self.last_write_sequence {
            Some(sequence) if sequence != 0 && sequence == current => ClipboardOwner::Ours,
            Some(_) => ClipboardOwner::Other,
            None => ClipboardOwner::Unknown,
        }
    }

    fn observe_target(&mut self, target: &InsertionTarget) -> Result<ObservedTarget, HostFailure> {
        let exists = running_process(target.process_id).is_some();
        Ok(ObservedTarget {
            exists,
            process_id: target.process_id,
            process_created_at: 0,
            window_handle: target.window_handle,
            window_thread_id: 0,
            generation: target.generation,
            permission: TargetPermission::Allowed,
            secure_input: false,
            ime_composing: false,
            foreground: is_foreground(target.process_id),
        })
    }

    fn request_focus(&mut self, target: &InsertionTarget) -> FocusOutcome {
        use objc2::rc::autoreleasepool;
        use objc2_app_kit::NSApplicationActivationOptions;
        let Some(app) = running_process(target.process_id) else {
            return FocusOutcome::Denied;
        };
        let activated =
            autoreleasepool(|_| app.activateWithOptions(NSApplicationActivationOptions::empty()));
        if !activated {
            return FocusOutcome::Denied;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
        if is_foreground(target.process_id) {
            FocusOutcome::Granted
        } else {
            FocusOutcome::Denied
        }
    }

    fn send_paste(&mut self, target: &InsertionTarget, expected_sequence: u64) -> PasteAttempt {
        if expected_sequence == 0
            || change_count() != expected_sequence
            || !is_foreground(target.process_id)
        {
            return PasteAttempt::Failed;
        }
        let status = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg("tell application \"System Events\" to keystroke \"v\" using command down")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match status {
            Ok(status) if status.success() => PasteAttempt::Sent,
            _ => PasteAttempt::Failed,
        }
    }

    fn observe_insertion(
        &mut self,
        _target: &InsertionTarget,
        _expected: &ClipboardContent,
    ) -> InsertionEvidence {
        InsertionEvidence::Unavailable
    }
}
