//! Disk images as a disk drive of the C64. The C64 only catches the calls of the KERNAL
//! and runs the pieces of code from here; see `c64/disk.s`. The drive itself is `dos.rs`.

use crate::disk::{Entry, Image, Kind};
use crate::dos::{self, Drive};
use crate::serve::{
    directory, matches, overlaps, parse_name, FILE_NOT_FOUND, MISSING_FILE_NAME, OUT_OF_MEMORY,
};
use crate::{formats, petscii, Error, Port, Result};
use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

pub const RESIDENT: &[u8] = include_bytes!("../../kff-cli/c64/disk.prg");
const RESIDENT_SIZE: usize = 0x100;
/// The cartridge: its registers, and its RAM with the C64 side.
const RESERVED: Range<usize> = 0xde00..0xe000;
const TIMEOUT: Option<Duration> = Some(Duration::from_secs(5));
const LOAD_ERROR: u8 = 29;
const SAVE_ERROR: u8 = 24;
const PRG: u8 = 2;

/// What the C64 side says about itself, right before its image.
struct Layout {
    /// Where the device number is in the command of `--run`, as an offset in the file.
    number: usize,
    get: u16,
    put: u16,
    more: u16,
    /// Where the code from here runs.
    overlay: u16,
    clall: u16,
    clrch: u16,
    /// The page of the C64 side.
    page: u16,
}

impl Layout {
    fn of(program: &[u8]) -> Self {
        let word = |at: usize| u16::from_le_bytes([program[at], program[at + 1]]);
        let image = program.len() - RESIDENT_SIZE;
        let [number, get, put, more, overlay, clall, clrch] =
            std::array::from_fn(|i| word(image - 15 + i * 2));
        Layout {
            number: usize::from(number - word(0)) + 2,
            get,
            put,
            more,
            overlay,
            clall,
            clrch,
            page: get & 0xff00,
        }
    }

    /// The build for VICE, whose serial port needs a rest from interrupts.
    fn is_vice(&self) -> bool {
        self.page != 0xdf00
    }
}

/// `RESIDENT`, or its build for VICE, answering to `device`. With `run` it loads the first
/// program of the disk and runs it.
pub fn resident(program: &[u8], device: u8, run: bool) -> Vec<u8> {
    let mut prg = program.to_vec();
    let image = prg.len() - RESIDENT_SIZE;
    let number = Layout::of(program).number;
    prg[number..number + 2].copy_from_slice(format!("{device:02}").as_bytes());
    prg[image - 1] = run.into();
    prg[image + 3] = device;
    prg
}

pub struct Disk {
    pub name: String,
    pub data: Vec<u8>,
    pub writable: bool,
    /// Whether `data` has to be stored.
    pub changed: bool,
}

/// 1541 names end at the first shifted space.
pub(crate) fn name_of(entry: &Entry) -> &[u8] {
    let end = entry.name.iter().position(|&b| b == 0xa0);
    &entry.name[..end.unwrap_or(entry.name.len())]
}

impl Disk {
    pub fn new(name: String, data: Vec<u8>, writable: bool) -> Result<Self> {
        Image::parse(&data)?.directory()?;
        Ok(Disk {
            name,
            data,
            writable,
            changed: false,
        })
    }

    #[cfg(test)]
    pub fn free(&self) -> usize {
        free_blocks(&Image::parse(&self.data).unwrap()).unwrap()
    }

    /// The directory for a name like `$` or `$0:A*`.
    pub(crate) fn directory_for(&self, name: &[u8]) -> Result<Vec<u8>> {
        let (_, pattern) = parse_name(name);
        self.listing(if name.contains(&b':') { pattern } else { b"*" })
    }

    pub fn is_image(file_name: &str) -> bool {
        matches!(&*formats::extension(file_name), "d64" | "d71" | "d81")
    }

    /// What `LOAD"$",8` gets, for the files that fit `pattern`.
    fn listing(&self, pattern: &[u8]) -> Result<Vec<u8>> {
        let image = Image::parse(&self.data)?;
        let (header, title) = match image.kind {
            Kind::D81 => (image.sector(40, 0)?, 0x04),
            _ => (image.sector(18, 0)?, 0x90),
        };
        let rows = image.directory()?.into_iter().filter_map(|e| {
            let name = name_of(&e);
            matches(pattern, name).then(|| {
                let mut kind = vec![if e.type_byte & 0x80 == 0 { b'*' } else { b' ' }];
                kind.extend_from_slice(e.kind().as_bytes());
                if e.type_byte & 0x40 != 0 {
                    kind.push(b'<');
                }
                (usize::from(e.blocks), name.to_vec(), kind)
            })
        });
        Ok(directory(
            &header[title..title + 16],
            &header[title + 18..title + 23],
            rows,
            (free_blocks(&image)?, b"BLOCKS FREE."),
        ))
    }

    /// The address and data for a LOAD, or the number of the error.
    fn load(
        &self,
        name: &[u8],
        address: u16,
        secondary: u8,
    ) -> std::result::Result<(u16, Vec<u8>), u8> {
        let (_, wanted) = parse_name(name);
        let (own, data) = if name.is_empty() {
            return Err(MISSING_FILE_NAME);
        } else if name[0] == b'$' {
            (0x0801, self.directory_for(name).map_err(|_| LOAD_ERROR)?)
        } else {
            let kind = match name.iter().position(|&b| b == b',') {
                Some(i) if name[i..].contains(&b'S') => 1,
                Some(i) if name[i..].contains(&b'U') => 3,
                _ => PRG,
            };
            let image = Image::parse(&self.data).map_err(|_| LOAD_ERROR)?;
            let entry = image
                .directory()
                .map_err(|_| LOAD_ERROR)?
                .into_iter()
                // Track 0 is a line of text in the directory, not a file.
                .find(|e| e.file_type() == kind && e.track != 0 && matches(wanted, name_of(e)))
                .ok_or(FILE_NOT_FOUND)?;
            let file = image.read_file(&entry).map_err(|_| LOAD_ERROR)?;
            let (own, data) = file.split_first_chunk().ok_or(LOAD_ERROR)?;
            (u16::from_le_bytes(*own), data.to_vec())
        };
        let address = if secondary == 0 { address } else { own };
        let range = usize::from(address)..usize::from(address) + data.len();
        if range.end > 0x10000 || overlaps(&range, &RESERVED) {
            return Err(OUT_OF_MEMORY);
        }
        Ok((address, data))
    }
}

/// As the directory shows it: without the track of the directory.
fn free_blocks(image: &Image) -> Result<usize> {
    let sum = |sector: &[u8], at: usize, step: usize, count: usize, not: usize| -> usize {
        let free = |i: usize| usize::from(sector[at + i * step]);
        (0..count).filter(|&i| i != not).map(free).sum()
    };
    Ok(match image.kind {
        Kind::D81 => {
            sum(image.sector(40, 1)?, 0x10, 6, 40, 39) + sum(image.sector(40, 2)?, 0x10, 6, 40, 40)
        }
        kind => {
            let bam = image.sector(18, 0)?;
            let back = if kind == Kind::D71 {
                sum(bam, 0xdd, 1, 35, 17)
            } else {
                0
            };
            sum(bam, 0x04, 4, 35, 17) + back
        }
    })
}

// Places in the memory of the C64.
const STATUS: u16 = 0x90;
const MESSAGES: usize = 0x9d;
const OUTPUT: usize = 0x9a;
const LOAD_END: u16 = 0xae;
const NAME_LENGTH: usize = 0xb7;
const SECONDARY: usize = 0xb9;
const DEVICE: usize = 0xba;
const NAME: usize = 0xbb;
const SAVE_START: usize = 0xc1;
const FILES: u16 = 0x0259; // 10 numbers, 10 devices and 10 secondary addresses
const SCREEN: u8 = 3;

// Routines of the KERNAL.
const OPEN: u16 = 0xf34a;
const CLOSE: u16 = 0xf291;
const SEARCHING: u16 = 0xf5af;
const LOADING: u16 = 0xf5d2;
const SAVING: u16 = 0xf68f;

/// The call that the C64 waits in.
struct Call {
    number: u8,
    a: u8,
    x: u8,
    y: u8,
}

/// The zero page of the C64, as far as we need it.
struct Page(Vec<u8>);

impl Page {
    const START: usize = 0x90;
    const LENGTH: usize = 0x35;

    fn byte(&self, at: usize) -> u8 {
        self.0[at - Self::START]
    }

    fn word(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.byte(at), self.byte(at + 1)])
    }
}

/// Runs pieces of code on the C64.
struct Remote<'a, P> {
    port: &'a mut P,
    layout: &'a Layout,
}

impl<P: Port> Remote<'_, P> {
    async fn send(&mut self, code: &[u8]) -> Result<()> {
        debug_assert!(code.len() <= 0x100 - usize::from(self.layout.overlay & 0xff));
        let mut out = vec![code.len() as u8];
        out.extend_from_slice(code);
        self.port.write_all(&out, TIMEOUT).await
    }

    /// Code that does `each` (which uses `address,y`) for `count` bytes and wants more.
    /// `each` gets the address so that Y can start with the length of the code.
    fn repeat(
        &self,
        address: u16,
        count: usize,
        each: impl Fn([u8; 2]) -> (Vec<u8>, u8),
    ) -> Vec<u8> {
        let length = each([0, 0]).0.len() + 20;
        let base = address.wrapping_sub(length as u16).to_le_bytes();
        let (each, operand) = each(base);
        let here = self.layout.overlay;
        let high = (here + 2 + u16::from(operand) + 1).to_le_bytes();
        let pages = (here + length as u16 - 1).to_le_bytes();
        let [more_low, more_high] = self.layout.more.to_le_bytes();
        let mut code = vec![0xa2, count as u8]; // LDX #count
        code.extend_from_slice(&each);
        let back = |at: usize| (2usize.wrapping_sub(at + 2)) as u8;
        code.extend_from_slice(&[0xc8, 0xd0, 3, 0xee, high[0], high[1], 0xca]); // INY, BNE, INC, DEX
        let at = code.len();
        code.extend_from_slice(&[0xd0, back(at), 0xce, pages[0], pages[1], 0xd0, back(at + 5)]);
        code.extend_from_slice(&[0x4c, more_low, more_high, count.div_ceil(256) as u8]);
        assert_eq!(code.len(), length);
        code
    }

    async fn poke(&mut self, address: u16, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let [get_low, get_high] = self.layout.get.to_le_bytes();
        let vice = self.layout.is_vice();
        let code = self.repeat(address, data.len(), |[low, high]| {
            if vice {
                (vec![0x20, get_low, get_high, 0x99, low, high], 4)
            } else {
                // BIT $DE09, BPL, LDA $DE0A, STA address,Y: this loop sets the speed.
                let fast = [
                    0x2c, 0x09, 0xde, 0x10, 0xfb, 0xad, 0x0a, 0xde, 0x99, low, high,
                ];
                (fast.to_vec(), 9)
            }
        });
        self.send(&code).await?;
        // The loop takes 25 cycles for a byte.
        self.port.write_paced(data, data.len() * 25, TIMEOUT).await
    }

    async fn peek(&mut self, address: u16, count: usize) -> Result<Vec<u8>> {
        let mut data = vec![0; count];
        if count > 0 {
            let [put_low, put_high] = self.layout.put.to_le_bytes();
            let code = self.repeat(address, count, |[low, high]| {
                (vec![0xb9, low, high, 0x20, put_low, put_high], 1)
            });
            self.send(&code).await?;
            self.port.read_exact(&mut data, TIMEOUT, "data").await?;
        }
        Ok(data)
    }

    async fn page(&mut self) -> Result<Page> {
        Ok(Page(self.peek(Page::START as u16, Page::LENGTH).await?))
    }

    /// Calls a routine and gives A and the carry flag, which means an error.
    async fn call(&mut self, routine: u16, a: u8) -> Result<(u8, bool)> {
        let [low, high] = routine.to_le_bytes();
        let [put_low, put_high] = self.layout.put.to_le_bytes();
        let [more_low, more_high] = self.layout.more.to_le_bytes();
        #[rustfmt::skip]
        let code = [
            0xa9, a, 0x20, low, high, 0x20, put_low, put_high, // LDA, JSR, JSR put
            0xa9, 0, 0x2a, 0x20, put_low, put_high, // LDA #0, ROL, JSR put
            0x4c, more_low, more_high,
        ];
        self.send(&code).await?;
        let mut reply = [0; 2];
        self.port.read_exact(&mut reply, TIMEOUT, "answer").await?;
        Ok((reply[0], reply[1] != 0))
    }

    /// Back to the program, after the code in `first`.
    async fn finish(
        &mut self,
        first: &[u8],
        status: u8,
        (a, x, y): (u8, u8, u8),
        error: bool,
    ) -> Result<()> {
        let mut code = first.to_vec();
        code.extend_from_slice(&[0xa9, status, 0x85, STATUS as u8, 0xa9, a, 0xa2, x, 0xa0, y]);
        code.push(if error { 0x38 } else { 0x18 });
        if self.layout.is_vice() {
            code.push(0x58); // CLI
        }
        code.push(0x60);
        self.send(&code).await
    }
}

/// Everything between the calls.
struct Session {
    drive: Drive,
    /// The secondary addresses of the open files, by their numbers.
    files: HashMap<u8, u8>,
    /// The channels that CHKIN and CHKOUT chose.
    input: u8,
    output: u8,
}

fn shown(name: &[u8]) -> String {
    name.iter().map(|&b| petscii::to_char(b)).collect()
}

impl Session {
    /// Answers one call, of which "KF" has been read.
    async fn answer<P: Port>(
        &mut self,
        port: &mut P,
        layout: &Layout,
        disks: &mut [Disk],
        at: usize,
        report: &mut dyn FnMut(String),
    ) -> Result<()> {
        let mut head = [0; 4];
        port.read_exact(&mut head, TIMEOUT, "request").await?;
        let [number, a, x, y] = head;
        let call = Call { number, a, x, y };
        let mut c64 = Remote { port, layout };
        let had_error = self.drive.has_error();
        // The return address of the first of the calls in `disk.s`, which are 3 apart.
        let first = 7;
        match call.number {
            0 => self.install(&mut c64).await?,
            n if n < first || (n - first) % 3 != 0 => return Err(unknown()),
            n => match (n - first) / 3 {
                0 => self.close(&mut c64, &call, disks, at).await?,
                1 => self.open(&mut c64, &call, disks, at, report).await?,
                i @ (2 | 3) => self.choose(&mut c64, &call, i == 2).await?,
                4 | 6 => {
                    let (byte, status) = self.drive.read(disks, at, self.input);
                    c64.finish(&[], status, (byte, x, y), false).await?;
                }
                5 => {
                    let status = self.drive.write(disks, at, self.output, a);
                    c64.finish(&[], status, (a, x, y), false).await?;
                }
                7 => self.load(&mut c64, &call, &disks[at], report).await?,
                8 => self.save(&mut c64, &call, &mut disks[at], report).await?,
                _ => return Err(unknown()),
            },
        }
        if self.drive.has_error() && !had_error {
            let status = self.drive.status();
            let hint = if status.starts_with("26") {
                " (`--write` allows changes)"
            } else {
                ""
            };
            report(format!("drive: {status}{hint}"));
        }
        Ok(())
    }

    /// Points the vectors of the KERNAL to the C64 side.
    async fn install<P: Port>(&mut self, c64: &mut Remote<'_, P>) -> Result<()> {
        let layout = c64.layout;
        let entry = |i: u16| layout.page + 5 + i * 3;
        let words =
            |list: &[u16]| -> Vec<u8> { list.iter().flat_map(|w| w.to_le_bytes()).collect() };
        // CLOSE starts one byte earlier. STOP and the unused vector stay.
        let files = [
            entry(1),
            entry(0) - 1,
            entry(2),
            entry(3),
            layout.clrch,
            entry(4),
            entry(5),
        ];
        c64.poke(0x031a, &words(&files)).await?;
        c64.poke(0x032a, &words(&[entry(6), layout.clall])).await?;
        c64.poke(0x0330, &words(&[entry(7), entry(8)])).await?;
        c64.finish(&[], 0, (0, 0, 0), false).await
    }

    async fn open<P: Port>(
        &mut self,
        c64: &mut Remote<'_, P>,
        call: &Call,
        disks: &mut [Disk],
        at: usize,
        report: &mut dyn FnMut(String),
    ) -> Result<()> {
        let page = c64.page().await?;
        let name = c64
            .peek(page.word(NAME), page.byte(NAME_LENGTH).into())
            .await?;
        let device = page.byte(DEVICE);
        // The KERNAL keeps its list of files, but must not talk to a drive.
        c64.poke(DEVICE as u16, &[SCREEN]).await?;
        let (code, error) = c64.call(OPEN, 0).await?;
        c64.poke(DEVICE as u16, &[device]).await?;
        if error {
            return c64.finish(&[], 0, (code, call.x, call.y), true).await;
        }
        let count = c64.peek(0x98, 1).await?[0];
        let last = FILES + u16::from(count.clamp(1, 10)) - 1;
        c64.poke(last + 10, &[device]).await?;
        let file = c64.peek(last, 1).await?[0];
        let channel = page.byte(SECONDARY) & 15;
        self.files.insert(file, channel);
        if self.drive.open(disks, at, channel, &name) && !name.is_empty() && channel != 15 {
            report(format!("open {}", shown(&name)));
        }
        c64.finish(&[], 0, (0, call.x, call.y), false).await
    }

    async fn close<P: Port>(
        &mut self,
        c64: &mut Remote<'_, P>,
        call: &Call,
        disks: &mut [Disk],
        at: usize,
    ) -> Result<()> {
        let (index, channel) = self.look_up(c64, call.a).await?;
        self.drive.close(disks, at, channel);
        self.files.remove(&call.a);
        // The KERNAL removes it from its list, as a file on the screen.
        c64.poke(FILES + 10 + index, &[SCREEN]).await?;
        let (a, error) = c64.call(CLOSE, call.a).await?;
        c64.finish(&[], 0, (a, call.x, call.y), error).await
    }

    /// The index in the list of the KERNAL, and the channel.
    async fn look_up<P: Port>(&mut self, c64: &mut Remote<'_, P>, file: u8) -> Result<(u16, u8)> {
        let list = c64.peek(FILES, 30).await?;
        let count = usize::from(c64.peek(0x98, 1).await?[0].min(10));
        let index = list[..count].iter().rposition(|&n| n == file);
        let index = index.ok_or_else(|| Error::Protocol("the C64 has no such file open".into()))?;
        Ok((index as u16, list[20 + index] & 15))
    }

    /// CHKIN and CHKOUT.
    async fn choose<P: Port>(
        &mut self,
        c64: &mut Remote<'_, P>,
        call: &Call,
        input: bool,
    ) -> Result<()> {
        let channel = match self.files.get(&call.x) {
            Some(&channel) => channel,
            None => {
                let (_, channel) = self.look_up(c64, call.x).await?;
                self.files.insert(call.x, channel);
                channel
            }
        };
        let place = if input {
            self.input = channel;
            0x99
        } else {
            self.output = channel;
            0x9a
        };
        let [_, page] = c64.layout.page.to_le_bytes();
        // LDA device, STA the input or output, STA $BA
        let code = [0xad, 3, page, 0x85, place, 0x85, DEVICE as u8];
        c64.finish(&code, 0, (call.a, call.x, call.y), false).await
    }

    async fn load<P: Port>(
        &mut self,
        c64: &mut Remote<'_, P>,
        call: &Call,
        disk: &Disk,
        report: &mut dyn FnMut(String),
    ) -> Result<()> {
        let page = c64.page().await?;
        let name = c64
            .peek(page.word(NAME), page.byte(NAME_LENGTH).into())
            .await?;
        // Not into a file, after CMD.
        let talk = page.byte(MESSAGES) & 0x80 != 0 && page.byte(OUTPUT) == SCREEN;
        if talk {
            c64.call(SEARCHING, 0).await?;
        }
        let address = u16::from_le_bytes([call.x, call.y]);
        let shown = shown(&name);
        let (address, data) = match disk.load(&name, address, page.byte(SECONDARY)) {
            Ok(found) => found,
            Err(code) => {
                let why = match code {
                    FILE_NOT_FOUND => "not on this disk",
                    OUT_OF_MEMORY => "it needs $DE00-$DFFF, which the cartridge uses",
                    MISSING_FILE_NAME => "no file name",
                    _ => "the disk image is damaged there",
                };
                report(format!("cannot load {shown}: {why}"));
                self.drive.loaded(code != FILE_NOT_FOUND);
                return c64.finish(&[], 0, (code, call.x, call.y), true).await;
            }
        };
        self.drive.loaded(true);
        report(format!("load {shown}"));
        if talk {
            c64.poke(0x93, &[call.a]).await?; // LOADING or VERIFYING
            c64.call(LOADING, 0).await?;
        }
        let end = address.wrapping_add(data.len() as u16).to_le_bytes();
        let mut status = dos::END;
        if call.a == 0 {
            c64.poke(LOAD_END, &end).await?;
            c64.poke(address, &data).await?;
        } else if c64.peek(address, data.len()).await? != data {
            status |= 0x10;
        }
        c64.finish(&[], status, (0, end[0], end[1]), false).await
    }

    async fn save<P: Port>(
        &mut self,
        c64: &mut Remote<'_, P>,
        call: &Call,
        disk: &mut Disk,
        report: &mut dyn FnMut(String),
    ) -> Result<()> {
        let page = c64.page().await?;
        let name = c64
            .peek(page.word(NAME), page.byte(NAME_LENGTH).into())
            .await?;
        let start = page.word(SAVE_START);
        let end = page.word(LOAD_END.into()); // X is not the end any more
        let range = usize::from(start)..usize::from(end);
        let code = if name.is_empty() {
            MISSING_FILE_NAME
        } else if range.is_empty() {
            SAVE_ERROR
        } else if overlaps(&range, &RESERVED) {
            OUT_OF_MEMORY
        } else {
            if page.byte(MESSAGES) & 0x80 != 0 && page.byte(OUTPUT) == SCREEN {
                c64.call(SAVING, 0).await?;
            }
            let mut data = start.to_le_bytes().to_vec();
            data.extend(c64.peek(start, range.len()).await?);
            if self.drive.save(disk, &name, &data) {
                report(format!("save {}", shown(&name)));
                return c64.finish(&[], 0, (0, call.x, call.y), false).await;
            }
            SAVE_ERROR
        };
        report(format!("cannot save {}", shown(&name)));
        c64.finish(&[], 0, (code, call.x, call.y), true).await
    }
}

fn unknown() -> Error {
    Error::Protocol("unknown request from the C64; leave out --no-load".into())
}

/// Answers calls with the disk that `inserted` gives, until that is none. `store` gets each
/// disk that changed. `program` is what the C64 runs, from `resident()`.
pub async fn run<P: Port>(
    port: &mut P,
    program: &[u8],
    mut inserted: impl FnMut() -> Option<usize>,
    disks: &mut [Disk],
    mut store: impl FnMut(usize, &[u8]) -> Result<()>,
    report: &mut dyn FnMut(String),
) -> Result<()> {
    let layout = Layout::of(program);
    let mut session = Session {
        drive: Drive::default(),
        files: HashMap::new(),
        input: 0,
        output: 0,
    };
    let mut last = 0;
    let mut byte = [0];
    while let Some(at) = inserted() {
        let wait = Some(Duration::from_millis(200));
        if port.read(&mut byte, wait).await? == 0 {
            // A command without a return at its end starts now.
            session.drive.finish_command(disks, at);
        } else if [last, byte[0]] == *b"KF" {
            match session.answer(port, &layout, disks, at, report).await {
                Err(e @ Error::Io(_)) => return Err(e),
                Err(e) => report(format!("error: {e}")),
                Ok(()) => {}
            }
        }
        last = byte[0];
        for (i, disk) in disks.iter_mut().enumerate() {
            if std::mem::take(&mut disk.changed) {
                store(i, &disk.data)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_on;
    use crate::disk::offset;

    /// A D64 with "FIRST" at $0801, "HIGH" at $DDFF and a line of text.
    fn disk() -> Disk {
        let mut data = vec![0; 174848];
        let mut put = |track, sector, at: usize, bytes: &[u8]| {
            let start = offset(Kind::D64, 35, track, sector).unwrap() + at;
            data[start..start + bytes.len()].copy_from_slice(bytes);
        };
        put(
            18,
            0,
            0x90,
            b"MY DISK\xa0\xa0\xa0\xa0\xa0\xa0\xa0\xa0\xa0\xa0\xa0ID\xa02A",
        );
        put(18, 0, 0x04, &[21]);
        put(18, 0, 0x04 + 17 * 4, &[19]); // the directory does not count
        put(18, 1, 0, &[0, 0xff]);
        for (i, (kind, track, name)) in [
            (0x80, 0, b"-----"),
            (0x82, 1, b"FIRST"),
            (0xc2, 2, b"HIGH\xa0"),
            (0x81, 1, b"TEXTS"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut entry = [0xa0; 30];
            entry[..3].copy_from_slice(&[kind, track, 0]);
            entry[3..8].copy_from_slice(name);
            entry[28..].copy_from_slice(&[1, 0]);
            put(18, 1, i * 32 + 2, &entry);
        }
        put(1, 0, 0, &[0, 6, 0x01, 0x08, 1, 2, 3]);
        put(2, 0, 0, &[0, 5, 0xff, 0xdd, 1, 2]);
        Disk::new("my.d64".into(), data, false).unwrap()
    }

    #[test]
    fn loads() {
        let disk = disk();
        let first = |address| Ok((address, vec![1, 2, 3]));
        assert_eq!(disk.load(b"*", 0x1000, 1), first(0x0801));
        assert_eq!(disk.load(b"0:FI*", 0x1000, 0), first(0x1000));
        assert_eq!(disk.load(b"TEXTS,S", 0, 1), first(0x0801));
        assert_eq!(disk.load(b"TEXTS", 0, 1), Err(FILE_NOT_FOUND));
        assert_eq!(disk.load(b"", 0, 1), Err(MISSING_FILE_NAME));
        assert_eq!(disk.load(b"HIGH", 0, 1), Err(OUT_OF_MEMORY));
        assert_eq!(disk.load(b"HIGH", 0xddfe, 0), Ok((0xddfe, vec![1, 2])));
    }

    #[test]
    fn lists() {
        let (address, list) = disk().load(b"$", 0x0801, 0).unwrap();
        assert_eq!(address, 0x0801);
        let has = |list: &[u8], text: &[u8]| list.windows(text.len()).any(|w| w == text);
        assert!(has(&list, b"\x12\"MY DISK         \" ID 2A\0"));
        assert!(has(&list, b"\x01\0   \"FIRST\"            PRG\0"));
        assert!(has(&list, b"\x01\0   \"HIGH\"             PRG<\0"));
        assert!(has(&list, b"\x15\0BLOCKS FREE.\0"));
        let (_, list) = disk().load(b"$0:H*", 0x0801, 0).unwrap();
        assert!(has(&list, b"HIGH") && !has(&list, b"FIRST"));
    }

    #[test]
    fn the_program_has_what_the_host_changes() {
        let plain = resident(RESIDENT, 8, false);
        assert_eq!(plain, RESIDENT);
        let changed = resident(RESIDENT, 11, true);
        let has = |text: &[u8]| changed.windows(text.len()).any(|w| w == text);
        assert!(has(b"LOAD\"*\",11,1"));
        let differs = plain.iter().zip(&changed).filter(|(a, b)| a != b).count();
        assert_eq!(differs, 4); // two digits, the device and the flag
        assert_eq!(RESIDENT[RESIDENT.len() - RESIDENT_SIZE], 0x4c); // JMP install
    }

    #[test]
    fn code_fits_and_counts() {
        for program in [
            RESIDENT,
            &include_bytes!("../../kff-cli/c64/disk-vice.prg")[..],
        ] {
            let layout = Layout::of(program);
            let room = 0x100 - usize::from(layout.overlay & 0xff);
            let mut port = Sent(Vec::new());
            let mut c64 = Remote {
                port: &mut port,
                layout: &layout,
            };
            block_on(c64.poke(0x0801, &[7; 600])).unwrap();
            block_on(c64.finish(&[0; 7], 0, (0, 0, 0), false)).unwrap();
            let length = usize::from(port.0[0]);
            assert!(length <= room);
            assert_eq!(port.0[2], 600usize as u8); // LDX #
            assert_eq!(port.0[length], 3); // pages
            assert!(usize::from(port.0[1 + length + 600]) <= room);
        }
    }

    struct Sent(Vec<u8>);

    impl Port for Sent {
        async fn read(&mut self, _: &mut [u8], _: Option<Duration>) -> Result<usize> {
            Ok(0)
        }

        async fn write_all(&mut self, data: &[u8], _: Option<Duration>) -> Result<()> {
            self.0.extend_from_slice(data);
            Ok(())
        }
    }
}
