# Show HN

## Submission

**Title** (59 characters, under HN's limit)

```
Show HN: Ansa – a local-first keyboard launcher for Windows
```

**URL**

```
https://github.com/ansalabs/ansa
```

**Text**

I built Ansa because I wanted a launcher on Windows that did not need a webview
or an account.

Press Ctrl+Space, type, press Enter. It finds installed applications (classic
`.lnk` shortcuts and packaged MSIX/AUMID entries), built-in commands, snippets,
scripts and quicklinks. With an empty box you get a home surface: active runs,
favourites in your order, local suggestions and a few first-use commands.

Search is deterministic and tiered — exact, prefix, token, fuzzy — with stable
identities so ranking does not reshuffle between runs. There is a golden relevance
corpus in the repo and a held-out top-1 of 0.897. That number is from this corpus
and this build; I am not claiming it generalises, and there are no comparative
benchmarks against other launchers. Results render through a virtualized list.

Calculator is offline: numbers, unary signs, `+ - * /`, postfix `%`,
right-associative `^`, parentheses, and units for length, mass, time and
temperature, capped at 256 characters and 32 nesting levels. Units and constants
need a leading `=`. Invalid arithmetic produces a typed error and cannot fall
through to launching an app. There is no shell evaluation anywhere in it.

Implementation: Rust core, Rust GPUI for the interface, no webview. The renderer
and the core are separate crates, so search and calculator logic run in tests
without a renderer. Actions go through a typed command/action registry;
consequential ones need explicit confirmation, and an uncertain effect is reported
as `Denied` or `Unverified` rather than retried.

What is not there, in the order people usually ask: no extension runtime, no MCP
or agent execution, no file search, no cloud sync, no auto-update, no macOS or
Linux build (adapters exist in the tree, not accepted, not supported), no
screen-reader acceptance run, no performance benchmarks. Windows 11 x64 only. The
installer is per-user and needs no admin rights; there is a portable ZIP too. The
binary is not code-signed, so SmartScreen will warn — there is no certificate and
therefore no publisher name to show you.

Clipboard history is sealed with Windows DPAPI, which is user-bound: any process
running as you can decrypt it. Scripts run with your privileges and are not
sandboxed. The only thing that leaves the machine is one outbound HTTP(S) request
to fetch preview metadata for a link you copied or selected — public hosts only,
bounded sizes and timeouts, no credentials, no query text logged. No account, no
analytics, no crash reporting, so I genuinely do not know how many people run it.

It is `0.1.0-alpha.1`. Apache-2.0. Source and the limitations file are the whole
argument:

https://github.com/ansalabs/ansa
https://github.com/ansalabs/ansa/blob/main/docs/alpha/known-limitations.md

Happy to answer questions about the ranking tiers, the GPUI choice, or what broke
on the way here.

## Notes for the poster

- Post as a link submission to the repository, with the text above as the first
  comment, **or** as a text submission with the link at the end. Pick one and do
  not do both.
- Keep the title exactly as written. Do not add "free", "open source" or an
  emoji: HN titles get rewritten by moderators when they read as marketing.
- Do not ask for upvotes anywhere, including in the thread. HN detects voting
  rings and it will bury the post.
- Reply to every technical question for the first several hours. Reply to
  criticism by conceding what is true, not by restating the pitch.
- If someone says "this is just X", the correct reply is a factual difference
  plus the limitation. [../product-hunt/OBJECTIONS.md](../product-hunt/OBJECTIONS.md)
  has the wording.
- If the post does not get traction, do not repost it under a new title in the
  same week. HN allows a repost after a while; it does not allow a campaign.

## Likely questions, answerable now

- **"Why not just use PowerToys Run?"** Different scope and a different bet: no
  webview, a typed action registry, published relevance corpus. If app launch is
  all you need, the built-in tool is fine.
- **"Why GPUI?"** Native Rust UI over a separable core. Cost: GPUI is young, and
  accessibility is an open gate in the repo.
- **"Is the 0.897 held-out or tuned?"** Held out, from the corpus described in the
  repository. It is one number on one corpus, not a benchmark.
- **"Does it collect anything?"** No telemetry. One HTTP(S) request for link
  preview metadata, described above.
- **"Unsigned binary in 2026?"** No certificate. Checksums are published and the
  source builds; the warning is documented rather than explained away.
