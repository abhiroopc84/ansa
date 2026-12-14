# Product Hunt — founder comment

Post as the first comment the moment the listing goes live. Plain text, no
formatting tricks, no emoji. ~280 words.

---

I built Ansa because I wanted a launcher on Windows that did not need a webview
and did not need an account.

It does the ordinary things: Ctrl+Space, type, Enter. Application search is
deterministic — exact, prefix, token, fuzzy — with a golden relevance corpus in
the repo and a held-out top-1 of 0.897, so the ranking is something you can
inspect rather than trust. Empty box gives you active runs, favourites,
suggestions and a few first-use commands. Calculator is offline and typed:
`=10 km to mi` either works or tells you why not. Emoji search is a licensed
Unicode 16.0 set, 139 entries. Clipboard history is sealed with Windows DPAPI.
Snippets and scripts are local files-plus-SQLite, and scripts run with your
privileges.

Things I want to be upfront about, because they are the parts that decide whether
this is useful to you:

- It is `0.1.0-alpha.1`. Windows 11 x64 only. No macOS or Linux build — adapters
  exist in the tree, they are not supported.
- The binary is not code-signed. SmartScreen will warn you. That is expected, and
  there are checksums on the release.
- No auto-update. No telemetry, so I genuinely do not know how many people run it.
- No extensions, no file search, no sync. None of it is planned for this alpha.
- Scripts are not sandboxed. DPAPI is user-bound, not passphrase-protected.
- No screen-reader acceptance run yet. Keyboard-only navigation is implemented
  throughout, but that is not the same claim and I am not making it.

It is Apache-2.0 and the source is the whole argument:
https://github.com/ansalabs/ansa

If something breaks, the most useful thing you can send me is what you typed and
what the status line said. I read all of it.
