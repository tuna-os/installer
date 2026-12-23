# Local `iced_winit` accessibility patch

This crate is copied from `iced/winit` in libcosmic commit `43a50cb`.
Accessibility changes are in `src/a11y.rs`, `ControlSender::send_control` in
`src/clipboard.rs`, `Window::a11y_focus` in `src/window.rs`, and the
`AccessibilityTree` path, the focus checks, the call of `a11y::update` and
`init_adapter` in `src/lib.rs`;
the rest is unchanged upstream code reformatted by rustfmt.

AccessKit calls its handlers from its own thread, and the runner polls the
control channel with a no-op waker. The handlers therefore send through
`ControlSender::send_control`, which also wakes the event loop. Without that, a
screen reader started while the window is idle gets no tree until the next
input event.

After each draw the shell looks up the widget that has keyboard focus and sends
its node id with the tree. `build_tree_update` reports that node as the focus
when it is in the same update, and the window otherwise. A focus change always
causes a draw, so it is always published: `Action::Widget` (Tab) requests one,
and so does an input event after which the focus differs from
`Window::a11y_focus`.

`a11y::update` stands in for `UserInterface::update` for the events of a window.
It keeps a Click request from the widgets, because the libcosmic button acts on
a request for any node. It moves the focus to the target and sends Enter to it,
or drops the request when the target cannot take the focus. The tests are in
`../../src/a11y.rs`, where the libcosmic widgets are available. They reach the
function through `platform_specific::update_interface`, the only module of this
crate that libcosmic exports. A dev-dependency on this crate would change the
lockfile and break the lock update of the wasm build.

AccessKit starts the adapter when `org.a11y.Status.ScreenReaderEnabled` is true
on the session bus name `org.a11y.Bus`. The Flatpak manifest therefore needs
`--talk-name=org.a11y.Bus`; without it the adapter cannot see that a screen
reader is on, and the sandboxed app publishes no tree.

The native patch is passed with `--config native/cargo-patch.toml` rather than
being always enabled: the wasm build has separate fork pins for the same
libcosmic source, and an always-on patch would collide with them.

Known gaps:

- `InitAdapter` still supplies an empty window title. That path is the Wayland
  SCTK path, which Xvfb/X11 CI does not exercise.
- A widget without `a11y_nodes` is not in the tree, and is reported as the
  window when it has the focus. In the pinned libcosmic these are `text_input`
  (also as `secure_input`), `dropdown`, `radio`, `toggler` and the linear
  progress bar. The Flatpak permission does not close this gap. The frontend
  supplies their nodes with the wrappers `Field` and `Control` in
  `../../src/a11y.rs`. The show/hide button in `secure_input` is still not in
  the tree (#675).
- A widget can also have a node that says too little. The button of a
  `ListColumn` row has no name and no selected state; the wrapper `PickList`
  supplies them and keeps the id of the button, so a Click request reaches the
  row.
- The pinned `checkbox` advertises Click and Focus but takes no focus, so a
  Click request for it is dropped. The frontend wraps it with `Check`, which
  takes the focus and acts on Enter.
- A `Control` can be read but not operated (#675): the pinned `dropdown`,
  `radio` and `toggler` take no focus and handle no request of a screen reader.
  The node from `Control` therefore advertises no action.
- The shell passes a Focus request on as `Event::A11y` and moves no focus
  itself. The frontend does that: see `Message::FocusRequested` in
  `../../src/main.rs`.

To rebase, compare this directory with `iced/winit` at the new libcosmic pin,
then retain the `AccessibilityTree` control message and `a11y_nodes` update
path in `src/lib.rs`, the focus lookup and its redraw requests there, the
Click routing in `a11y::update` and its call there, the
window-root `TreeUpdate` builder in `src/a11y.rs`, and the wake-up in
`ControlSender::send_control`.
