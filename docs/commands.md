[← README](../README.md)

# Commands

Connect the cartridge to the computer with USB and turn on the C64 so that the
cartridge launcher shows.

```sh
kff ports                       # is the cartridge found?
kff run game.prg                # load and run
kff run disk.d64 --entry GAME   # run one program from an image
kff dir disk.d64                # list an image, no cartridge needed
kff reset                       # back to the launcher
```

On the C64, C= with DEL also goes back to the launcher, in `term`, `acid`, `midi`,
`sid` and `show`. It works while `kff` runs, except in SID tunes that take over the
interrupts (RSID).

USB is active while the launcher shows, after a program was started with *Load*,
and in BASIC started with F7 (on Kung Fu Flash 2 only with the REU off). It is
off while a CRT or a disk image from the SD card runs. The newest build of firmware v1.55L still
takes `kff reset` then.

| Command | What it does |
|---|---|
| `ports` | List connected cartridges |
| `run FILE` | Run a PRG or P00, a program inside a D64, D71, D81 or T64, or a [CRT](#cartridge-images) |
| `dir IMAGE` | List and check an image |
| `reset` | Restart the cartridge into its launcher |
| `monitor` | Two-way serial console (`--hex`, `--petscii`, `--log`, `--duration`) |
| `term` | Use the C64 as a [terminal](terminal.md) |
| `serve [DIR]` | Use a folder as a [disk drive](disks.md#a-folder-as-a-disk-drive) |
| `serve IMAGE...` | Use D64, D71 or D81 images as a [disk drive](disks.md#a-disk-image-as-a-disk-drive), `--run` starts the first program |
| `debug [FILE]` | [Debug](debugging.md#debugger) a program: memory, registers, breakpoints, screenshots |
| `test FILE` | Run a [test program](debugging.md#tests-on-the-c64) and report its result |
| `sid FILE...` | Play [SID files](music.md#sid-files) |
| `show FILE...` | Show [pictures](pictures.md) |
| `acid` | Play an [acid bass line](music.md#acid-bass-line) |
| `midi [FILE...]` | Use the C64 as a [synthesizer](music.md#synthesizer), or play MIDI files |
| `send-raw`, `recv-raw` | Raw bytes to and from the C64 |

The commands for [disks and tapes](disks.md) have their own list. Global
options: `--port`, `--timeout SECONDS` and `--json`. `kff COMMAND --help` shows all
options of a command.

## Serial port

The cartridge shows up as an ordinary serial port, so no driver is needed.

Windows does not report the cartridge's name, so `kff` there takes any serial
port with its USB IDs (`0483:5740`), which other STM32 devices share. If it
picks the wrong one, or finds several, give `--port COM3`.

## Without a cartridge

`acid`, `debug`, `midi`, `serve`, `show`, `sid` and `term` also run in the
[VICE](https://vice-emu.sourceforge.io) emulator:

```sh
kff acid --vice
kff sid tune.sid --vice
kff serve ~/c64 --vice
kff show photo.jpg --vice=/path/to/x64sc     # if it is not in your PATH
```

The emulated serial port is slow: a picture takes about 5 to 15 seconds, and a full
screen of `term` 19. Closing the window ends `kff`.

## Cartridge images

`kff run game.crt` needs a build of Kung Fu Flash firmware v1.55L with CRT over USB. With
other firmware, `kff` says so and changes nothing; copy the file to the SD card instead.
Everything else works with both.

It resets the C64 and sends the image. The first 64 KB stay in the RAM of the cartridge, and
only the rest is written to its flash memory, as with a CRT from the SD card. A large image
takes some seconds, with a black screen. If the flash memory already has the same data, newer
builds of the firmware do not write it again, and `kff` sends only the first 64 KB. To go back to the launcher, press the menu button on
the cartridge. `kff reset` can do it too if the firmware has it; if not, USB is off
while the CRT runs.

With an SD card, the CRT becomes the last selection, so it starts again at the next power on.
Without one, what an EasyFlash program saves is lost at reset.

## What is not possible

The firmware does not take ROM or BIN files over USB, and nothing can be written to
the SD card.
