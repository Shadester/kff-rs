//! Changes to D64, D71 and D81 images: saving, deleting and renaming files.

use crate::disk::{offset, sectors_in_track, Entry, Image, Kind};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Full,
    /// The image is damaged where it has to change.
    Damaged,
}

type Result<T> = std::result::Result<T, Refusal>;

/// Where the number of free blocks of a track is, and its bitmap.
struct Map {
    count: usize,
    bits: usize,
}

struct Editor<'a> {
    data: &'a mut [u8],
    kind: Kind,
    tracks: u8,
}

/// The track of the directory, and its first sector.
fn directory(kind: Kind) -> (u8, u8) {
    match kind {
        Kind::D81 => (40, 3),
        _ => (18, 1),
    }
}

impl<'a> Editor<'a> {
    fn new(data: &'a mut [u8]) -> Result<Self> {
        let image = Image::parse(data).map_err(|_| Refusal::Damaged)?;
        let double = image
            .sector(18, 0)
            .is_ok_and(|bam| image.kind == Kind::D71 && bam[3] & 0x80 != 0);
        let kind = image.kind;
        // The drive only uses 35 tracks of a D64, also if there are more.
        let tracks = match kind {
            Kind::D81 => 80,
            Kind::D71 if double => 70,
            _ => 35,
        };
        Ok(Editor { data, kind, tracks })
    }

    fn at(&self, track: u8, sector: u8) -> Result<usize> {
        // Files may be on the tracks after the ones that the drive uses.
        let tracks = self.tracks.max(40);
        offset(self.kind, tracks, track, sector)
            .filter(|&at| at + 256 <= self.data.len())
            .ok_or(Refusal::Damaged)
    }

    fn map(&self, track: u8) -> Option<Map> {
        let sector = |t, s| self.at(t, s).ok();
        let i = usize::from(track.checked_sub(1)?);
        if track > self.tracks {
            return None;
        }
        Some(match self.kind {
            Kind::D81 => {
                let at = sector(40, if i < 40 { 1 } else { 2 })? + 0x10 + i % 40 * 6;
                Map {
                    count: at,
                    bits: at + 1,
                }
            }
            _ if i >= 35 => Map {
                count: sector(18, 0)? + 0xdd + i - 35,
                bits: sector(53, 0)? + (i - 35) * 3,
            },
            _ => {
                let at = sector(18, 0)? + 4 + i * 4;
                Map {
                    count: at,
                    bits: at + 1,
                }
            }
        })
    }

    fn is_free(&self, track: u8, sector: u8) -> bool {
        self.map(track)
            .is_some_and(|m| self.data[m.bits + usize::from(sector / 8)] & (1 << (sector % 8)) != 0)
    }

    fn mark(&mut self, track: u8, sector: u8, free: bool) {
        let Some(map) = self.map(track) else { return };
        if self.is_free(track, sector) == free {
            return;
        }
        self.data[map.bits + usize::from(sector / 8)] ^= 1 << (sector % 8);
        let count = &mut self.data[map.count];
        *count = if free {
            count.saturating_add(1)
        } else {
            count.saturating_sub(1)
        };
    }

    /// A free sector of this track, `step` after `sector` if possible.
    fn free_in(&self, track: u8, sector: u8, step: u8) -> Option<u8> {
        let sectors = sectors_in_track(self.kind, track);
        (0..sectors)
            .map(|i| (sector + step + i) % sectors)
            .find(|&s| self.is_free(track, s))
    }

    /// Takes a block for a file, near the last one or else near the directory.
    fn take(&mut self, last: Option<(u8, u8)>) -> Result<(u8, u8)> {
        let step = match self.kind {
            Kind::D64 => 10,
            Kind::D71 => 6,
            Kind::D81 => 1,
        };
        let here = last.and_then(|(t, s)| Some((t, self.free_in(t, s, step)?)));
        let found = here.or_else(|| {
            let (middle, _) = directory(self.kind);
            let mut tracks: Vec<u8> = (1..=self.tracks)
                .filter(|&t| t != middle && !(self.kind == Kind::D71 && t == 53))
                .collect();
            tracks.sort_by_key(|&t| (t.abs_diff(middle), t));
            tracks
                .into_iter()
                .find_map(|t| Some((t, self.free_in(t, 0, 0)?)))
        });
        let (track, sector) = found.ok_or(Refusal::Full)?;
        self.mark(track, sector, false);
        Ok((track, sector))
    }

    /// Gives the blocks of a file back.
    fn release(&mut self, mut track: u8, mut sector: u8) {
        let mut seen = HashSet::new();
        while track != 0 && seen.insert((track, sector)) {
            let Ok(at) = self.at(track, sector) else {
                return;
            };
            self.mark(track, sector, true);
            (track, sector) = (self.data[at], self.data[at + 1]);
        }
    }

    /// The places of the directory entries, and the last sector.
    fn slots(&self) -> Result<(Vec<usize>, (u8, u8))> {
        let (mut track, mut sector) = directory(self.kind);
        let mut seen = HashSet::new();
        let mut slots = Vec::new();
        loop {
            if !seen.insert((track, sector)) {
                return Err(Refusal::Damaged);
            }
            let at = self.at(track, sector)?;
            slots.extend((0..8).map(|i| at + i * 32));
            if self.data[at] == 0 {
                return Ok((slots, (track, sector)));
            }
            (track, sector) = (self.data[at], self.data[at + 1]);
        }
    }

    /// The directory entry with this name.
    fn find(&self, entry: &Entry) -> Result<usize> {
        let same = |&at: &usize| {
            let e = &self.data[at..at + 32];
            e[2] == entry.type_byte
                && [e[3], e[4]] == [entry.track, entry.sector]
                && e[5..21] == entry.name
        };
        self.slots()?
            .0
            .into_iter()
            .find(same)
            .ok_or(Refusal::Damaged)
    }

    fn empty_slot(&mut self) -> Result<usize> {
        let (slots, (track, sector)) = self.slots()?;
        if let Some(at) = slots.into_iter().find(|&at| self.data[at + 2] == 0) {
            return Ok(at);
        }
        let step = if self.kind == Kind::D81 { 1 } else { 3 };
        let next = self.free_in(track, sector, step).ok_or(Refusal::Full)?;
        self.mark(track, next, false);
        let last = self.at(track, sector)?;
        self.data[last..last + 2].copy_from_slice(&[track, next]);
        let at = self.at(track, next)?;
        self.data[at..at + 256].fill(0);
        self.data[at + 1] = 0xff;
        Ok(at)
    }
}

/// Changes a copy, so that a disk that gets full stays as it was.
fn edit(data: &mut Vec<u8>, change: impl FnOnce(&mut Editor) -> Result<()>) -> Result<()> {
    let mut copy = data.clone();
    change(&mut Editor::new(&mut copy)?)?;
    *data = copy;
    Ok(())
}

/// Stores a file, in the place of `old` if there is one.
pub fn store(
    data: &mut Vec<u8>,
    name: &[u8],
    file_type: u8,
    contents: &[u8],
    old: Option<&Entry>,
) -> Result<()> {
    edit(data, |disk| {
        let slot = match old {
            Some(entry) => {
                let slot = disk.find(entry)?;
                disk.release(entry.track, entry.sector);
                slot
            }
            None => disk.empty_slot()?,
        };
        // A drive stores at least one byte.
        let contents = if contents.is_empty() { b"\r" } else { contents };
        let parts: Vec<&[u8]> = contents.chunks(254).collect();
        let first = disk.take(None)?;
        let mut place = first;
        for (i, part) in parts.iter().enumerate() {
            let at = disk.at(place.0, place.1)?;
            let next = if i + 1 < parts.len() {
                disk.take(Some(place))?
            } else {
                (0, part.len() as u8 + 1)
            };
            let block = &mut disk.data[at..at + 256];
            block.fill(0);
            block[..2].copy_from_slice(&[next.0, next.1]);
            block[2..2 + part.len()].copy_from_slice(part);
            place = next;
        }
        let entry = &mut disk.data[slot + 2..slot + 32];
        entry.fill(0);
        entry[..3].copy_from_slice(&[0x80 | file_type, first.0, first.1]);
        entry[3..19].fill(0xa0);
        let length = name.len().min(16);
        entry[3..3 + length].copy_from_slice(&name[..length]);
        entry[28..].copy_from_slice(&(parts.len() as u16).to_le_bytes());
        Ok(())
    })
}

pub fn delete(data: &mut Vec<u8>, entry: &Entry) -> Result<()> {
    edit(data, |disk| {
        let slot = disk.find(entry)?;
        disk.data[slot + 2] = 0;
        disk.release(entry.track, entry.sector);
        Ok(())
    })
}

pub fn rename(data: &mut Vec<u8>, entry: &Entry, name: &[u8]) -> Result<()> {
    edit(data, |disk| {
        let slot = disk.find(entry)?;
        let length = name.len().min(16);
        disk.data[slot + 5..slot + 21].fill(0xa0);
        disk.data[slot + 5..slot + 5 + length].copy_from_slice(&name[..length]);
        Ok(())
    })
}
