# Vendored crates

Two iced crates are copied from crates.io and patched through
`[patch.crates-io]` in `Cargo.toml`. Each change is in marked blocks. Remove
a crate and its patch entry once iced offers the same thing.

Both crates are MIT. The crates as published carry no licence file, so each
folder here has the `LICENSE` of iced 0.14.0, the release they belong to,
copied from that crate as published.

`iced_graphics/fonts/FiraSans-Regular.ttf` is Fira Sans 4.203. The font's own
name table gives its terms: "Digitized data copyright 2012-2016, The Mozilla
Foundation and Telefonica S.A.", "Licensed under the Open Font License,
version 1.1 or later", <http://scripts.sil.org/OFL>.

## iced_winit 0.14.1 (MIT): quiet launch on macOS

In `src/lib.rs`, in `run`, where the event loop is built:

```rust
#[cfg(target_os = "macos")]
if std::env::var_os("KRANG_QUIET").is_some_and(|value| value == "1") {
    use winit::platform::macos::EventLoopBuilderExtMacOS;

    let _ = builder.with_activate_ignoring_other_apps(false);
}
```

winit calls `activateIgnoringOtherApps(true)` when the app finishes
launching, and iced builds the event loop with no way to change that. With
`false`, macOS activates the app only if no other app is active, so a window
opened from a terminal leaves the keyboard where it was. This is the
smallest change that does it: iced exposes no hook for the event loop
builder, and winit offers the setting only on the builder. Seen to work on a
Mac on 18 November 2026: the app in front stayed in front through a launch
(`docs/spike-results.md`).

## iced_winit 0.14.1 (MIT): a last message when macOS quits the app

In `src/lib.rs`, two blocks marked "the quit patch": `set_exit_message`, and
`exiting` on the `Runner` in `run`.

Cmd+Q, Quit in the Dock and a logout all call `terminate:`. macOS then ends
the process itself: no window is asked to close, `run` never returns and
nothing is dropped. winit does report it, through
`ApplicationHandler::exiting`, and iced ignores that call. With the patch the
message set by `set_exit_message` goes through the program's `update` there,
and the process ends when it returns. The app uses it to stop its agents and
save. When the last window closes by itself the loop is already exiting, so
the message is not sent.

Seen to work on 15 December 2026, by asking macOS to quit a window with
agents running (`docs/evidence/JOURNAL.md`).

## iced_graphics 0.14.0 (MIT): open a large note without shaping it all

In `src/text/editor.rs`, in `Editor::with_text`:

```rust
buffer.set_size(font_system.raw(), None, Some(0.0));
```

iced builds the editor's text buffer with no height, so cosmic-text shapes
every line of a new text before the first frame: 2.67 s for a 50,000-line
note on the test machine. With a height of zero only the first line is
shaped, and the widget sets the real size before it draws, so only the lines
on screen are shaped: 19.6 ms (`cargo run --release --example open_note`).

## iced_graphics 0.14.0 (MIT): draw glyphs without hinting

In `src/text.rs`, in `to_attributes`:

```rust
.cache_key_flags(cosmic_text::CacheKeyFlags::DISABLE_HINTING)
```

The bundled fonts carry grid-fitting programs, and cosmic-text runs them. At
13 pixels on a screen with one pixel a point that made every letter taller
and narrower than it was drawn. The flag turns it off for all text. macOS
draws its own text without hinting.
