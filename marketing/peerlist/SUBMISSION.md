# Peerlist submission

Account does not exist yet. Create it, complete the profile, then submit the
project. Peerlist project launch fields are close to Product Hunt's; read the live
form for whatever limits apply on the day.

## Fields

**Project name**
Ansa

**Tagline** (keep under 60 characters)

```
A local-first keyboard launcher for Windows
```

**Project URL**

```
https://github.com/ansalabs/ansa
```

**Description**

```
Ansa is a free, open-source keyboard launcher for Windows 11.

Press Ctrl+Space, type, press Enter. It launches installed applications, does
offline arithmetic with units, searches 139 licensed Unicode 16.0 emoji and
symbol entries, keeps a clipboard history, stores snippets and scripts, and moves,
resizes, focuses or closes windows.

Rust core, Rust GPUI interface, no webview. Search is deterministic: exact,
prefix, token and fuzzy tiers over stable identities, with a golden relevance
corpus in the repository and a held-out top-1 of 0.897.

No account, no telemetry, no analytics, no crash reporting. The only outbound
request is preview metadata for a link you copied or selected: public hosts only,
bounded sizes and timeouts, no credentials, no query text logged.

Alpha, and the limits are documented rather than implied: Windows 11 x64 only,
per-user installer with no admin rights plus a portable ZIP, unsigned binary
(SmartScreen may warn), no auto-update, no extension runtime, no file search, no
cloud sync, and no screen-reader acceptance run yet. Scripts run with your
privileges and are not sandboxed. Clipboard history is sealed with Windows DPAPI,
which is user-bound rather than passphrase-protected.

Apache-2.0.
```

**Tags**
Open Source · Developer Tools · Productivity · Windows · Rust · Privacy

**Tech stack**
Rust, GPUI, SQLite, Windows API (Shell Link, AUMID/MSIX, DPAPI, RegisterHotKey)

**Pricing**
Free

**Made by**
Real name and profile, not a brand page. Peerlist projects are attached to people.

**Gallery**
Same five captures as [../product-hunt/SUBMISSION.md](../product-hunt/SUBMISSION.md),
same captions, same order. The clipboard capture
(`docs/alpha/screenshots/linux-wsl/04-clipboard-history.png`) came from a Linux/WSL
session — caption it as the clipboard surface, not as a Windows capture.

## Checklist

- [ ] Account created; profile has name, role, photo.
- [ ] Project added as a project, not as a blog post.
- [ ] Repository link resolves logged out.
- [ ] Description pasted and re-read for any claim the repository does not make.
- [ ] No screenshots added beyond the cleared set.
- [ ] No launch-day upvote ask. Peerlist does not need it and it violates the
      spirit of every one of these platforms.
