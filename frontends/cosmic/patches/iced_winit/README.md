# Local `iced_winit` accessibility patch

This crate is copied from `iced/winit` in libcosmic commit `43a50cb`.
Accessibility changes are in `src/a11y.rs`, `ControlSender::send_control` in
`src/clipboard.rs`, and the `AccessibilityTree` path and `init_adapter` in
`src/lib.rs`; the rest is unchanged upstream code reformatted by rustfmt.

AccessKit calls its handlers from its own thread, and the runner polls the
control channel with a no-op waker. The handlers therefore send through
`ControlSender::send_control`, which also wakes the event loop. Without that, a
screen reader started while the window is idle gets no tree until the next
input event.

The native patch is passed with `--config native/cargo-patch.toml` rather than
being always enabled: the wasm build has separate fork pins for the same
libcosmic source, and an always-on patch would collide with them.

Known gaps:

- `InitAdapter` still supplies an empty window title. That path is the Wayland
  SCTK path, which Xvfb/X11 CI does not exercise.
- `build_tree_update` always reports the window as the focused node. AT-SPI
  does not learn which widget has keyboard focus, so a screen reader gets no
  focus change when the user presses Tab. This needs a follow-up.

To rebase, compare this directory with `iced/winit` at the new libcosmic pin,
then retain the `AccessibilityTree` control message and `a11y_nodes` update
path in `src/lib.rs`, the window-root `TreeUpdate` builder in `src/a11y.rs`,
and the wake-up in `ControlSender::send_control`.
