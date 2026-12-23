// Windows GUI subsystem: the launcher owns a window, not a console.
//
// Without this the binary is a console application, so launching it from the
// installer or Explorer allocates a terminal window behind the launcher — and
// closing that terminal terminates the process. A terminal launch keeps its
// output because the parent's handles are inherited; when there is no parent
// console the attach call simply fails and nothing is drawn.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    ansa_ui_rune::attach_console();
    match ansa_ui_rune::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
