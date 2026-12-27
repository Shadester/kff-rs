[← README](../README.md)

# Web version

Open <https://www.shinynewthings.net/kff-rs/>.

Choose a program, a [cartridge image](commands.md#cartridge-images), a disk or tape image, a [picture](pictures.md) or a
[SID file](music.md#sid-files), and the page shows what it can do with it. Pictures have a
preview, except NUFLI. A PRG, P00 or CRT that you drop on the page runs at once,
when the cartridge is connected.
If the page disconnects when a CRT starts, press the menu button on the cartridge, then *Connect*.

The C64 has to show the cartridge launcher. After a program has started, press *Reset to menu*
before you send another. Pictures, SID files and the bass line do that themselves after one another.

Choose several SID files at once for a playlist, with an `.m3u` file to set their order,
or else they play by name. Add
[`Songlengths.md5`](music.md#sid-files) to play each song for its length. The [bass line](music.md#acid-bass-line) has its steps and knobs on
the page, and the keys on the C64 work too. Your patterns stay in the browser.
A D64, D71 or D81 can be a [disk drive](disks.md#a-disk-image-as-a-disk-drive) too, for programs that load more
files. Choose all disks of a game at once to change between them. What the C64 saves stays in
the page until you press *Save changed disk*.
A folder can be a [disk drive](disks.md#a-folder-as-a-disk-drive) of the C64, in browsers
that can open folders. In Brave, turn on `brave://flags/#file-system-access-api`.

`term`, `debug`, `test FILE` and `midi` are only in `kff`.

It uses [Web Serial](https://developer.mozilla.org/docs/Web/API/Web_Serial_API):
Chrome, Edge or Opera on a computer. Safari does not support it. Your files stay
in the browser.

Web Serial rather than WebUSB, because macOS already uses its serial driver for
the cartridge, which keeps WebUSB out.

To run it locally:

```sh
cargo install wasm-bindgen-cli --version 0.2.130   # must match Cargo.lock
./build-web.sh
python3 -m http.server -d web                      # http://localhost:8000
```
