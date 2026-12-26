//! Embeds the Windows icon and version resource in the launcher executable.
//!
//! The executable ships with a real `.ico` and `VERSIONINFO` block so that
//! Explorer, the taskbar, the Start Menu and the installer all show the same
//! name, publisher and version instead of a blank generic binary. The version
//! numbers come from `CARGO_PKG_VERSION`, so `Cargo.toml` stays the single
//! source of truth for the application version.
//!
//! The resource compiler (`rc.exe`, part of the Windows SDK) is located at
//! build time. When it is missing the build still succeeds and emits a warning
//! naming the missing tool: a compiler-less contributor machine still gets a
//! working launcher, and release builds fail the packaging check instead,
//! because `scripts/release/package.ps1` verifies the version resource of the
//! artifact it stages.
//!
//! Rune embeds the application manifest (PerMonitorV2 DPI awareness), so this
//! build script deliberately adds no second `RT_MANIFEST` resource.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Rune's transparent DirectComposition window setup recurses through adapter fallback in
        // debug builds; Windows' default 1 MiB main-thread stack is too small for it.
        println!("cargo:rustc-link-arg-bins=/STACK:16777216");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        embed_macos_info_plist();
        return;
    }
    println!("cargo:rerun-if-env-changed=ANSA_RC");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    println!("cargo:rerun-if-changed=../../VERSION");
    // Icon resource ids consumed by `ansa_ui_rune::app_icon_resource`: 1 dark,
    // 2 light, 3 development build, 4 alpha channel.
    let icons = [
        (1_u16, manifest_dir.join("../../assets/branding/ansa.ico")),
        (
            2_u16,
            manifest_dir.join("../../assets/branding/ansa-light.ico"),
        ),
        (
            3_u16,
            manifest_dir.join("../../assets/branding/ansa-dev.ico"),
        ),
        (
            4_u16,
            manifest_dir.join("../../assets/branding/ansa-alpha.ico"),
        ),
    ];
    for (id, icon) in &icons {
        println!("cargo:rerun-if-changed={}", icon.display());
        if !icon.is_file() {
            println!(
                "cargo:warning=missing {}; icon resource {id} will be unavailable",
                icon.display()
            );
        }
    }
    if !icons[0].1.is_file() {
        println!(
            "cargo:warning=missing {}; the executable will have no icon",
            icons[0].1.display()
        );
        return;
    }

    let version = release_version(&manifest_dir);
    let numbers = windows_version(&version);

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    let rc_path = out_dir.join("ansa.resource.rc");
    let res_path = out_dir.join("ansa.resource.res");
    let source = resource_script(&icons, &numbers, &version);
    if let Err(error) = std::fs::write(&rc_path, source) {
        println!("cargo:warning=could not write the resource script: {error}");
        return;
    }

    let Some(rc) = find_resource_compiler() else {
        println!(
            "cargo:warning=rc.exe (Windows SDK) was not found, so the executable has no icon or \
             version resource. Install the Windows SDK, or set ANSA_RC to its full path, before \
             building a distributable binary."
        );
        return;
    };

    match run_resource_compiler(&rc, &rc_path, &res_path) {
        Ok(()) => println!("cargo:rustc-link-arg-bins={}", res_path.display()),
        Err(error) => {
            println!("cargo:warning=resource compilation failed ({error}); building without it")
        }
    }
}

/// The released product version.
///
/// `VERSION` at the repository root is the single source for artifact names,
/// the Windows version resource and the About surface. Cargo keeps the semver
/// core (`0.1.0`) because intra-workspace path dependencies use caret
/// requirements that reject a prerelease. Missing or malformed files fall back
/// to the crate version, and `scripts/release/version.py --check` keeps the two
/// in step on every CI run.
fn release_version(manifest_dir: &Path) -> String {
    let path = manifest_dir.join("../../VERSION");
    if let Ok(text) = std::fs::read_to_string(&path) {
        let trimmed = text.trim();
        if !trimmed.is_empty() && trimmed.starts_with(|c: char| c.is_ascii_digit()) {
            return trimmed.to_owned();
        }
    }
    std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_owned())
}

/// Embeds the macOS bundle metadata in the executable's `__info_plist`
/// section. Bare `cargo run` binaries still get camera usage text and URL
/// scheme metadata; `scripts/macos/bundle.sh` additionally packages the binary
/// inside an `.app` so LaunchServices can register the `ansa://` handler.
fn embed_macos_info_plist() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let template = manifest_dir.join("Info.plist");
    println!("cargo:rerun-if-changed={}", template.display());
    println!("cargo:rerun-if-changed=../../VERSION");
    let version = release_version(&manifest_dir);
    let contents = match std::fs::read_to_string(&template) {
        Ok(contents) => contents.replace("__VERSION__", &version),
        Err(error) => {
            println!(
                "cargo:warning=could not read {}: {error}; macOS bundle metadata was not embedded",
                template.display()
            );
            return;
        }
    };
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    let plist_path = out_dir.join("Info.plist");
    if let Err(error) = std::fs::write(&plist_path, contents) {
        println!(
            "cargo:warning=could not write {}: {error}; macOS bundle metadata was not embedded",
            plist_path.display()
        );
        return;
    }
    println!(
        "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
        plist_path.display()
    );
}

/// Numeric form of the crate version, zero padded to four fields.
/// `1.4.2` becomes `1,4,2,0`. A prerelease (`1.4.2-beta.3`) keeps the numeric
/// core, because the Windows version fields are unsigned 16-bit integers with
/// no prerelease channel; the exact string is kept in `ProductVersion` text.
fn windows_version(version: &str) -> [u16; 4] {
    let core = version
        .split(['-', '+'])
        .next()
        .unwrap_or(version)
        .trim_start_matches('v');
    let mut numbers = [0u16; 4];
    for (slot, part) in numbers.iter_mut().zip(core.split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    numbers
}

fn resource_script(icons: &[(u16, PathBuf)], numbers: &[u16; 4], version: &str) -> String {
    // `1` is the icon group Windows uses for Explorer, the taskbar and Alt+Tab.
    // `2`..`4` are loaded at runtime by Rune (`set_app_icon_resource`) for the
    // light appearance, development builds and alpha builds.
    let resources = icons
        .iter()
        .filter(|(_, path)| path.is_file())
        .map(|(id, path)| {
            format!(
                "{id} ICON \"{}\"\r\n",
                path.display().to_string().replace('\\', "\\\\")
            )
        })
        .collect::<String>();
    format!(
        "{resources}\r\n\
         1 VERSIONINFO\r\n\
         FILEVERSION {a},{b},{c},{d}\r\n\
         PRODUCTVERSION {a},{b},{c},{d}\r\n\
         FILEFLAGSMASK 0x3fL\r\n\
         FILEFLAGS 0x0L\r\n\
         FILEOS 0x40004L\r\n\
         FILETYPE 0x1L\r\n\
         FILESUBTYPE 0x0L\r\n\
         BEGIN\r\n\
         \x20   BLOCK \"StringFileInfo\"\r\n\
         \x20   BEGIN\r\n\
         \x20       BLOCK \"040904b0\"\r\n\
         \x20       BEGIN\r\n\
         \x20           VALUE \"FileDescription\", \"ansa keyboard launcher\"\r\n\
         \x20           VALUE \"FileVersion\", \"{version}\"\r\n\
         \x20           VALUE \"InternalName\", \"ansa-desktop\"\r\n\
         \x20           VALUE \"OriginalFilename\", \"ansa-desktop.exe\"\r\n\
         \x20           VALUE \"ProductName\", \"ansa\"\r\n\
         \x20           VALUE \"ProductVersion\", \"{version}\"\r\n\
         \x20           VALUE \"CompanyName\", \"ansa contributors\"\r\n\
         \x20           VALUE \"LegalCopyright\", \"Copyright ansa contributors. Apache-2.0.\"\r\n\
         \x20           VALUE \"Comments\", \"Local-first keyboard launcher. Apache-2.0.\"\r\n\
         \x20       END\r\n\
         \x20   END\r\n\
         \x20   BLOCK \"VarFileInfo\"\r\n\
         \x20   BEGIN\r\n\
         \x20       VALUE \"Translation\", 0x409, 0x4b0\r\n\
         \x20   END\r\n\
         END\r\n",
        resources = resources,
        a = numbers[0],
        b = numbers[1],
        c = numbers[2],
        d = numbers[3],
    )
}

fn run_resource_compiler(rc: &Path, script: &Path, output: &Path) -> Result<(), String> {
    let result = Command::new(rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(output)
        .arg(script)
        .output()
        .map_err(|error| format!("could not start {}: {error}", rc.display()))?;
    if result.status.success() {
        return Ok(());
    }
    Err(format!(
        "{} exited with {}: {}{}",
        rc.display(),
        result.status,
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    ))
}

/// Finds the Windows SDK resource compiler without a new build dependency.
///
/// `ANSA_RC` wins, then `PATH`, then the newest `Windows Kits\10\bin\*\x64`
/// installation. ARM64 hosts keep using the x64 compiler under emulation; the
/// target binary is x64 in every documented build.
fn find_resource_compiler() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ANSA_RC") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(output) = Command::new("where.exe").arg("rc.exe").output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(first) = stdout.lines().map(str::trim).find(|line| !line.is_empty()) {
            let path = PathBuf::from(first);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let kits = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|base| {
            PathBuf::from(base)
                .join("Windows Kits")
                .join("10")
                .join("bin")
        })
        .find(|path| path.is_dir())?;
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(&kits)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("x64").join("rc.exe"))
        .filter(|path| path.is_file())
        .collect();
    candidates.sort();
    candidates.pop()
}
