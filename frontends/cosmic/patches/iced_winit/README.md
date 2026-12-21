# Local `iced_winit` accessibility patch

This crate is copied from the `iced/` submodule of libcosmic commit
`43a50cb6f5af18fa6cbea535fb46460a3c5cd573`, the revision pinned in
`Cargo.lock`. The only functional change is to publish the widget tree from
the winit shell after each draw while accessibility is enabled. The native
Cargo config patches this package by path; the wasm build continues using its
separate fork pins.

To rebase, compare this directory with `iced/winit` at the new libcosmic pin,
then retain the `AccessibilityTree` control message and `a11y_nodes` update
path in `src/lib.rs` and the window-root `TreeUpdate` builder in `src/a11y.rs`.
