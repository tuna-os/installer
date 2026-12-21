# Local `iced_winit` accessibility patch

This crate is copied from `iced/winit` in libcosmic commit `43a50cb`.
Accessibility changes are in `src/a11y.rs` and the `AccessibilityTree` path
in `src/lib.rs`; the rest is unchanged upstream code reformatted by rustfmt.

The native patch is passed with `--config native/cargo-patch.toml` rather than
being always enabled: the wasm build has separate fork pins for the same
libcosmic source, and an always-on patch would collide with them.

Known gap: `InitAdapter` still supplies an empty window title. That path is
the Wayland SCTK path, which Xvfb/X11 CI does not exercise.

To rebase, compare this directory with `iced/winit` at the new libcosmic pin,
then retain the `AccessibilityTree` control message and `a11y_nodes` update
path in `src/lib.rs` and the window-root `TreeUpdate` builder in `src/a11y.rs`.
