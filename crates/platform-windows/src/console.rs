//! Console attachment for a GUI-subsystem binary.
//!
//! The launcher is built with `windows_subsystem = "windows"` so launching it
//! from the installer or Explorer never allocates a terminal. A launch from a
//! terminal borrows the parent's console here so diagnostics stay visible;
//! from Explorer the call fails and the process simply has nowhere to print.

const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
extern "system" {
    fn AttachConsole(process_id: u32) -> i32;
}

/// Attach to the launching terminal's console when there is one.
///
/// Must run before the first write to stdout/stderr: the standard handles are
/// resolved lazily, so an early attach is what makes `println!` work from a
/// shell. Returns whether a console was attached.
pub fn attach_parent_console() -> bool {
    // SAFETY: no pointers are involved; a failed attach is reported by the
    // return value and leaves the process without a console, which is the
    // intended Explorer behaviour.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}
