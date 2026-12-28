# kff-rs

Rust tools for the Kung Fu Flash C64 cartridge over USB serial. README.md is a short front page;
the details are in `docs/*.md`.

## Driving a real cartridge

```sh
cargo build --release          # binary: target/release/kff
kff --json ports               # empty list: ask the user to connect it
kff reset                      # needed after a program was started
kff run prog.prg --monitor --petscii --duration 10
```

- Always give `monitor`, `run --monitor` and `run --watch` a `--duration`, or they never end.
- `kff test prog.prg` resets, runs a test and exits 1 if it fails (`examples/test.s`).
- `kff debug prog.prg` takes commands on stdin; `shot FILE.png` shows you the screen.
- `serve`, `acid`, `midi` without files and `show` with several files never end.
- `--json` puts `{"ok":…}` on stdout. Messages and progress go to stderr.
- A launcher timeout means the C64 is not showing the launcher: `kff reset`.
- `write-disk --yes` and `format --yes` destroy a real floppy. Ask the user first.
- The disk and tape commands start the `ef3usb` helper themselves (`with_helper()`), which resets
  the C64 unless it runs already. `ef3usb.rs` downloads it, as it has no license: do not add it here.
- `xfer`, `tap-write` and `tap-read` wait for the user to act on the C64.

## How `kff term` works

The host does all the work; the C64 is a remote screen and keyboard.

```
command <-> pty <-> vt100 crate -> render() -> diff() -> USB -> term.s pokes memory
                ^------------------ key() <------------ USB <- C64 keyboard
```

- `term` loads `c64/term.prg` through the launcher (like `run`), then starts the
  command in a pseudo terminal (ConPTY on Windows) with `TERM=xterm-256color`.
  `term.rs` has the session loop and drawing, `font.rs` the glyphs.
- Terminal emulation is the `vt100` crate. Queries it leaves unanswered (cursor
  position, device status and attributes) are answered in `Replies`.
- Screen: always the C64 hires bitmap mode, 320x200, a bitmap at `$2000` and a
  colour byte per 8x8 cell at `$0400` (foreground high nibble, background low).
  A frame is 9000 bytes, of which only changes are sent.
- **80x25** (default): 4x8 glyphs, two characters per cell, so each pair shares
  two colours. `cell()` picks them: the visible character with the most pixels in the cell
  wins, and another one's pixels are inverted if its background is then the foreground, which
  keeps cursors and highlights visible.
- **64x25** (`--cols 64`): 5x8 glyphs, up to three characters per cell. They do not fit in
  halves of cells, so they go as pixels, which costs the C64 about the same.
- **40x25** (`--cols 40`): the font of the C64, colours per character. `read_rom()` gets it from
  the ROM of the C64 at the start (address 5), so that it is not in this repository.
- `--classic` (`Theme::colours` is false) ignores the colours of programs; inverse still works.
- Fill: a record with address 6 repeats a byte, for empty areas and colours. `literals()` makes
  them. In VICE they are shorter (`FILL_VICE`), as its chip loses bytes meanwhile.
- SHIFT+F3 changes the width and C= with F3 the theme, in `run()`: `new_look` sends the font and
  the border again, and `diff()` does the rest.
- Colours: default is light grey on black, or light blue on blue with `--blue`
  (`Theme`). Bold default text is white, dim is grey.
  The 16 ANSI colours map by table, 256-colour and RGB to the nearest C64 colour.
  Inverse swaps the two, underline is the bottom row, and the cursor inverts
  its character.
- Wire format, private to `term.rs` and `term.s`, so change both together: to the
  C64, records of `length, address lo, address hi, data` with length 0 ending a
  frame; from the C64, `0` when a frame is stored (and once at start), or
  `$80 | modifiers, PETSCII` for a key.
- Scrolling: a record with address 0 holds the old row to show in each of the 25
  rows. The C64 copies the rows to a second screen `$4000` higher (0.11 s),
  shows it at once and answers `0`; the new rows then fill in, so a slow link
  does not look stuck. `update()` only does this when it saves enough bytes.
  Host addresses are always the first screen's.
- Border: a record with address 1 holds its colour.
- Text: at the start the host stores the font at `$1000`. A record with bit 7 of
  the address set then draws cells from two character codes each, instead of
  eight bytes of pixels. `diff()` picks the faster one by `cycles()`, so change
  that when the loops in `term.s` change. Characters outside `font::coded()`,
  and the cursor, go as pixels.
- Speed on a real C64: the firmware moves its whole USB buffer for each byte the C64 takes, so
  a full buffer costs about 60 cycles per byte, and an almost empty one half of that. Send
  larger data with `Port::write_paced` and the cycles that the loop on the C64 needs. Too few
  cycles fill the buffer again; VICE does not show this, so measure on hardware.
- The C64 must not wait to send a key: the 6551 in VICE loses bytes that arrive
  meanwhile, and every record after a lost byte is garbage.
- One frame is in flight at a time. Output that arrives meanwhile is merged into
  the next one, so fast output cannot build up lag. A frame waits until the output pauses
  (`GATHER`) or the program says that it is done (mode 2026, `DRAWING`). The cartridge holds each
  byte until the C64 reads it, so there is no other flow control.
- Keys are translated in `key()`; the table for users is in `docs/terminal.md`. CTRL is
  checked first, because CTRL+Q/S/T share PETSCII codes with cursor, HOME, DEL.
- Help: SHIFT or C= with F1 shows `c64/help.txt` until the next key. It is part of
  the viewer, which draws it on the second screen, so it appears at once. The host
  tells it when, and sends nothing else meanwhile. Keep the text the same as
  `key()` and that table.
- Looking back: `look_back()` moves through the scrollback of `vt100` with F6 and
  F8 (SHIFT or C= with F5/F7). Not SHIFT+C= with a cursor key: the C64 does not
  report that. Programs on the alternate screen have no scrollback.
- Back to the launcher: C= with DEL. `term.rs`, `Link::key` and `sid` return
  `Error::Menu`, and `menu()` in `main.rs` resets the cartridge. `idle` in `midi.s`
  must end for these keys too.
- Testing without hardware: `kff term --vice` (`vice.rs`). VICE connects its
  emulated 6551 to our TCP port and runs `term-vice.prg`, built from `term.s`
  with `--asm-define ACIA`. The emulated chip loses a byte that is not read before
  the next one, so that build uses 4800 baud: the KERNAL interrupt is long. The others use
  19200 (`usb.inc`), and must not let that interrupt run while bytes arrive.

## `serve`, `debug`, `sid`, `midi`, `show` and `acid`

- Each is a C64 program in `c64/` and a module with the same name, in `kff-core` if
  the web version has it too (`serve`, `sid`, `show`, `acid`) and else in `kff-cli/src/`. The
  protocol is at the top of the `.s` file; change both sides together.
- `serve.s` hooks the KERNAL LOAD and SAVE vectors. The device number is byte 3 of
  the resident part, which `serve::resident()` changes. `Folder` is the files: a real
  folder in `folder.rs`, a directory handle of the browser in `web/app.js`. Host messages have at
  most 40 characters.
- `serve` with disk images is `disk.s`, which only catches KERNAL calls in the 256 bytes of cartridge
  RAM at `$df00`, and runs pieces of code that `drive.rs` sends (at most 36 bytes, 27 in VICE).
  `dos.rs` is the drive, `disk_write.rs` changes images. `disk-vice.prg` runs from a GEORAM at `$de00`,
  with the 6551 at `$df00`. ISAVE has the end address in `$ae`, not in X and Y.
- `debug.s` only stops the program and copies memory; registers are memory at
  `$CE03`. Breakpoints and steps are in `debug.rs`: a BRK is in memory only while
  the program runs, and a step is a BRK at the next instruction. `disasm.rs` has the
  instructions and labels. Keep its commands the same in `HELP`, `docs/debugging.md` and
  `skills/kff/SKILL.md`.
- `sid.s` runs in the tape buffer, with more parts at `$02a7` and `$0200`. The tune's
  own code runs on the C64. The time comes from the clock in the CIA; VICE runs that
  on 50 Hz mains, so with `-ntsc` it is slow unless you add `-power60`.
- `midi.s` stores SID registers and screen text, and reports keys; it has no music
  logic. `link.rs` is its host side, `screen.rs` the C64 screen and keys. `midi.rs` has the sessions, `synth.rs` turns notes into registers,
  `editor.rs` is the editor on the C64, `sound.rs` the settings, `library.rs` the list,
  `midifile.rs` and `inputs.rs` the sources. A setting is one line in `SETTINGS`.
- `Link::turn` sends one batch at a time and waits for its answer, so changes merge
  when the link is slow. The C64 ends the notes after a second without a byte;
  this is what stops them after Ctrl-C.
- `show` uses `midi.prg` and `Link` too. `show.rs` loads each picture out of
  sight, `picture.rs` has the file formats and the conversion.
- `fli.rs` makes a 6502 program for each FLI picture, with exact cycles per line (63
  for PAL, 65 for NTSC). Check changes with random files in VICE (`-warp` works),
  pixel by pixel. `midi.s` runs it at `$1000`; it calls `idle` at `$0810`.
- `nufli.rs`: the file shows itself. Only its endless loop changes, to call `idle`.
- `acid` uses `midi.prg` and `Link` too. `acid.rs` has the voice and the
  sequencer, `grid.rs` the C64 screen and keyboard, `pattern.rs` the steps and knobs.
  Notes start at exact times, not in `tick()`. `Link::due` keeps the link free for them.
- `midir` is not used on Linux, as it needs ALSA for the build.
- `acid`, `debug`, `midi`, `serve`, `show` and `sid` have `--vice` too: rebuild
  `debug-vice.prg`, `midi-vice.prg`, `serve-vice.prg` and `sid-vice.prg` with the `.prg`. To test the others in VICE, build with
  `--asm-define ACIA` (see `usb.inc`) and connect the 6551 like `vice.rs` does.

## Links and the relay

`…/kff-rs/#<release address>` gets a file through `relay/worker.js`, a Cloudflare Worker at
`kff-relay.shinynewthings.net`. It takes release addresses only, never file addresses, so keep it that
way. CSDb release pages have a check against robots: only its RSS feed is used. itch.io needs the
secret `ITCH_API_KEY` (locally in `relay/.dev.vars`). Deploy by hand, see `relay/wrangler.jsonc`.
`?image=<release address>` redirects to its screenshot; the newsletter
uses it, so keep it working. A link never runs a file by itself. Test with `node --test tests/*.test.mjs relay/*.test.mjs`.

## Keyboard overlays

`docs/keycard.py` draws the printable overlays: one for `term`, one for `acid` and `midi`. After
a change to their keys, change the labels there and run it.

The icon and the social preview of the web page come from `docs/art.py`.

## Working on the code

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo clippy -p kff-web --target wasm32-unknown-unknown -- -D warnings
cargo fmt --all
./build-web.sh                 # web/pkg, needed to open web/index.html
```

- Protocol logic lives once, in `kff-core`, as async over the `Port` trait. The
  CLI's futures are always ready (`block_on`); the browser's really wait, so hold no
  `RefCell` borrow over an `await`. Use `web_time` there: `std::time::Instant` panics
  in a browser. Timers are slow in a hidden tab, so `Link` runs on the C64's answers.
- The wire format must match the C64 side: `ef3usb.tas` and `ef3usb.c` in the
  upstream repository on Codeberg (`KimJorgensen/KungFuFlash`,
  `3rd_party/ef3utils/Src`). Do not change bytes without checking there.
- Data from disk images and from the C64 is untrusted: check bounds, and keep
  file names through `petscii::safe_file_name`.
- Rebuild `term.prg` and `term-vice.prg` in `crates/kff-cli/c64` after editing
  `term.s` (see `docs/development.md`). The other `.s` files have their commands at the top.
- CI runs on Linux, macOS and Windows. COM ports are not files, and Windows does
  not report the cartridge's product name (see `port.rs`).
- Release: set the version in `Cargo.toml`, then push a `vX.Y.Z` tag.
- Tests use a fake C64 (`crates/kff-core/tests/protocol.rs`). `--baud 0` lets the
  CLI talk to a pseudo terminal.
