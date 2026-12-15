# app windows: technical specification

How the windows capability of `app` works today: the mod windows, the main window with the manager and Settings, the menu and the main mod. It realises the requirements of
[FUNCTIONAL.md](FUNCTIONAL.md). Its sections keep their numbers in `app` (5, 5.1, 5.3, 5.4), so a `TECHNICAL n.m`
citation anywhere in `app` resolves without naming this file; [the index](../TECHNICAL.md) maps each
number to its capability.

## 5. Windows

Realises: F-APP-3, F-APP-8, F-APP-9, F-INST-5, APP-F-3, APP-F-4, APP-F-5, APP-F-6, APP-F-7, APP-F-8, APP-F-9, APP-F-10, APP-F-11, APP-F-20, APP-F-22, APP-F-23, APP-F-24, APP-F-62, APP-F-63, APP-F-65, APP-F-66, APP-F-67, APP-F-68, APP-F-69, APP-F-76, APP-F-78, APP-F-79

| Label | URL | Content |
|---|---|---|
| `main` | `tauri://localhost/index.html` | the manager (library, find, updates, details) and settings (identity, site, backup, agents, machines) |
| `consent` | `tauri://localhost/consent.html` | one request at a time |
| `mod-<local name>` | `InstalledMod.page` (`Served::page_url`) | one mod page |

The app creates every window in code (`app.windows` is empty).

### 5.1 Mod windows

`views::open_mod(app, local, page, title)`:

- If the label exists: `set_focus()` unless a consent request is open, then return (APP-F-7, APP-F-14).
- Else `WebviewWindowBuilder::new(app, "mod-<local>", WebviewUrl::External(page))` with:
  - `.title("<mod name> — <party or 'local'>")` (APP-F-6). Never register
    `on_document_title_changed`.
  - `.incognito(true)`: a new non-persistent store for each window
    (APP-F-10; the colos probe showed one store per webview on macOS).
  - `.data_directory(<home>/app/mod-webview-context)`: a separate context key, so tauri-runtime-wry's once-per-key Linux protocol registration does not consume main/consent's default key; mod storage stays ephemeral, though the unused bookkeeping context creates WebKit files there (NOTES S85).
  - `.on_navigation(|u| u.origin() == page.origin())`; record each refusal.
  - `.on_new_window(|_, _| NewWindowResponse::Deny)`; record it.
  - `.on_download(|_, _| false)`; record it.
  - `.disable_drag_drop_handler()`: the page gets plain HTML drag and drop;
    Tauri sends no file path.
  - `.inner_size(900.0, 680.0)`. Never `always_on_top`.
- `views::close_mod(app, local)` closes the window if it exists. Core calls
  it before `host.disable` and `host.remove` (APP-F-11). A removal of the
  files does not stop an open page (colos finding), so the close is needed.

A local name is a DNS label of 1 to 24 bytes (host 3.2), so `mod-<local>`
is a valid Tauri label.

### 5.3 Main window

`tauri://localhost/index.html`, 1000 × 720 (the first start fits without scrolling), title `watane`. One page with
It never shows mod content. The page has two areas, chosen by the hash `#mods` (default)
or `#settings`:

- **Mods** (the manager): the views Library, Find and Updates, and the
  details of one mod. They look as the human's design draws them (W37)
  (5.3.1 to 5.3.7). The window accepts dropped folders (APP-F-20): the
  `main` window keeps Tauri's drag-and-drop handler, and a drop event's
  paths go to `install_paths`.
- **Settings**: identity, site, backup and restore, agents (toolsets and
  tokens), own machines and the groups `ChatGPT` and `Claude Code`
  (19.1, 19.3), in the tokens of 5.3.1. Its header
  holds the title `Settings`, a link `Back to mods` (to `#mods`) and the
  mark. The design has no Settings board.

**The design** (W37) is `spec/design/manager/`: the boards `Main`
(Library and details), `Find`, `Updates`, `Empty` (first start) and
`Shell` (launch with a main mod, the menu), and the launch rule and design
rules in `canvas.json`. The boards are HTML mockups with sample data: read
them for layout, sizes, colours and words, never as code to copy. Where a
board and an APP-F rule or this section disagree, the rule wins and this
section says so ("rule wins"). The demo's findings are
`COMPARISON-2026-11-16.md` beside them. Design rules that hold in every
view: two levels (a list, then one mod); one primary action per view (per
card where a view is a list of cards);
a destructive action is never the default and never focused first; quiet
chrome, so that the consent view stands out.

#### 5.3.1 Tokens, type and themes

The app wears Drift, the house style of the mods the person makes (F-LOOK-1;
dev TECHNICAL 4.2). The source of truth for Drift's own tokens, fonts and
base rules is `dev/template/ui/drift.css`; `ui/style.css` starts with the
same three `@font-face` rules, then Drift's header comment, then declares
every Drift token with the same value on `:root` (light) and under
`@media (prefers-color-scheme: dark)` (dark); nothing else switches the
theme. The app copies, it does not invent other values: a test reads
`drift.css` and compares each token in both themes. The UX and
accessibility rules are the header comment of `drift.css` (one `pri`
button per view, never colour alone, text 4.5:1, control edges 3:1,
targets at least 32 px); this section does not repeat them.
`consent.html` loads the same sheet and follows the same theme; its
reserved look is in 5.2.

Tokens the app adds to Drift (the only ones; a view that needs a tint
uses these, never a literal colour):

| Token | Light | Dark | Use |
|---|---|---|---|
| `--accent-weak` | `#E8EBFD` | `#232A55` | Update badge, update notice, the icon tile of a first-start card; text on it is `--accent` |
| `--warn-bg` | `#FFF0DF` | `#35260F` | dependency warning, a new grant, a channel that could not be read; text `--warn` |
| `--danger-bg` | `#FDEBEA` | `#3B1B1D` | Problem badge, a withdrawal or compromise, `.blocked`, `#error`; text `--danger` |

Drift's names replace the earlier app names: `--panel` is `--surface`,
`--bad` is `--danger`, `--hover` and `--off-bg` are `--surface-2`, `--off`
is `--muted`. A test (`tests/it/contrast.rs`) holds the floors of
`dev/tests/it/drift.rs` on these tokens as `style.css` declares them, in
both themes, and the tints above: text 4.5:1, control edges and focus 3:1,
`--muted` on glass over each aurora colour 4.5:1.

- Fonts: Geist for text and Space Mono for labels, numbers, versions and
  the consent mark, as `--f-text` and `--f-mono` of Drift (system faces
  for other scripts). Both are bundled same-origin in `ui/fonts/`
  (byte-identical copies of the template's `Geist.woff2`,
  `SpaceMono-Regular.woff2`, `SpaceMono-Bold.woff2` and the two OFL
  texts) and loaded by `@font-face` with a relative `url("fonts/...")`.
  The CSP of section 14 stays `style-src 'self'`: no `@import`, no
  other-origin URL, no `https:`, `http:` or `//` in the sheet. Sizes:
  body 15 px; small 13 px; labels 12 px mono, weight 500, upper case,
  `.06em`, `--muted`; view title (`h1`) 32 px, weight 600; details name 22 px;
  tile name 15 px, weight 600.
- Ground: `html` is `--bg` with Drift's slow aurora behind everything
  (`body::before`, fixed, blurred). Under `prefers-reduced-motion: reduce`
  the aurora and every turning glyph (`.spin`) stop; the words carry the
  state either way.
- Glass: tiles, cards, find results, update cards, the details panel,
  toasts and start rows are glass: `--surface` at `--glass-a` over a
  `--blur` backdrop, a lit top edge (`--sheen`), a 1 px `--ring` and
  Drift's `--glow` (15%). The selected tile gets Drift's selected-card
  treatment: a gradient edge (`--grad-1` to `--grad-3`) and a halo, with
  `aria-pressed="true"`. Under `prefers-reduced-transparency: reduce`
  every glass surface is solid `--surface` with no `backdrop-filter`. Menus
  and panels that float (`#add-menu`, `#confirm-panel`, dialogs) are always
  solid. Under `forced-colors: active` edges stay as `CanvasText`.
- Shapes: cards, tiles and panels `--r` (12 px); buttons, fields, tabs and
  chips `--r-sm` (8 px); pills, badges and switch tracks `--r-pill`.
- Buttons: `.btn` (`--surface`, a ring), `.btn.primary` (`--accent`,
  `--accent-ink`), `.btn.danger` (text `--danger`), `.btn.quiet` (no fill
  until hover, then `--surface-2`). Every button, tab, pill, field,
  switch, `summary` and label holding or preceding a checkbox or radio is
  at least 32 px high (buttons, tabs and fields 36). Focus: a
  2 px `--accent` outline, offset 2 px, on every control
  (`:focus-visible`). A press scales to .96; hover changes colour only.
- Switches (`.sw`, `role="switch"`, `aria-checked`): a 36 by 22 px track
  and thumb drawn by the sheet and the word `On` or `Off` in Space Mono
  beside it, so the state is never colour alone.
- **Monogram**: a square with the first letter of the mod's name in upper
  case, white, weight 600, on one of eight colours `#475569`, `#3355D6`,
  `#0F766E`, `#7C3AED`, `#C2410C`, `#B45309`, `#0E7490`, `#9F1239`,
  chosen by the sum of the UTF-16 code units of the slug, modulo 8, so a
  mod keeps its colour in every view and home. As classes `.mono-0` to
  `.mono-7` in `style.css` (the CSP has no `'unsafe-inline'` for style
  attributes). Each keeps white at 4.5:1 (checked). Sizes: tile 44 px (radius
  12), details 56 px (radius 15), find result 48 px, update card 44 px, list
  row 28 px, chip 24 px. A monogram is `aria-hidden`; the name is always
  beside it in text.
- **Mark** (rule wins): the boards draw the consent mark as three coloured
  shapes; the mark is the two words of 6.4, because the consent view must
  show the same mark. In the header it is the two words in Space Mono
  bold in a 1 px `--line-strong` box with radius 8, `aria-label` `Consent mark of this home` and the
  `title` `Your consent mark. The consent view always shows it; a page
  that asks for consent without it is not watane.`

#### 5.3.2 Header

One row, 14 px × 24 px padding, a `--line` border below, wrapping on a
narrow window: the title `Mods` with the four-squares glyph of the boards
(16 px, weight 700); the tabs `Library` (`#mods`), `Find` (`#find`) and
`Updates` (`#updates`, with `#updates-count`: the number of shown "Needs
you" cards, an accent pill, hidden at 0); a spacer; the view's own
controls (below); the mark. A tab is 36 px with radius 8; the current one
has `aria-current="page"`, `--surface` and a 1 px `--line-strong` ring. The link row
`Mods | Settings` above the tabs is gone: Settings is reached by
`Settings…` in the menu (5.4), as on the Shell board. `#error` sits under
the header as a `--danger-bg` band, hidden when empty.

View controls: Library: the filter `#library-filter` (240 px, a search
glyph, placeholder `Filter your mods`) and `Install a mod` (primary, plus
glyph). Find: `Install from a link` (link glyph). Updates: `Checked <ago>`
(`#checked-at`, from `Status.checkedAt`) and `Check now`
(`#refresh-channels`, `channels_refresh`). While the refresh runs (from
the click until `channels_refresh` returns), the button reads `Checking…`,
is disabled and its glyph turns, and `#checked-at` (`role="status"`)
reads `Reading <n> channels…` (`1 channel`; with no followed channel,
`Checking…`); then `Checked just now`.

**Dropping** (APP-F-79): while files are dragged over the main window,
`#drop-target` covers the whole viewport with `--bg` at 85 % (solid `--bg`
under reduced transparency), a 2 px dashed `--accent` ring 10 px in, radius
`--r-lg`, and centred on an opaque `--surface` card a 56 px accent icon with a
down arrow, `Drop to install` (20 px, 700) and `watane reads the mod in
this folder and asks before it gets anything.` Tauri's drag-drop
handler stays in Rust (5.3): on `Enter` it evaluates
`document.body.classList.add('dropping')` in `main`, on `Leave` and
`Drop` `remove('dropping')`; constant scripts only, no path reaches the
page this way. Settings shows no drop target.

`Install a mod` and `Install from a link` open one popover `#add-menu` under
the button: a link field `#install-link` (placeholder `Paste the link`)
with `Continue` (`#install-from-link`, primary, `install_link`), and
`Choose a folder` (`#install`, `install_folders`) with the line `Or drop
mod folders on this window.` Escape or a click outside closes it. In
Find the popover opens with the link field focused.

#### 5.3.3 Library

`<h1>Library</h1>`, then the count (`6 mods`, `1 mod`) in `--muted`, a
spacer, and the pills `All`, `Published`, `Local` (`button.pill` with
`data-source` `""`, `published`, `local` and `aria-pressed`; the chosen
one is `--ink` on `--bg`). They replace `#library-source`. The filter of
APP-F-68 combines the words of `#library-filter` with the pill.

`#launcher` is a grid, `repeat(auto-fill, minmax(196px, 1fr))`, gap 14 px,
of one tile per shown mod, in the order of APP-F-68: the main mod, then
Problem, then Update, then the rest by name (`localeCompare`, case
ignored): a `button.tile` with
`data-tile="<local>"` and `aria-pressed` (selected), min height 150 px,
padding 18, holding the monogram, the name and `<publisher name, else
fingerprint, or local> · <version>`; for the main mod, under that,
`span.main-mark`: a play glyph and `Opens at start` (12 px, 600,
`--accent`). At the top right one badge, the first that applies:

| Badge | Class | When |
|---|---|---|
| `Off` | `b-off` | not `enabled`; the monogram is dimmed to .45 |
| `Problem` | `b-problem` | `error` is set, or `notice` is a withdrawal, a compromised channel, a failed update or a channel that could not be read (9.5) |
| `Update` | `b-update` | `offer` is set |

The main mark is not a badge, so a main mod with a badge shows both.

The selected tile has Drift's selected-card edge (a gradient border) and a 3 px
halo of `--grad-2` at 18%. Clicking a tile selects it; arrow keys move between tiles. On
opening, and when the selected mod disappears, the first shown tile is
selected. When the filter hides every mod, `#no-matches` reads `No mod
matches. Look in Find` (the link goes to `#find`), and the panel is empty.

**First start** (the Empty board): when no mod is installed, the
Library shows `#first-start` instead of the count, pills, grid and panel,
and the header hides the filter, `Install a mod` and the Updates tab:
the four-squares picture, `<h1>Install your first mod</h1>`, `watane is
empty until you install mods. Each one asks before it gets anything.`, and
three cards in a grid of `minmax(260px, 1fr)` (h1 32 px, the line under
it 16 px; in this view buttons and fields are 40 px with radius 8, as the
Empty board draws them), each with a 40 px accent
icon, a heading, a line, and its control:

| Card | Line | Control |
|---|---|---|
| `From a link` | `Someone sent you a link to a mod or to their channel.` | `#first-link` (`Paste the link`) and `Continue` (`#first-link-go`, primary): `install_link` |
| `From an index` | `An index is someone's list of mods. watane adds none by itself; add one you trust.` | `Add an index`: opens Find with `#index-link` focused |
| `From a folder` (dashed border) | `A mod you or your agent made on this device. Drop the folder here.` | `Choose a folder` (`#first-folder`): `install_folders` |

The window keeps its drop handler in this view. The Updates tab comes back
once a mod is installed or any Updates list is not empty.

**After an install** (APP-F-78, the Installed board): when
`install_link`, `install_folders`, `install_paths` or `install_release`,
called from this window, returns with a mod that is new, the view
switches to Library, clears the filter, selects that mod, and shows
`#installed-note` (`role="status"`) above the grid: a `.toast` (glass,
a 1 px `--ring`, radius 12, Drift's glow) with a `--ok` check glyph,
`<name> is installed.` (600) and, in `--muted`, ` It adds to <A>.` or
` It adds to <A> and <B>.` when it has `Adds to` connections; at the right
a `.btn.quiet` `✕` with `aria-label` `Dismiss`. It has no Open button: the
details beside it hold the one primary. The note goes on `✕`, on selecting
another tile, and on the next install. Of several new mods, the first is
selected and the note names them all (`Book club and Notes are
installed.`, `Book club, Notes and Stats are installed.`) and has no
`It adds to` line (it would read as the selected mod's). Installs by a local program or a managing mod change
nothing in the view (only the grid).
For `install_release` and `install_link`, read `result?.followed || []`:
for each party label, append `watane now follows <label>, so its updates
reach you.` in the note. In Find, a verified installable result with a
channel link says that installing may follow the publisher’s channel
for updates. Reading the result and showing its plan follow nothing.
After installation succeeds, follow any linked channel through
`follow_derived` (9.4). Denying a Find install follows nothing. An absent
or empty array leaves the note unchanged.

#### 5.3.4 Details

`aside#mod-details` beside the grid (380 to 460 px wide, `--surface` glass, a
`--line` border on its left, padding 28 × 24; below 940 px of window
width it wraps under the grid). It holds one `section.mod-details` with
`data-local="<local>"` per installed mod, every one but the selected one
`hidden`, so a mod's controls are always at `[data-local=<local>]`.
Rule wins over the old layout: there is no `<details>` disclosure per
entry; the panel is the details. In order:

1. Head: the 56 px monogram; the name in `h2`; `Version <version>` in a
   sibling with class `version` (9.5); no badge (as the Main board: the
   tile carries it and the notice band says why); then
   either a `--ok` shield, the publisher's profile name (weight 500) and
   `(<fingerprint>) · signature verified`, or a `local` badge and `made on
   this device`.
2. The summary in `--muted`.
3. The notice band, when there is a notice, an error, an offer or a
   `Turned off by …` line (17): `--danger-bg`/`--danger` for a Problem,
   `--accent-weak`/`--accent` otherwise, radius 12, with its text and, at
   the right, the offer button (9.5: `release_install`; in this band
   labelled `Install <v>…` when the offer asks for new grants, else
   `Install <v>`: the band text names the grants, so the offer as a whole
   still names them, APP-F-39; Updates and 9.5 keep `offerLabel`), sized
   to its label, wrapping under the text
   only when the panel is too narrow. For an offer without a notice or
   error the text names the version and what it asks for, from `offer`'s
   version and the `short` words of `offerGrants` (first letter lower case,
   joined by `, ` and ` and `): `Version 0.4.0 asks to send data to openlibrary.org and receive
   from it; requests can carry your data there.`, or `Version <v> is available.` when it asks for
   nothing new (as the Main board).
4. The actions: `Open` (`button.open`, primary, the row's widest; only
   when enabled with a page), `Disable` or `Enable` (`button.disable`,
   `button.enable`), and `Remove` (`button.remove`, `.btn.danger.quiet`,
   last, pushed to the right end).
   Then, only for a mod with a page, the start row `div.start-row`
   (1 px `--line` border, radius 12, padding 12 × 14): `Opens at start`
   (`#start-label-<local>`, 14 px, 600), a hint in 13 px `--muted`, and a
   switch `button.sw.main-set` (`role="switch"`, `aria-checked`,
   `aria-labelledby` the label) that calls `main_set` with the local name,
   or with `null` when it is on. The hint: when it is the main mod `watane
   opens it when it starts, in place of the manager.`; when another mod is
   `Turn on to open it at start, in place of <that name>.`; else `Turn on
   to open it at start, in place of the manager.`
5. The confirmation, inline in place of the action buttons (the start row
   stays, as the Main board draws it; rule wins over the
   old modal dialogs; APP-F-24 and APP-F-67 still hold):
   `div#confirm-panel[role=group]` on solid `--surface`, radius 12, with the title
   `Disable <name>?` or `Remove <name>?`; when there is anything to say,
   `#dependency-warning` in `--warn` on `--warn-bg` with the warning
   glyph and one line each, in this order (APP-F-67): `These mods use it:
   <names>.` (enabled callers), `These mods extend it: <names>.` (enabled
   subscribers), and for the main mod `Until you enable it, the manager
   opens at start.` (disable) or `No mod will open at start.` (remove);
   names are mod names, joined by `, `, the local names in `data-locals`;
   for a removal the radios `Keep its data` (`#keep-data`, checked) and
   `Delete its data` (`#delete-data`) under `Its data on this device`;
   then `Cancel` (`#confirm-cancel`, focused when the panel opens; Escape
   too) and `Disable`, `Remove` or, with `#delete-data` checked, `Remove
   and delete data` (`#confirm-continue`, danger). Disabling a mod that no
   enabled mod uses or extends and that is not the main mod asks nothing,
   as before; Remove always opens the panel. The ids
   `#dependency-dialog`, `#dependency-cancel`, `#dependency-continue` and
   `#remove-dialog` are gone.
6. `What it may do` (label): one row per grant, `[data-key=<key>]`: a
   32 px glyph box (`▤` storage, `◎` network, `→` call, `⇄` subscribe,
   `⚙` manage), `GrantLine.short` (section 4) with `GrantLine.text` as its
   `title`, in `--muted` when not granted, and a switch: `button.sw` with
   `role="switch"`, `aria-checked`, `aria-label` the short text, and class
   `withdraw` when granted, `give` when not; a click calls `grant_withdraw`
   or `grant_give` at once (APP-F-23). P16: a picked-folder row with a bound root adds `div[data-folder-path]` containing the resolved path, including when withdrawn, with the label `Folder on this device`; the path is selectable text and there is no new file-manager command. With no bound or kept root it shows `Watane will make a new empty folder when you allow access.` A kept root whose grant was withheld on reinstall is still displayed with its path and delete-data words. The remove panel adds `Delete its data also deletes the files in this mod’s Watane folder.` under `#delete-data` when a bound root exists. Under the rows: `A change here takes
   effect now. Withdrawing stops new access; what a mod already read stays with it. A mod that asks for more goes through the consent view.`
7. `Connections` (label), from `ModView.links` as below: one row per
   non-empty group, `[data-rel=uses|adds-to|used-by|extended-by]`, with
   the label `Uses`, `Adds to`, `Used by`, `Extended by` and under it the
   hint `it needs them`, `it puts things in them`, `they need it`, `they
   put things in it`; then
   one `button.chip[data-target=<local>]` per mod: its 24 px monogram and
   its name. A chip selects that mod and moves the focus to its `h2`.
   With no group: `Works on its own: it uses no mod and no mod uses it.`
   The section has class `connections`.
8. `Made from this` (APP-F-42; rule wins, the board has none):
   the derived list of 9.7, class `derived`, when not empty.
9. `details.technical` with the summary `Technical details`: a two-column
   `dl`: `Made from` (`derivedFromLabel`, else `its own source`; the
   publisher's claim, APP-F-42), `Page origin` (or `none`), `Package`
   (the package id), `Release` (the ReleaseRef, published only) and
   `Publisher key` (the fingerprint, or `none (local)`); values in a
   monospace 12 px, breaking anywhere.

Connections come from `ModView.links` (section 7): `Uses` is the
providers of the mod's `call` links, `Adds to` of its `subscribe` links,
`Used by` and `Extended by` the inverse over all installed mods; only links
whose grant is granted count. Host's `LinkView` has no grant flag: Core
matches its kind and interface against `InstalledMod.grants`, and omits
unbound links. The page derives connections and links to the other mod's
details; no command is added.

#### 5.3.5 Find

The view is a column of at most 920 px, centred, padding 36 × 24, gap 22:

1. One search box `#search-text`, 52 px high, radius 12, 16 px text, a
   20 px search glyph, placeholder `Search by words, publisher or
   interface`; Enter or `#search` (a `Search` button at its right end)
   searches. The page reads the words: one that parses as an interface
   name (`<ns>:<pkg>/<iface>`, optionally `@<version>`) becomes
   `interface`; one that equals, ignoring case, the profile name or the
   fingerprint of a party in `indexes_list` or `channels_list` becomes
   `publisher` (its key); the rest is `text`. At most one of each; a
   second stays a word. When one was taken, a line under the box says so:
   `By Ivy` and/or `Offering <interface>`. `#search-publisher` and
   `#search-interface` are gone; the command `search` is unchanged.
2. `Searching` (label) and one chip `.ix[data-channel=<key>]` per chosen
   index (32 px, pill): a dot (`--ok`, or `--danger` when failed or
   compromised), `<name, else fingerprint> · <n> mods` (`1 mod`), or
   `· could not be read` or `· compromised`, and a `×` button
   `button.drop-index` with `aria-label` `Stop using <name> as index`
   (rule wins, APP-F-38: the board has no drop). The own index is the
   chip `You · <n> mods` when APP-F-38 shows it. Then `Add an index`
   (pill button) which shows `#index-link` with `Add` (`#add-index`).
   Under the chips, each failed read in full (`Could not read <index>:
   <cause>`, APP-F-37) and the skipped rows (APP-S-29), in `--muted`.
   `#no-index` stays as the hint when no index is chosen.
3. The count: `<n> mods found`, `1 mod found`, or `No mods found`
   (APP-F-43).
4. `#results`: one `article.result` card per hit (radius 12, padding 18):
   the 48 px monogram (opacity .5 when compromised); the name (16 px,
   weight 600), the version, and a tag: `You have <version>` (accent)
   when another version of it is installed, `Compromised` (bad); the
   summary; a line with the shield, the publisher's name, `(fingerprint)`
   and `signature verified` or `channel compromised`, then the listing
   words of APP-F-43 and the read mark of APP-F-44 (`read <ago>`, or
   `not read since <ago>`); and at the right `Install…` (primary,
   `button.install-release`), `Installed` (a link that selects it in
   Library; also when another version is installed, beside the `You have`
   tag, as the Find board draws it: updates go through Updates), or for a compromised result no button and, under the line,
   `.blocked` in 13 px `--danger` on `--danger-bg`, radius 8: `Can't install:
   <publisher>'s channel no longer matches what it said before, so watane
   can't trust it. Ask <publisher> for the link to a new channel.`
   (APP-F-44; the fingerprint stands in for a missing name). The board's
   line `Adds commands to <main>, which you use as your main mod` is not
   built: `ModView` does not carry the main mod's interfaces (later).
5. `Install opens the plan in the consent view. Nothing installs from
   here.` in 13 px `--muted`.
6. Rule wins (APP-F-65: followed channels are in Find; the board has
   none): `Channels you follow` (label) with `#follow-link` and
   `#follow-channel`, and `#channels` with the rows and controls of 9.3
   and 9.6 (`Unfollow`, `Use as index`, `Include in my index`, `List in
   my index`, `End a listing`), as cards in the same style.
   While `channel_follow` or `index_choose` from `#add-index` runs, its
   button is disabled with `aria-busy="true"` and reads `Following…` or
   `Adding…`. On success or error, restore its old text and enable it.

`#refresh-find` is gone: `Check now` in Updates refreshes, and Find runs
its last search again after each refresh.

#### 5.3.6 Updates

A column of at most 860 px, centred, `<h1>Updates</h1>`, then three
sections with a label each, in the order of APP-F-69:

1. `Needs you` (`#update-offers`): one `.card[data-local]` per offer of
   `updateOffers` (radius 12, padding 16 × 18, wrapping):
   - a new grant: the 44 px monogram; `<name>` and `<installed> →
     <offer version>` in `--muted`; `Asks for something new:` and one chip
     per `offerGrants` line (glyph and `short`, `--warn` on `--warn-bg`);
     under them, 12 px `--muted`, `Not now keeps <installed> and hides
     this until the offer changes or watane restarts.`; `Not now`
     (`button.not-now`) and `Review…` (primary, the offer button of 9.5:
     `release_install`, which opens the consent view);
   - a withdrawal: a `--danger` border; `<name> <version>`; the notice in
     `--danger`; in `--muted`, `<A> uses it.` / `<A> and <B> use it.` when
     `dependents` is not empty, and `<version> is the newest version that
     is not withdrawn` followed by ` and asks for nothing new.` when
     `offerGrants` is empty, else `.`; the offer button (`Install
     <version>`, `offerLabel`) when there is an offer;
   - a compromised channel: a `--danger` border and the notice; no button.
   `Not now` hides that card until its offer changes or the page reloads
   (page memory only; nothing is stored) and lowers `#updates-count`; the
   tile keeps its badge. With no card: `Nothing needs you.`
2. `Channels` (`#update-channels`): one card per failed channel: the
   warning glyph on `--warn-bg`; `Couldn't read <name>'s channel`
   (`Couldn't read channel <fingerprint>` without a name); in `--muted`
   one line: `<A> comes from it, so its updates wait.` / `<A> and <B> come
   from it, so their updates wait.` for installed mods of that publisher,
   then `watane tries again at the next check.`, then `Last read <ago>.`
   when `ChannelRow.readAt` is set; under it, 12 px `--muted`, `Cause:
   <cause>` with the whole cause (APP-F-37); `Try again`
   (`channels_refresh`). When the cause names a refused local address,
   the card adds `Open or paste the publisher's link again to use its
   current address.` If the channel is also compromised, the card
   says the channel is compromised, gives the same reason and advice as
   Find (APP-F-44), and shows the full failure as `Last read failed:
   <cause>`. That card has no `Try again` button. Hidden when empty.
3. `Updated by itself` (`#update-done`): `These asked for nothing new, so
   they installed without a question.`, then one row per `updates_done`
   entry, newest first: the 28 px monogram, the name, `<from> → <to>`, and
   at the right `today, 08:12`, `yesterday`, or the date. With none:
   `None since the app started.`

`<ago>` is `just now` (under a minute), `<n> min ago`, `<n> h ago`,
`<n> days ago` (`1 day ago`); `ui/words.js` owns it (`ago(ms, now)`) and
the `when(ms, now)` of the list.

#### 5.3.7 Ids and tests

Every id of the old page that this section does not remove keeps its
meaning (the Settings and machines ids above included). Removed or
renamed: `#library-source` (pills), `#search-publisher`,
`#search-interface`, `#refresh-find` (to `#refresh-channels` in Updates),
`#dependency-dialog`, `#dependency-cancel`, `#dependency-continue`,
`#remove-dialog` (to `#confirm-panel`, `#confirm-cancel`,
`#confirm-continue`). Window tests that used them, or opened a mod's
`<details>`, change their selectors only, never what they assert (section
11, W37 rows).

Settings groups controls into `identity`, `site`, `backup` and `agents`,
retaining the established input and button ids. `#machines` sits
only under Settings. Its controls retain `#machines-on`, `#pair-full`,
`#pair-light`, read-only `#pair-code`, `#join-code`, `#join-replace`, and
`#join`. Additional ids are `#net-on-text`, `#machine-info`, `#pair-copy`,
`#pair-expiry`, `#join-replace-label`, `#joining`, `#join-question`,
`#join-cancel`, `#join-confirm`, `#machine-list`, `#machines-expiry`,
`#save-expiry`, `#relay-url`, `#relay-add`, `#relay-list`, `#dht-on`,
`#machine-problems`, `#machine-remove-question`, `#machine-remove-cancel`,
and `#machine-remove-confirm`. Replica controls are hidden in
`#identity-controls`; restored-head choices are in `#own-hints`.
The manager tabs use `#mods` (Library), `#find`, and `#updates`;
`#settings` selects Settings and immediately refreshes status, machines and
restore hints, including when the native window is hidden. Navigation does
not depend on the polling timer. The library polls every 2 s while
visible, every 10 s while hidden; focus and `visibilitychange` refresh
at once. If startup fails, the manager hides the install menu and presents
the startup cause in the library, prefixed by `The local API is not
running.` A busy port keeps the original restart options in the cause.
The library filter matches every entered word
against the name and publisher and can select published or local mods
(5.3.3). A dependency warning is the inline panel of 5.3.4 item 5, before
disabling or removing; Cancel is focused and Escape cancels.

### 5.4 Menu and the main mod

`<home>/app/main` holds the local name of the main mod and a newline, or
is absent. Read it in startup step 6.3; a name that is not installed is
treated as absent and the file deleted.

- First window: when `main` names an enabled mod with a page,
  `views::open_mod` for it (5.1) and no main window; otherwise the main
  window (APP-F-62).
- After each install, however it was asked for: when `main` is absent
  and a mod that the install added new has `Mod::main()` true (pkg 4.2),
  write its local name; of several, the first in install order
  (APP-F-63). One place applies this (W37): `HostConfirm::installed`
  (host 12.1, `Confirm::installed`) with `Installed.new`, for every
  requester: the app's own commands (`install_folders`, `install_paths`,
  `install_link`, `release_install`, `install_release`, the refresh
  loop's updates), a local program over `POST /api/install` (for example
  `watane-dev install`), and a managing mod's request (17). It runs on the
  host's thread, so it only writes the file (or spawns that write) and
  never blocks. An update
  (`Installed.updated`) never makes a mod main, so an unset main stays
  unset across updates.
- The consent view says it: for an install plan, a `PlanMod` that is new,
  has `Mod::main()` true, and would become main by the rule above (no main
  set and the first such mod of the plan) says that it becomes the start
  window: watane opens it at start instead of the manager. Its words are
  in `words.rs`; it shows for every requester, `LocalApi` and `Mod`
  included, since the rule above holds for them too. The line describes the plan
  as asked; if another install sets main first, the rule above decides.
- `mod_remove` deletes the file when it names the removed mod.
- The menu (`tauri::menu`): the app submenu holds `About watane`, a
  separator, `Mods…` (`CmdOrCtrl+Shift+M`), `Settings…` (`CmdOrCtrl+,`),
  a separator and `Quit watane` (`CmdOrCtrl+Q`), as the Shell board
  draws it. `Mods…` and `Settings…` show and focus `main` (creating it
  when closed) with the hash `#mods` or `#settings`. No mod window reaches
  the menu: menu events are handled in Rust only.
- W37: after the app submenu, an `Edit` submenu of Tauri's predefined
  items (`Undo`, `Redo`, separator, `Cut`, `Copy`, `Paste`, `Select All`)
  and a `Window` submenu (`Minimize`, `Close Window`), so that the usual
  keys work in every field and page on macOS. Supply these labels explicitly
  rather than inheriting GTK's mnemonic-marked defaults. The board's `File` and
  `View` have no items in any design or rule, so there are none (an empty
  menu would be noise). Predefined items act natively and send no menu
  event; they give no page a new reach.
- Mod window title (rule wins): the Shell board writes `Desk — Alice`;
  the title stays `<mod name> — <party label or local>` (5.1, APP-F-6).

## Not designed yet

None: every requirement of FUNCTIONAL has a design above.
