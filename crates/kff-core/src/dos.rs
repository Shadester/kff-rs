//! What a disk drive does with its channels: files, the directory, blocks and commands.
//! No drive code: programs with their own fast loader need a real drive.

use crate::disk::{offset, Entry, Image};
use crate::disk_write::{self, Refusal};
use crate::drive::{name_of, Disk};
use crate::petscii;
use crate::serve::{matches, parse_name};

/// Values of the KERNAL status, ST.
pub const END: u8 = 0x40;
const NOTHING: u8 = 0x42;
const REFUSED: u8 = 0x03;

const COMMANDS: usize = 15;
const SEQ: u8 = 1;
const PRG: u8 = 2;

enum Channel {
    Closed,
    Read {
        data: Vec<u8>,
        at: usize,
    },
    Write {
        disk: usize,
        name: Vec<u8>,
        kind: u8,
        data: Vec<u8>,
        replace: bool,
    },
    Block {
        data: Box<[u8; 256]>,
        at: u8,
    },
}

/// An error message of the drive: number, text, track and sector.
type Status = (u8, &'static str, u8, u8);
const OK: Status = (0, " OK", 0, 0);
const NOT_FOUND: Status = (62, "FILE NOT FOUND", 0, 0);
const PROTECTED: Status = (26, "WRITE PROTECT ON", 0, 0);
const EXISTS: Status = (63, "FILE EXISTS", 0, 0);
const SYNTAX: Status = (30, "SYNTAX ERROR", 0, 0);
const UNKNOWN: Status = (31, "SYNTAX ERROR", 0, 0);
const BAD_NAME: Status = (33, "SYNTAX ERROR", 0, 0);
const NO_CHANNEL: Status = (70, "NO CHANNEL", 0, 0);
const DAMAGED: Status = (71, "DIR ERROR", 0, 0);

type Outcome = std::result::Result<Status, Status>;

impl From<Refusal> for Status {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Full => (72, "DISK FULL", 0, 0),
            Refusal::Damaged => DAMAGED,
        }
    }
}

pub struct Drive {
    channels: [Channel; COMMANDS],
    command: Vec<u8>,
    status: Vec<u8>,
    status_at: usize,
}

fn message((number, text, track, sector): Status) -> Vec<u8> {
    format!("{number:02},{text},{track:02},{sector:02}\r").into_bytes()
}

/// The file with this name, of this type if it matters.
fn find(disk: &Disk, name: &[u8], kind: Option<u8>) -> std::result::Result<Option<Entry>, Status> {
    let entries = Image::parse(&disk.data)
        .and_then(|image| image.directory())
        .map_err(|_| DAMAGED)?;
    Ok(entries.into_iter().find(|e| {
        e.track != 0 && kind.is_none_or(|k| k == e.file_type()) && matches(name, name_of(e))
    }))
}

fn contents(disk: &Disk, entry: &Entry) -> std::result::Result<Vec<u8>, Status> {
    Image::parse(&disk.data)
        .and_then(|image| image.read_file(entry))
        .map_err(|_| (66, "ILLEGAL TRACK OR SECTOR", entry.track, entry.sector))
}

/// The numbers after a command, whatever is between them.
fn numbers(text: &[u8]) -> Vec<u8> {
    text.split(|b| !b.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .map(|n| {
            let add = |sum: usize, d: &u8| sum.saturating_mul(10) + usize::from(d - b'0');
            n.iter().fold(0, add).min(255) as u8
        })
        .collect()
}

impl Default for Drive {
    fn default() -> Self {
        Drive {
            channels: [const { Channel::Closed }; COMMANDS],
            command: Vec::new(),
            status: message((73, "CBM DOS V2.6 1541", 0, 0)),
            status_at: 0,
        }
    }
}

impl Drive {
    fn set(&mut self, outcome: Outcome) -> bool {
        let (Ok(status) | Err(status)) = outcome;
        self.status = message(status);
        self.status_at = 0;
        outcome.is_ok()
    }

    /// The message that the C64 can read from channel 15.
    pub fn status(&self) -> String {
        petscii::to_text(&self.status).trim_end().to_string()
    }

    pub fn has_error(&self) -> bool {
        !self.status.starts_with(b"0") && !self.status.starts_with(b"73")
    }

    /// Opens a channel. Problems are in the status, as with a real drive.
    pub fn open(&mut self, disks: &mut [Disk], at: usize, channel: u8, name: &[u8]) -> bool {
        self.finish_command(disks, at);
        let channel = usize::from(channel & 15);
        if channel == COMMANDS {
            self.command.extend_from_slice(name);
            self.finish_command(disks, at);
            return !self.has_error();
        }
        self.close(disks, at, channel as u8);
        if name.is_empty() {
            return true;
        }
        match self.opened(disks, at, channel, name) {
            Ok(opened) => {
                self.channels[channel] = opened;
                self.set(Ok(OK))
            }
            Err(status) => self.set(Err(status)),
        }
    }

    fn opened(
        &self,
        disks: &[Disk],
        at: usize,
        channel: usize,
        name: &[u8],
    ) -> std::result::Result<Channel, Status> {
        let disk = &disks[at];
        if name[0] == b'#' {
            return Ok(Channel::Block {
                data: Box::new([0; 256]),
                at: 0,
            });
        }
        if name[0] == b'$' {
            let mut data = vec![0x01, 0x04];
            data.extend_from_slice(&disk.directory_for(name).map_err(|_| DAMAGED)?);
            return Ok(Channel::Read { data, at: 0 });
        }
        let (replace, wanted) = parse_name(name);
        let mut kind = None;
        let mut mode = if channel == 1 { b'W' } else { b'R' };
        for option in name.split(|&b| b == b',').skip(1) {
            match option.first() {
                Some(b'P') => kind = Some(PRG),
                Some(b'S') => kind = Some(SEQ),
                Some(b'U') => kind = Some(3),
                Some(b'L') => return Err(SYNTAX), // no REL files
                Some(&m @ (b'R' | b'W' | b'A')) => mode = m,
                _ => {}
            }
        }
        if mode == b'R' {
            let entry = find(disk, wanted, kind)?.ok_or(NOT_FOUND)?;
            let data = contents(disk, &entry)?;
            return Ok(Channel::Read { data, at: 0 });
        }
        if !disk.writable {
            return Err(PROTECTED);
        }
        let old = find(disk, wanted, None)?;
        if mode == b'A' {
            let old = old.ok_or(NOT_FOUND)?;
            return Ok(Channel::Write {
                disk: at,
                name: name_of(&old).to_vec(),
                kind: old.file_type(),
                data: contents(disk, &old)?,
                replace: true,
            });
        }
        if wanted.is_empty() || wanted.iter().any(|b| b"*?".contains(b)) {
            return Err(BAD_NAME);
        }
        if old.is_some() && !replace {
            return Err(EXISTS);
        }
        Ok(Channel::Write {
            disk: at,
            name: wanted.to_vec(),
            kind: kind.unwrap_or(if channel < 2 { PRG } else { SEQ }),
            data: Vec::new(),
            replace,
        })
    }

    /// Closes a channel; a file that was written gets on the disk now.
    pub fn close(&mut self, disks: &mut [Disk], at: usize, channel: u8) -> bool {
        self.finish_command(disks, at);
        let channel = usize::from(channel & 15);
        if channel == COMMANDS {
            let mut ok = true;
            for c in 0..COMMANDS as u8 {
                ok &= self.close(disks, at, c); // all of them, also after an error
            }
            return ok;
        }
        let closed = std::mem::replace(&mut self.channels[channel], Channel::Closed);
        let Channel::Write {
            disk,
            name,
            kind,
            data,
            replace,
        } = closed
        else {
            return true;
        };
        let outcome = store(&mut disks[disk], &name, kind, &data, replace);
        self.set(outcome)
    }

    /// The next byte, and the KERNAL status.
    pub fn read(&mut self, disks: &mut [Disk], at: usize, channel: u8) -> (u8, u8) {
        self.finish_command(disks, at);
        let channel = usize::from(channel & 15);
        if channel == COMMANDS {
            let byte = self.status[self.status_at];
            self.status_at += 1;
            if self.status_at < self.status.len() {
                return (byte, 0);
            }
            self.set(Ok(OK)); // it can be read once
            return (byte, END);
        }
        match &mut self.channels[channel] {
            Channel::Read { data, at } if *at < data.len() => {
                *at += 1;
                (data[*at - 1], if *at == data.len() { END } else { 0 })
            }
            Channel::Block { data, at } => {
                let byte = data[usize::from(*at)];
                *at = at.wrapping_add(1);
                (byte, if *at == 0 { END } else { 0 })
            }
            _ => (b'\r', NOTHING),
        }
    }

    /// Takes a byte and gives the KERNAL status.
    pub fn write(&mut self, disks: &mut [Disk], at: usize, channel: u8, byte: u8) -> u8 {
        let channel = usize::from(channel & 15);
        if channel == COMMANDS {
            self.command.push(byte);
            // A drive starts at the end of the transfer, which we do not see. Commands of
            // PRINT# end with a return; the others start with whatever comes next.
            if byte == b'\r' && !self.command.starts_with(b"M-") {
                self.finish_command(disks, at);
            }
            return 0;
        }
        match &mut self.channels[channel] {
            Channel::Write { data, .. } => data.push(byte),
            Channel::Block { data, at } => {
                data[usize::from(*at)] = byte;
                *at = at.wrapping_add(1);
            }
            _ => return REFUSED,
        }
        0
    }

    /// Does the command that was sent to channel 15, if any.
    pub fn finish_command(&mut self, disks: &mut [Disk], at: usize) {
        let mut command = std::mem::take(&mut self.command);
        if command.last() == Some(&b'\r') {
            command.pop();
        }
        if !command.is_empty() {
            let outcome = self.execute(&mut disks[at], &command);
            self.set(outcome);
        }
    }

    fn execute(&mut self, disk: &mut Disk, command: &[u8]) -> Outcome {
        let after = |text: &[u8]| -> Vec<u8> {
            let from = text.iter().position(|&b| b == b':');
            from.map_or(Vec::new(), |i| text[i + 1..].to_vec())
        };
        match command {
            [b'I' | b'V', ..] => Ok(OK),
            [b'U', b'1' | b'A', rest @ ..] => self.block(disk, rest, false),
            [b'U', b'2' | b'B', rest @ ..] => self.block(disk, rest, true),
            [b'U', b'I' | b'J' | b'9' | b':', ..] => Ok((73, "CBM DOS V2.6 1541", 0, 0)),
            [b'B', b'-', b'P', rest @ ..] => {
                let numbers = numbers(rest);
                let (&[channel, place], true) = (&numbers[..], numbers.len() == 2) else {
                    return Err(SYNTAX);
                };
                match self.channels.get_mut(usize::from(channel)) {
                    Some(Channel::Block { at, .. }) => *at = place,
                    _ => return Err(NO_CHANNEL),
                }
                Ok(OK)
            }
            [b'S', ..] => {
                if !disk.writable {
                    return Err(PROTECTED);
                }
                let mut count = 0u8;
                for name in after(command).split(|&b| b == b',') {
                    let name = parse_name(name).1;
                    if name.is_empty() {
                        return Err(SYNTAX);
                    }
                    let entries = Image::parse(&disk.data).and_then(|i| i.directory());
                    for entry in entries.map_err(|_| DAMAGED)? {
                        let locked = entry.type_byte & 0x40 != 0;
                        if !locked && entry.track != 0 && matches(name, name_of(&entry)) {
                            disk_write::delete(&mut disk.data, &entry)?;
                            disk.changed = true;
                            count = count.saturating_add(1);
                        }
                    }
                }
                Ok((1, "FILES SCRATCHED", count, 0))
            }
            [b'R', ..] => {
                if !disk.writable {
                    return Err(PROTECTED);
                }
                let names = after(command);
                let mut names = names.split(|&b| b == b'=');
                let (Some(new), Some(old)) = (names.next(), names.next()) else {
                    return Err(SYNTAX);
                };
                let (new, old) = (parse_name(new).1, parse_name(old).1);
                if new.is_empty() || new.iter().any(|b| b"*?".contains(b)) {
                    return Err(BAD_NAME);
                }
                if find(disk, new, None)?.is_some() {
                    return Err(EXISTS);
                }
                let entry = find(disk, old, None)?.ok_or(NOT_FOUND)?;
                disk_write::rename(&mut disk.data, &entry, new)?;
                disk.changed = true;
                Ok(OK)
            }
            _ => Err(UNKNOWN), // also drive code: M-R, M-W and M-E
        }
    }

    /// Reads or writes a block of the disk: channel, drive, track and sector.
    fn block(&mut self, disk: &mut Disk, rest: &[u8], write: bool) -> Outcome {
        let numbers = numbers(rest);
        let [channel, _, track, sector] = numbers[..] else {
            return Err(SYNTAX);
        };
        let Some(Channel::Block { data, at }) = self.channels.get_mut(usize::from(channel)) else {
            return Err(NO_CHANNEL);
        };
        let place = Image::parse(&disk.data)
            .ok()
            .and_then(|image| offset(image.kind, image.tracks, track, sector))
            .ok_or((66, "ILLEGAL TRACK OR SECTOR", track, sector))?;
        if write && !disk.writable {
            return Err(PROTECTED);
        }
        let stored = &mut disk.data[place..place + 256];
        if write {
            stored.copy_from_slice(&data[..]);
            disk.changed = true;
        } else {
            data.copy_from_slice(stored);
        }
        *at = 0;
        Ok(OK)
    }

    /// A whole file at once, for SAVE.
    pub fn save(&mut self, disk: &mut Disk, name: &[u8], data: &[u8]) -> bool {
        let (replace, name) = parse_name(name);
        let outcome = if name.is_empty() || name.iter().any(|b| b"*?$".contains(b)) {
            Err(BAD_NAME)
        } else {
            store(disk, name, PRG, data, replace)
        };
        self.set(outcome)
    }

    /// After a LOAD, which has its own errors.
    pub fn loaded(&mut self, found: bool) {
        self.set(if found { Ok(OK) } else { Err(NOT_FOUND) });
    }
}

fn store(disk: &mut Disk, name: &[u8], kind: u8, data: &[u8], replace: bool) -> Outcome {
    if !disk.writable {
        return Err(PROTECTED);
    }
    let old = find(disk, name, None)?;
    if old.is_some() && !replace {
        return Err(EXISTS);
    }
    disk_write::store(&mut disk.data, name, kind, data, old.as_ref())?;
    disk.changed = true;
    Ok(OK)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::Kind;

    /// An empty formatted image.
    pub fn blank(kind: Kind) -> Vec<u8> {
        let (size, tracks) = match kind {
            Kind::D64 => (174848, 35),
            Kind::D71 => (349696, 70),
            Kind::D81 => (819200, 80),
        };
        let mut data = vec![0; size];
        let at = |t, s| offset(kind, tracks, t, s).unwrap();
        for track in 1..=tracks {
            let sectors = crate::disk::sectors_in_track(kind, track);
            let (count, bits) = match (kind, track) {
                (Kind::D81, 1..=40) => (at(40, 1) + 10 + usize::from(track) * 6, 0),
                (Kind::D81, _) => (at(40, 2) + 10 + usize::from(track - 40) * 6, 0),
                (_, 1..=35) => (at(18, 0) + usize::from(track) * 4, 0),
                _ => {
                    let i = usize::from(track - 36);
                    (at(18, 0) + 0xdd + i, at(53, 0) + i * 3)
                }
            };
            let bits = if bits == 0 { count + 1 } else { bits };
            data[count] = sectors;
            for s in 0..sectors {
                data[bits + usize::from(s / 8)] |= 1 << (s % 8);
            }
        }
        let directory = if kind == Kind::D81 {
            at(40, 3)
        } else {
            data[at(18, 0) + 3] = 0x80;
            data[at(18, 0) + 4 + 17 * 4 + 1] &= !3; // the BAM and the directory
            data[at(18, 0) + 4 + 17 * 4] -= 2;
            at(18, 1)
        };
        data[directory + 1] = 0xff;
        if kind == Kind::D81 {
            let at = at(40, 1) + 10 + 40 * 6;
            data[at] -= 4;
            data[at + 1] &= !15;
        }
        data
    }

    fn disk(kind: Kind) -> Disk {
        Disk::new("x".into(), blank(kind), true).unwrap()
    }

    fn send(drive: &mut Drive, disks: &mut [Disk], channel: u8, bytes: &[u8]) {
        for &b in bytes {
            assert_eq!(drive.write(disks, 0, channel, b), 0);
        }
    }

    fn receive(drive: &mut Drive, disks: &mut [Disk], channel: u8) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let (byte, status) = drive.read(disks, 0, channel);
            if status == NOTHING {
                return out;
            }
            out.push(byte);
            if status == END {
                return out;
            }
        }
    }

    #[test]
    fn files_come_back_and_space_is_freed() {
        for kind in [Kind::D64, Kind::D71, Kind::D81] {
            let mut disks = [disk(kind)];
            let empty = disks[0].free();
            let mut drive = Drive::default();
            // Enough files for a second sector of the directory.
            let file = |i: usize| -> Vec<u8> { (0..i * 700 + 1).map(|b| (b * i) as u8).collect() };
            for i in 0..20 {
                assert!(drive.save(&mut disks[0], format!("FILE{i}").as_bytes(), &file(i)));
            }
            for i in 0..20 {
                let name = format!("FILE{i}");
                assert!(drive.open(&mut disks, 0, 2, name.as_bytes()));
                assert_eq!(receive(&mut drive, &mut disks, 2), file(i));
            }
            let used: usize = (0..20).map(|i| file(i).len().div_ceil(254)).sum();
            assert_eq!(disks[0].free(), empty - used);
            assert!(drive.save(&mut disks[0], b"@:FILE19", b"ab"));
            assert!(drive.open(&mut disks, 0, 15, b"S0:FILE*"));
            assert_eq!(drive.status(), "01,FILES SCRATCHED,20,00");
            assert_eq!(disks[0].free(), empty);
        }
    }

    #[test]
    fn a_full_disk_stays_as_it_was() {
        let mut disk = disk(Kind::D64);
        let mut drive = Drive::default();
        let half = vec![1; 254 * 400];
        assert!(drive.save(&mut disk, b"ONE", &half));
        let before = disk.data.clone();
        assert!(!drive.save(&mut disk, b"TWO", &half));
        assert_eq!(drive.status(), "72,DISK FULL,00,00");
        assert!(disk.data == before);
        assert!(drive.save(&mut disk, b"@:ONE", &half)); // its own blocks count as free
        assert!(drive.save(&mut disk, b"REST", &vec![2; 254 * 264]));
        assert_eq!(disk.free(), 0);
    }

    #[test]
    fn sequential_files_and_status() {
        let mut disks = [disk(Kind::D64)];
        let mut drive = Drive::default();
        assert_eq!(receive(&mut drive, &mut disks, 15)[..3], *b"73,");
        assert!(drive.open(&mut disks, 0, 2, b"0:NOTES,S,W"));
        send(&mut drive, &mut disks, 2, b"HELLO\r");
        assert!(drive.close(&mut disks, 0, 2));
        assert!(drive.open(&mut disks, 0, 3, b"NOTES,S,A"));
        send(&mut drive, &mut disks, 3, b"MORE");
        assert!(drive.close(&mut disks, 0, 3));
        assert!(drive.open(&mut disks, 0, 2, b"NOTES,S,R"));
        assert_eq!(receive(&mut drive, &mut disks, 2), b"HELLO\rMORE");
        assert_eq!(drive.read(&mut disks, 0, 2).1, NOTHING);

        assert!(!drive.open(&mut disks, 0, 2, b"NOTES,S,W"));
        assert_eq!(
            receive(&mut drive, &mut disks, 15),
            b"63,FILE EXISTS,00,00\r"
        );
        assert_eq!(receive(&mut drive, &mut disks, 15), b"00, OK,00,00\r");
        assert!(!drive.open(&mut disks, 0, 2, b"NOTES,P,R"));
        assert_eq!(drive.write(&mut disks, 0, 2, 1), REFUSED);

        send(&mut drive, &mut disks, 15, b"R:LETTER=NOTES\r");
        assert_eq!(drive.status(), "00, OK,00,00");
        assert!(drive.open(&mut disks, 0, 2, b"$"));
        let list = receive(&mut drive, &mut disks, 2);
        assert!(list.windows(8).any(|w| w == b"\"LETTER\""));
        send(&mut drive, &mut disks, 15, b"M-R\x00\x03"); // starts when the status is read
        assert_eq!(receive(&mut drive, &mut disks, 15)[..3], *b"31,");
    }

    #[test]
    fn blocks() {
        let mut disks = [disk(Kind::D64)];
        let mut drive = Drive::default();
        assert!(drive.open(&mut disks, 0, 5, b"#"));
        send(&mut drive, &mut disks, 5, b"DATA");
        send(&mut drive, &mut disks, 15, b"U2:5 0 1 3\r");
        send(&mut drive, &mut disks, 15, b"U1 5,0,1,3\r");
        send(&mut drive, &mut disks, 15, b"B-P:5,1\r");
        assert_eq!(drive.read(&mut disks, 0, 5), (b'A', 0));
        send(&mut drive, &mut disks, 15, b"U1:5 0 36 0\r");
        assert_eq!(drive.status(), "66,ILLEGAL TRACK OR SECTOR,36,00");
        send(&mut drive, &mut disks, 15, b"U1:6 0 1 0\r");
        assert_eq!(drive.status(), "70,NO CHANNEL,00,00");
    }

    #[test]
    fn a_protected_disk_never_changes() {
        let mut disk = disk(Kind::D64);
        assert!(Drive::default().save(&mut disk, b"A", b"abc"));
        disk.writable = false;
        disk.changed = false;
        let before = disk.data.clone();
        let mut disks = [disk];
        let mut drive = Drive::default();
        assert!(!drive.save(&mut disks[0], b"@:A", b"x"));
        assert!(!drive.open(&mut disks, 0, 2, b"B,S,W"));
        assert!(drive.open(&mut disks, 0, 5, b"#"));
        for command in [&b"S:A"[..], b"R:B=A", b"U2 5 0 1 0"] {
            assert!(!drive.open(&mut disks, 0, 15, command));
            assert_eq!(drive.status(), "26,WRITE PROTECT ON,00,00");
        }
        assert!(disks[0].data == before && !disks[0].changed);
    }
}
