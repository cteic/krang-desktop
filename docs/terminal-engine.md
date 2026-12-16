# Terminal engine: stay on alacritty_terminal or move to libghostty-vt

Written 15 December 2026. **Recommendation: adopt later, not now.** Keep
`alacritty_terminal`, add the cheap missing features, revisit on a trigger below.

Labels: **V** verified here by reading this repo's code or running something
today. **D** read in the named upstream source today, not run. **U** unverified.

## What the terminal pane does today

About 2,090 lines in `src/term`, on `alacritty_terminal` 0.26.0 (released
6 April 2026, licence `Apache-2.0`, both V from crates.io). The crate owns
the pty, the parser thread, the grid and the selection. The app owns the
snapshot, the drawing and the key and mouse encoding.

| Feature | State | Where (all V by reading code, unless said) |
| --- | --- | --- |
| Pty, login shell, clean exit | works | `session.rs`: `tty::new`, `EventLoop`, `Msg::Shutdown` on drop |
| Scrollback | works, 10,000 lines, wheel only | `SCROLLBACK_LINES`. No search, though the crate has `RegexSearch` |
| Selection, copy, paste, mouse reports, alternate screen, true colour | works | `session.rs`, `input.rs` and their tests |
| Plain URLs and OSC 8 links | works | `snapshot.rs` `link_at`, `links.rs`. A plain click opens the system handler. No Cmd+click, no file paths |
| OSC 7 working folder | missing | the parser (`vte` 0.15) has no OSC 7 arm. The app asks the OS for the shell's folder instead, so a remote shell is not tracked |
| OSC 133 prompt marks | missing | no arm in the parser |
| Kitty keyboard protocol | missing | the crate tracks the mode but `Config.kitty_keyboard` is left off and `input.rs` has no encoder |
| Images (Kitty graphics, sixel) | missing | the crate has no image support |
| Wide and emoji glyphs | partial | a wide glyph gets its own run. Combining marks and joined emoji are dropped: the snapshot copies one `char` per cell |
| Ligatures | missing | ASCII runs use basic shaping |
| IME and composed input | missing | the view only handles `KeyPressed` |
| Focus reports, cursor blink | missing | no code for either |

Measured on the owner's Mac on 18 November 2026 (`spike-results.md`, not re-run
in full today): four flooding terminals held the app at 183 MB flat, a quiet
terminal answered in 11.7 ms median, a key reached the frame in 10.7 ms
median. Run today, `KRANG_SELFTEST=terminal-latency`, debug build, window in
the background: 60 of 60 keys echoed, 18.3 ms median (V, not comparable).

## What libghostty-vt is, today

| Question | Answer | Label and source |
| --- | --- | --- |
| What is it | The terminal state and VT parser from Ghostty, as a C library written in Zig. "It doesn't draw and it doesn't talk to a pty. Both of those are yours." | D, [terminal.h] |
| Release status | Tags `vt-1.0.0` (6 Nov 2026), `vt-1.0.1`, `vt-1.0.2`, `vt-1.1.0` (10 Dec 2026). Released apart from the Ghostty app (v1.4.0) | V, GitHub tags API |
| API stability | "libghostty-vt follows semantic versioning." CI compares the ABI to reference files on each change | D, [packaging] |
| A conflict | The README on `main` still says "the API signatures are still in flux". The packaging doc is newer in content. I take the README line as stale | D, [readme]; my reading is U |
| Licence | The `LICENSE` file is headed "MIT License"; GitHub reports SPDX `MIT`. Bundled Highway is "Apache-2.0 OR BSD-3-Clause". The full third-party list is `deps/libghostty-vt-third-party.json`, not read | V for the first two, D, U |
| Platforms, tier 1 | "Linux x86_64 and aarch64 (glibc and musl), macOS 14+, iOS 13+, FreeBSD x86_64 and aarch64, Windows x86_64 (gnu ABI), wasm32-freestanding, Android" | D, [packaging] |
| Included | Parser, screen and scrollback, reflow, selection, search, render state for a renderer, key (Kitty keyboard), mouse, focus and paste encoders, OSC 7, OSC 8, OSC 133, Kitty graphics storage, snapshots | D, [features] and `osc.h` beside [terminal.h] |
| Not included | Renderer, font shaping, pty, windowing. Images are stored and placed, the app must still draw them | D, [terminal.h], [features] |
| Threads | The C API is not thread-safe. Rust handles are `!Send + !Sync` | D, binding docs |
| Build | Needs exactly Zig 0.17.x for 1.0.0. Prebuilt files per release: an XCFramework for Apple, Windows zips, wasm. No prebuilt Linux library | D, [packaging]; file list V from [sums] |
| Official announcement | Not found. Press reports date a 1.0 post to 6 November 2026. The author's September 2025 post is old and calls it a "public alpha" | U; D, [post] |

Rust bindings. None is official: none of the six `ghostty-org` repositories
is a Rust crate (V, GitHub API).

| Crate | Version, last release | Signals (V, crates.io and GitHub, 15 Dec 2026) |
| --- | --- | --- |
| `libghostty-vt` and `-sys` ([Uzaaft/libghostty-rs]) | 0.2.2, 28 Sep 2026 | 239,688 downloads, 428 stars, pushed 14 Dec. The release is older than `vt-1.0.0`. `main` moved to `vt-1.1.0` on 11 Dec, unreleased |
| `ghostty-vt` and `-sys` (a fork of the above) | 0.9.0+ghostty-vt.1.0.1, 14 Nov 2026 | 23,818 downloads, 2 stars, licence `Apache-2.0`, needs Rust 1.96. Its README: "macOS is the only supported runtime in this release" |
| `ghostty-vt-rs-sys` | 0.4.0, 10 Dec 2026 | raw bindings only, 6,754 downloads, 1 star |

## A real proof, run today (V)

A scratch crate outside this repo depended on `ghostty-vt` 0.9.0. This Mac
has no Zig. The build script downloaded the official 1.0.1 XCFramework,
checked its sha256 and linked it statically.

- Cold `cargo build`: 31 s, 122 packages in the lock file, most of them for
  the build script's download. Static library: 12.9 MB.
- Fed: SGR colour, an OSC 8 link, OSC 7, OSC 2, `e` plus a combining accent,
  a three-person joined emoji, `CSI > 1 u`, and a device attributes query.
- Read back: the text rows, the link's URI under its cell, the emoji as one
  wide cell of 5 code points, a `PwdChanged` event, the title, Kitty flag
  `DISAMBIGUATE`, and the reply bytes for the pty.
- Not tried: the render state API, selection, search, images, key encoding,
  threads, memory under flood, any timing, a Linux build with Zig.

## Comparison

| | Stay on `alacritty_terminal` | Move to `libghostty-vt` |
| --- | --- | --- |
| Protocol coverage | Lacks OSC 7, OSC 133, images. Kitty keyboard needs our encoder (V) | Has all four in the engine (D; OSC 7, OSC 8 and Kitty flags V in the proof) |
| Performance | Measured in this app, see above (V) | No published figures. Ghostty's site: "aims to be in the same class as the fastest terminal emulators". Not comparable until run in the same self-test (U) |
| Build | Pure Rust, offline (V) | macOS: a download in a build script on a cold cache, which fails offline unless the files are supplied. Linux: Zig 0.17 on every machine and in CI (D). Effect on the macOS CI job not measured (U) |
| Risk | The crate follows Alacritty's needs, not ours. One maintained upstream (V) | A young C ABI (39 days old), community Rust crates, one of them macOS only (V) |
| Our drawing code | Stays | Stays: `view.rs` draws from our own `Snapshot` either way (V) |
| Migration | None | About 6 to 9 days (U, my estimate): own the pty and reader thread, rewrite `session.rs` and `snapshot.rs`, replace alacritty types in `view.rs`, `input.rs` and `palette.rs`, then re-run every measurement |

The third option, keep the engine and add features (all U, my estimates):
paths that open in the app, 1 day, started in `src/shell/paths.rs`; joined
emoji and combining marks, 1 day; Kitty keyboard, 2 to 3 days; scrollback
search, 2 days; IME, 2 to 3 days on either engine, as are ligatures. OSC 7
and OSC 133 need our own scan of the pty bytes or a patched parser, 2 to 3
days. Images are not reachable without forking the crate.

## Recommendation: adopt later

Nothing asked for today needs a new engine. Opening a Markdown file from
terminal output is pointer handling and a rule, not parsing. Only images and
prompt marks need Ghostty, and no current task depends on them. Move when:

1. A feature we commit to needs Kitty graphics or OSC 133 prompt marks.
2. `alacritty_terminal` breaks its API in a way that costs more than a day,
   or goes a year without a release (the last was 6 April 2026).
3. A Rust binding ships a release on `vt-1.1` or later that supports macOS
   and Linux at run time.
4. A spike matches the numbers above in `KRANG_SELFTEST=flood`.

Smallest next step: wire `shell::paths` into the terminal pane and the chat
pane, so a clicked path opens in the app. It does not touch the engine.

[terminal.h]: https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/include/ghostty/vt/terminal.h
[packaging]: https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/PACKAGING-LIBGHOSTTY.md
[features]: https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/build_options.zig
[readme]: https://github.com/ghostty-org/ghostty/blob/main/README.md
[sums]: https://release.files.ghostty.org/libghostty-vt/1.1.0/SHA256SUMS
[post]: https://mitchellh.com/writing/libghostty-is-coming
[Uzaaft/libghostty-rs]: https://github.com/Uzaaft/libghostty-rs

Also read: <https://ghostty.org/docs/about>, the repository's `LICENSE`, and the crates.io pages of each crate named.
