# Troubleshooting

Start with the symptom. Every section ends with what to collect before you open an
issue.

- [The installer will not run](#the-installer-will-not-run)
- [Ctrl+Space does nothing](#ctrlspace-does-nothing)
- [The launcher opens but the window is invisible or blank](#the-launcher-opens-but-the-window-is-invisible-or-blank)
- [Applications are missing](#applications-are-missing)
- [Launching does nothing, or "Denied"](#launching-does-nothing-or-denied)
- [The database is corrupt or Ansa will not start](#the-database-is-corrupt-or-ansa-will-not-start)
- [Storage says the data directory is locked](#storage-says-the-data-directory-is-locked)
- [Clipboard history is empty](#clipboard-history-is-empty)
- [Glass looks wrong](#glass-looks-wrong)
- [The window is the wrong size or ignores my mode](#the-window-is-the-wrong-size-or-ignores-my-mode)
- [A script will not stop](#a-script-will-not-stop)
- [Diagnostics to collect](#diagnostics-to-collect)

## The installer will not run

**SmartScreen: "Windows protected your PC".** Expected — the build is unsigned.
**More info → Run anyway.**

**"This app can't run on your PC".** You are on a 32-bit or ARM32 Windows, or the
download is truncated. Check `Get-FileHash` against `SHA256SUMS.txt`.

**Antivirus quarantines the installer.** Unsigned binaries are sometimes flagged
heuristically. Do not disable your AV. Verify the checksum, submit it to your
vendor as a false positive if you trust the release, or build from source
([BUILDING.md](BUILDING.md)).

**Install fails with "access denied" writing to `%LOCALAPPDATA%`.** Your profile
directory permissions are unusual (roaming profile, locked-down corporate image).
Install to a writable directory with `/DIR="D:\Apps\Ansa"`.

**Nothing happens at all when run silently.** Add `/LOG="%TEMP%\ansa-install.log"`
and read the tail.

## Ctrl+Space does nothing

1. Is Ansa running? Check Task Manager for `ansa-desktop.exe`. The hotkey exists
   only while the process does.
2. Is the shortcut registered? Open Ansa from the Start Menu and read the status
   line. A conflict or a denial is reported there, in words, on purpose.
3. Find the owner: common culprits are IME switch shortcuts, screenshot tools,
   IDEs, virtual-desktop tools and previous launcher installations. Close the
   candidate and restart Ansa.
4. Still nothing? `ansa doctor` reports platform and catalog state, and the log at
   `%LOCALAPPDATA%\Ansa\alpha\logs\desktop.log` records the registration attempt.

To change the shortcut, run `Start Setup`, select **Record your own…**, press a
new combination and confirm with `Enter`.

## The launcher opens but the window is invisible or blank

- **Nothing visible but the process is running:** the window may be on another
  virtual desktop or monitor. `Ctrl+Space` again, or use the taskbar.
- **Blank or black window:** the GPU path failed. Remote sessions, VMs without
  3D acceleration and very old drivers are the usual causes. Try a physical
  session. If it reproduces there, it is a renderer bug worth reporting.
- **Window appears and immediately closes:** launch from a terminal
  (`.\ansa-desktop.exe`) and read stderr; also check
  `%LOCALAPPDATA%\Ansa\alpha\logs\desktop.log`.

## Applications are missing

Applications come from `.lnk` files in your Start Menu folders and from packaged
apps. So:

1. If it is missing from the Start Menu, Ansa cannot see it either.
2. Run `Refresh Applications` (built-in command) or `ansa apps` from a terminal.
3. `ansa doctor` prints counts: classic, packaged and broken. Three broken entries
   on a healthy machine is normal (stale uninstall shortcuts).
4. Applications in other users' profiles, portable `.exe` files you never
   shortcut, and apps installed after Ansa started (before a refresh) will not
   appear.

## Launching does nothing, or "Denied"

| Status | Meaning | What to do |
|---|---|---|
| `Denied` | Windows refused to activate the target window | The target may run elevated while Ansa does not. Do not run Ansa as administrator to work around it; that weakens the security boundary. Launch the app yourself once. |
| `Unverified` | The action was dispatched, no confirmation observed | Check whether the app started; if it did, this is a reporting limitation, not a failure. |
| `Failed` / `NoTarget` | The shortcut points nowhere or the target moved | Refresh the catalog; reinstall the application |
| Nothing at all | The row was not an application (a broken quicklink, a disabled command) | Read the row's subtitle |

## The database is corrupt or Ansa will not start

Ansa uses SQLite with WAL. If startup reports a storage error:

1. Close Ansa completely (check Task Manager).
2. Back up the whole `%LOCALAPPDATA%\Ansa\alpha` directory first.
3. Try `ansa doctor --data-dir <a copy of the directory>`. It reports schema
   version and integrity problems, and it may migrate the database.
4. If the main database is unrecoverable, rename `ansa.sqlite` (and its
   `-wal`/`-shm` siblings) and start again: Ansa creates a fresh database.
   Favourites, quicklinks, snippets and scripts are lost; clipboard history lives
   in `clipboard-history/` and can be deleted separately.
5. The rebuildable cache is `cache.sqlite` — deleting it is always safe.

There is no automatic repair beyond migrations, and no crash-recovery dogfood drill
has been recorded yet.

## Storage says the data directory is locked

Only one instance may own the data directory. This message means:

- another Ansa window/process is running (check Task Manager), or
- the CLI is pointed at the same directory the desktop is using.

Close the desktop before running `ansa quicklink … --data-dir` or
`ansa doctor --data-dir` against the live directory, or point the CLI at a copy.

## Clipboard history is empty

- It only records **while Ansa runs**.
- Check it is not paused or in private mode (both are remembered across restarts).
- Copy something new: history starts at capture time, not retroactively.
- On the first run after an upgrade from an older layout there may be a legacy
  migration; the log records it.
- Images and file lists behave differently from text; see
  [USER_GUIDE.md](USER_GUIDE.md#clipboard-history).

## Glass looks wrong

Ansa reports **Glass: Unavailable** when Windows transparency effects are off,
DirectComposition is unavailable, or the native layer cannot be created. It stays
opaque instead of faking blur. Turn transparency effects on in
Settings → Personalisation → Colours → Transparency effects, then restart Ansa.
Over RDP or in a VM, expect opaque.

You can force opaque for one run: `ansa-desktop.exe --opaque`.

## The window is the wrong size or ignores my mode

- Compact expands automatically when you type or open a panel; that is by design.
- *Expand on navigation* controls whether `↓` expands from compact.
- The mode you selected is restored when the query clears.
- Mixed-DPI multi-monitor setups are the known weak spot: moving the window
  between a 100% and a 150% display may leave it at the previous scale until it is
  hidden and shown again. This is an open limitation; report the exact monitor
  arrangement if you see anything worse.

## A script will not stop

`Escape` (or *Cancel run*) cancels the process tree: a job object on Windows, a
process group with `SIGTERM` and bounded escalation on Unix. A process that
deliberately escapes the job/group can survive — Ansa reports what it did. Close
the window or kill the process from Task Manager if needed.

Scripts are not sandboxed; they run with your privileges.

## Diagnostics to collect

For any report:

```powershell
# version and install location
(Get-Item "$env:LOCALAPPDATA\Programs\Ansa\ansa-desktop.exe").VersionInfo |
  Select-Object ProductVersion, ProductName
# platform, catalog, storage, dataset
ansa doctor
# last lines of the log (no content, safe to share)
Get-Content "$env:LOCALAPPDATA\Ansa\alpha\logs\desktop.log" -Tail 50
```

Also say: Windows version (`winver`), display scaling, whether the window is
compact or expanded, and the exact steps.

**Never include** clipboard contents, snippet bodies, script bodies, tokens,
passwords or private file paths.
