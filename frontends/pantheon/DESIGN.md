# Pantheon frontend: design

GTK4 + Granite 7 (Python/PyGObject) frontend for elementary OS Pantheon.
The flow and the contracts are the same as the other frontends
([shared/](../../shared/README.md)); this file says how the screens look.
The rules come from the published
[pantheon-gui-spec](https://github.com/tuna-os) notes that this tree was
built against: `skills/native-ness`, `skills/header-bar-menus`,
`skills/dialogs-feedback`, `skills/empty-state`, `tokens/spacing.md` and
`components/`.

## Direction

The system draws the installer. It follows the Pantheon stylesheet, the
system accent colour and the dark style through `Granite.init()`, selects
the stylesheet when the system theme is not elementary's (`ui.select_stylesheet`), and does
not ship a theme, a hex colour or any artwork of its own. A product's
artwork comes from the branding contract (`assets`), never from this tree.
There is no signature element: the HIG says an app that does one thing
well needs no decoration, and an installer that looks like Files, Calendar
and Terminal next to it is the goal.

## Widgets

| Place | Widget | Why |
|---|---|---|
| Window top | `Gtk.HeaderBar` with `default-decoration`, title only | `skills/header-bar-menus`; no hamburger, no menu: the installer has no settings to reach |
| Page and section titles | `Granite.HeaderLabel` (`ui.header_label`) | `components/header-label.md`; replaces hand-styled labels |
| Welcome, done, failed, cancelled | `Granite.Placeholder` (`ui.placeholder`) | HIG `welcome-screen`; `components/placeholder.md` |
| Gate, cancel and confirm questions | `Granite.MessageDialog` (`ui.message_dialog`) | no window title, primary and secondary text, verb buttons, the destructive one never the default |
| Recovery-key QR | `Granite.Dialog` | custom content, buttons at the end |
| Back and Next | a bottom row: Back at the start, Next (`suggested-action`) at the end | the wizard idiom of the elementary installer; 6 px between the buttons |

## Spacing

12 px from the window edge and between sections, 6 px between related
controls (`tokens/spacing.md`; Pantheon is not an 8 px grid). `ui.py` holds
`SPACING_ITEM`, `SPACING_SECTION` and `MARGIN`; a page uses them and never a
literal.

## Type and colour

System font. `title-2` for page titles, the default for body, `dim-label`
for helper text, `monospace` for device names, image references and the log.
Colour comes from the style classes (`suggested-action`,
`destructive-action`, `error`, `warning`), so the accent and the dark style
follow the system and a high-contrast theme still works.

## Copy

Title Case for buttons and titles, sentence case for labels and tooltips, a
real `…` where more input follows, and no "OK" (a verb). Each rebrandable
line is a branding copy key (`shared/branding/copy-defaults.json`).

## Layout

800 x 600 default, resizable; everything is reachable at 600 x 400, the
size Terminal sets as its minimum. Back is hidden where it means nothing: on
the welcome page, during the install and on the done page. The progress
page shows a `Gtk.ProgressBar`, the step line and a visible log; the Back
and Next row is hidden there, and the done page has its own buttons.

## Not for AppCenter

This frontend is not intended for AppCenter. It ships through the repository's
own Flatpak and OCI channel ([docs/RELEASE.md](../../docs/RELEASE.md)).
