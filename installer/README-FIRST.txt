ANSA
====

Ansa is a free, open-source, local-first keyboard launcher for Windows.

WHAT IT DOES

Press Ctrl+Space to open a search window over whatever you are doing.
Start typing to find an application, a built-in command or one of your own
quicklinks, then press Enter to run it. Ansa ranks results locally; nothing is
sent to a server.

WHAT IS INCLUDED IN THIS BUILD

  * application search and launch, with launch-or-switch for running windows
  * a zero-query home: recent runs, favourites and suggestions
  * calculator: type =12*(3+4) or =10 km to mi
  * clipboard history, snippets and scripts (local, vault-sealed)
  * window actions: move, resize, focus and close other windows
  * quicklinks for the URLs you open most
  * Settings (built-in command "Settings") and theme/glass controls

KEYBOARD

  Ctrl+Space      show or hide the launcher
  Up / Down       move the selection (also Ctrl+P / Ctrl+N)
  Enter           run the selected result
  Ctrl+K          open the action panel for the selection
  Ctrl+Shift+T    switch light/dark theme
  Ctrl+Shift+G    toggle the glass backdrop
  Ctrl+Shift+H    toggle the home list
  Escape          close the current layer, then the launcher
  Ctrl+Q          quit Ansa

FIRST RUN

Ansa installs per user and does not need administrator rights. On first launch
it explains the global shortcut and asks for nothing else. If another
application already owns Ctrl+Space, Ansa reports the conflict instead of
silently stealing it.

WHERE YOUR DATA LIVES

  %LOCALAPPDATA%\Ansa\alpha   settings, quicklinks, snippets, scripts, clipboard
                              history, logs and diagnostics

Uninstalling Ansa removes the program. It does not delete that folder, so a
reinstall keeps your data. Delete the folder yourself if you want a clean start.

WHAT THIS BUILD DOES NOT DO

  * no installer-based auto-update; download the next release yourself
  * no account, sync, telemetry or cloud calls
  * no extension runtime, no MCP or agent execution
  * the binary is not code-signed, so Windows SmartScreen may warn on first run

Read docs/KNOWN_LIMITATIONS.md or visit the project page for the complete,
current list.

LINKS

  Project:        https://github.com/ansalabs/ansa
  Documentation:  https://github.com/ansalabs/ansa/tree/main/docs
  Report a bug:   https://github.com/ansalabs/ansa/issues/new/choose
  Releases:       https://github.com/ansalabs/ansa/releases

Ansa is licensed under Apache-2.0. Third-party notices ship in
THIRD_PARTY_NOTICES.md.
