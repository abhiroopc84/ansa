# Getting started

Five minutes from installer to a launcher you can actually use.

If you have not installed it yet, start with
[docs/INSTALLATION.md](INSTALLATION.md). This page assumes Ansa is installed and
you are looking at it for the first time.

## 1. Open it

When you open Ansa from the installer, choose **Start setup**. Keep `Ctrl+Space`,
pick another shortcut, or select **Record your own…**. Press a combination and
then `Enter` to save it. `Esc` cancels recording. If a shortcut is taken, the
previous one stays active.

Choose **Finish** to search, or try opening the suggested app first. You can
run `Start Setup` from the launcher later to change the shortcut.

![First-run setup](alpha/screenshots/setup/setup-welcome.png)

## 2. Find something you already use

Type `ter` or `note`. Results appear immediately, ranked locally: applications
whose titles match earlier tiers (exact, then prefix, then token, then fuzzy)
rank above weaker matches, and each result says what it is — `Application`,
`Command`, `Snippet`, `Script`, `Clipboard` or `Window`.

`↑`/`↓` move the selection, `Enter` runs it. If the application is already
running, Ansa tries to switch to its window and only reports a switch when it
observed one.

**Try the ranking the way you type.** First names, part of a word, a word from
the middle of the name. A fuzzy match never beats a prefix match.

## 3. Do arithmetic without leaving

Type `=2+2` and press `Enter`. The result is copied to the clipboard; Ansa does
not inject it into another application.

```
=15% of 240          → 36
=10 km to mi         → 6.21371192237 mi
=2^10                → 1024
=0.1 + 0.2           → 0.3
```

The leading `=` is what makes it arithmetic, so searching for `7-Zip` still
searches. Currencies, dates and time zones are deliberately unsupported — they
would need a network or a database that goes stale.

## 4. Look at the action panel

Select any result and press `Ctrl+K`. The panel is the second half of the
product: favourite it, give it an alias, reorder it, or see what the primary
action actually does. Type in the panel to filter it; `Tab` moves to the footer
control without trapping you; `Escape` backs out one layer.

`Alt+Home` / `Alt+End` jump to the first and last result. `Ctrl+N` / `Ctrl+P` do
the same as the arrow keys.

## 5. Use the home screen

Clear the query. Instead of an empty box you get:

- **Active runs** — what Ansa started or switched to recently;
- **Favourites** — in the order you put them there;
- **Suggestions** — learned from your own launches, locally;
- **Commands** — a short first-use set so the list is never empty.

`Ctrl+Shift+H` toggles the home list. In compact mode you get the search field
and your favourites strip; typing expands the window automatically.

## 6. Add something of your own

Type `snippets`, then use the create action to store a paragraph you keep
retyping. Type `scripts` for a command you keep looking up — a script is a local
command line, shown to you before it runs and executed with your privileges.

Type `clipboard` for history. It records while Ansa runs, can be paused, and has
a private mode; captured items are sealed with Windows DPAPI before they reach
disk. Select an item and press `Enter` to copy it, then paste normally.

Type `windows` to move, resize, focus or close another window without hunting for
its title bar.

## 7. Make it yours

Type `Settings`. The **Integration status** page has:

- **Compact / Expanded** window mode;
- the favourites strip in compact mode;
- which home sections appear (favourites, suggestions, commands, active runs);
- automatic expansion when you start typing or open a panel;
- whether Ansa learns from your launches;
- how long the root list is remembered before resetting;
- clear learned data, and remove favourites whose target no longer exists.

`Ctrl+Shift+T` switches light/dark. `Ctrl+Shift+G` toggles the glass backdrop;
if the compositor cannot provide it, Ansa says **Glass: Unavailable** and stays
opaque rather than showing fake transparency.

Type `About Ansa` for the version, license, repository, documentation, issue
tracker and privacy links.

## 8. Know where your data is

`%LOCALAPPDATA%\Ansa\alpha`. Settings, favourites, quicklinks, snippets, scripts
and sealed clipboard history. Uninstalling Ansa does not delete it.

There is no account, no telemetry and no background network activity; the only
outbound request is a link preview. See [PRIVACY.md](../PRIVACY.md).

## Where to go next

| Question | Page |
|---|---|
| Every shortcut and surface | [USER_GUIDE.md](USER_GUIDE.md) |
| "Why does it do that?" | [FAQ.md](FAQ.md) |
| Something is broken | [TROUBLESHOOTING.md](TROUBLESHOOTING.md) |
| What is not implemented | [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) |
| How it is built | [ARCHITECTURE.md](ARCHITECTURE.md) |
| I want to change it | [DEVELOPMENT.md](DEVELOPMENT.md) |
