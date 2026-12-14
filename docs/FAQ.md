# FAQ

## Is this ready to use?

It is an alpha that works. Install it, use it, report what breaks. What it is not:
code-signed, auto-updating, accessible-verified, or tested on anything except
Windows 11 x64. [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) is the honest list
and it is short enough to read.

## Why another launcher?

Because the alternatives are either a web runtime, an account, a paid subscription
or a closed extension platform. Ansa is Rust, native, offline for everything it
does locally, Apache-2.0, and auditable. It is not trying to be Raycast: there is
no extension ecosystem and none is claimed.

## Does it need internet?

No. Search, launching, the calculator, emoji, snippets, scripts, clipboard history
and window actions are fully local. The single network path is **link preview**,
which fetches the page behind a link you copied or selected — and only from the
host in the link, under strict bounds. You can avoid it entirely by not selecting
link rows.

## Does it phone home?

No account, no telemetry, no analytics, no crash reporting, no update check. See
[PRIVACY.md](../PRIVACY.md) for the packet-level description.

## Why does Windows warn me when I run the installer?

The binaries are not code-signed, so SmartScreen shows "Windows protected your
PC". Choose **More info → Run anyway**. A certificate costs money and requires an
owner decision; until then the project says plainly that the build is unsigned
and publishes SHA-256 checksums so you can at least verify integrity.

## Why is `Ctrl+Space` not working?

Something else owns it — frequently an IME, a screenshot tool or an IDE. Ansa
reports the conflict instead of silently stealing the chord. Rebinding from the UI
is not implemented yet; close the other application and restart Ansa, or launch
from the Start Menu. [TROUBLESHOOTING.md](TROUBLESHOOTING.md#ctrlspace-does-nothing)
has the diagnostic path.

## Where is my data, and does uninstalling delete it?

`%LOCALAPPDATA%\Ansa\alpha`. The uninstaller does **not** delete it, so a
reinstall keeps your favourites, snippets, scripts and settings. Delete that
folder yourself for a clean slate.

## Is my clipboard history encrypted?

Sealed with Windows DPAPI before it is written, yes — but DPAPI is *user-bound*,
not passphrase-bound. Any process running as you can ask Windows to unseal it. It
protects against another account, a copied disk image or a naive file copy. It is
not protection against malware already running in your session. `lock()` in the UI
is a session gate, not cryptographic re-authentication.

## Can I sync settings between machines?

Not yet. Copying the data directory works for settings, quicklinks, snippets and
scripts, but anything sealed with DPAPI will not decrypt under another user or on
another machine.

## Does it replace the Windows Start Menu?

No. It indexes what the Start Menu and the packaged-app registry already contain
and launches the same targets. If an application is missing from Ansa, it is
missing from those sources too — `ansa doctor` and *Refresh Applications* are the
diagnostics.

## Why did nothing happen when I ran an app?

Ansa reports the outcome. `Denied` means Windows refused activation (the target's
window may be owned by an elevated process); `Unverified` means the action was
dispatched but could not be confirmed; `Failed`/`NoTarget` means the shortcut is
broken and needs a refresh or a reinstall of that application. The launcher stays
open with the reason instead of pretending it worked.

## Can I run it without installing?

Yes — use the portable ZIP. It still writes its data to
`%LOCALAPPDATA%\Ansa\alpha` unless you set `ANSA_DATA_DIR`.

## Does it support Windows 10 or ARM64?

Windows 10 is untested. Windows 11 ARM64 runs the x64 build under emulation and is
untested; there is no native ARM64 binary. Neither is a supported configuration
and neither has acceptance evidence.

## Is there a macOS or Linux version?

Adapters exist and are compile-checked. They have not passed native acceptance, so
there is no download and no support claim. [platform-parity.md](platform-parity.md)
records what was and was not verified.

## Why no extensions or plugins?

An extension runtime is a security boundary: it needs a sandbox, a permission
model and a review process before it can ship. The repository has none of those,
and no placeholder "extensions" button either.

## Can I contribute without writing Rust?

Yes: reproducible bug reports, documentation fixes, screenshots with measured
critiques, and test scenarios are all wanted. [CONTRIBUTING.md](../CONTRIBUTING.md)
lists the paths, including the ones that are blocked today.

## How do I get a feature prioritised?

Open a feature request with the workflow it unblocks. [ROADMAP.md](../ROADMAP.md)
is ordered by release gates, not by vote counts; a request that removes a release
gate jumps the queue.

## How is the project funded?

It is not. There is no company, sponsorship, paid tier or support contract. That
is why there are no dates on the roadmap.

## How do I report a security problem?

Privately, through GitHub Security Advisories on the repository — never in a
public issue. [SECURITY.md](../SECURITY.md) has the exact steps and the response
expectations (volunteer time, no SLA).
