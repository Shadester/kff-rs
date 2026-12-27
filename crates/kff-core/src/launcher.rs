//! Protocol of the launcher built into the cartridge (EasyFlash 3 style).

use crate::formats::{self, Program};
use crate::{Error, Event, Port, Report, Result};
use std::time::Duration;

const MAX_WAITS: usize = 100;
/// What the launcher needs to load a byte, measured.
const BYTE_CYCLES: usize = 41;

const NOT_ANSWERING: &str = "no reply from the launcher. USB is only active while the launcher \
     shows on the C64 (or after `Load`/F7); try `kff reset`";

/// Erasing a part of the flash memory takes some seconds, and no data moves meanwhile.
const ERASE: Duration = Duration::from_secs(15);

const NO_CRT: &str = "this firmware does not take CRT files over USB; it needs a newer \
     build of Kung Fu Flash v1.55L. Copy the file to the SD card instead";

/// Sends a cartridge image, which the firmware starts. It keeps the first 64 KB in RAM and
/// writes the rest to its flash memory, unless that has the same data already. After this the
/// USB port is off. Firmware that cannot do it passes the command on to the launcher, which
/// answers `ETYP`.
pub async fn send_crt<P: Port>(
    port: &mut P,
    data: &[u8],
    timeout: Duration,
    report: &mut Report<'_>,
) -> Result<()> {
    formats::check_crt(data)?;
    let start = Some(timeout);
    let timeout = Some(timeout.max(ERASE));
    // One write, as the firmware expects the command in one USB packet.
    port.write_all(b"EFSTART:CRT\0", start).await?;
    match port.read_byte(start, "reply").await {
        Ok(b'C') => {}
        Ok(b'E') => {
            let mut rest = [0; 4];
            port.read_exact(&mut rest, start, "reply").await?;
            return Err(Error::Protocol(match &rest {
                b"TYP\0" => NO_CRT.into(),
                _ => "unexpected launcher reply".into(),
            }));
        }
        Ok(b) => {
            return Err(Error::Protocol(format!(
                "unexpected launcher reply {b:#04x}"
            )))
        }
        Err(Error::Timeout(_)) => return Err(Error::Timeout(NOT_ANSWERING.into())),
        Err(e) => return Err(e),
    }

    // The reserved bytes tell the firmware what its flash memory must have. If it has that, it
    // answers `S` and takes a file without that part. Older firmware ignores these bytes.
    let flash = formats::crt_flash(data);
    let mut reserved = [0; 5];
    if let Some(flash) = &flash {
        reserved[0] = flash.banks;
        reserved[1..].copy_from_slice(&flash.crc.to_le_bytes());
    }
    let mut data = data;
    let mut reply = send_crt_header(port, data, reserved, timeout).await?;
    if let (b'S', Some(flash)) = (reply, &flash) {
        data = &flash.ram_only;
        reply = send_crt_header(port, data, [0; 5], timeout).await?;
    }
    let (header, chips) = data.split_at(formats::CRT_HEADER);
    if reply != b'C' {
        return Err(Error::Protocol(format!(
            "the firmware does not support this type of cartridge ({})",
            u16::from_be_bytes([header[0x16], header[0x17]])
        )));
    }

    let mut done = header.len();
    for part in chips.chunks(4096) {
        port.write_all(part, timeout).await?;
        done += part.len();
        report(Event::Progress {
            done,
            total: data.len(),
        });
    }
    if port.read_byte(timeout, "result").await? != b'C' {
        return Err(Error::Protocol(
            "the cartridge could not use this CRT file".into(),
        ));
    }
    Ok(())
}

/// Sends the size and the header of a CRT file, and returns the answer.
async fn send_crt_header<P: Port>(
    port: &mut P,
    data: &[u8],
    reserved: [u8; 5],
    timeout: Option<Duration>,
) -> Result<u8> {
    let mut first = (data.len() as u32).to_le_bytes().to_vec();
    first.extend_from_slice(&data[..formats::CRT_HEADER]);
    first[4 + 0x1b..4 + 0x20].copy_from_slice(&reserved);
    port.write_all(&first, timeout).await?;
    port.read_byte(timeout, "reply").await
}

/// Sends a program to the launcher, which loads and runs it.
pub async fn send_prg<P: Port>(
    port: &mut P,
    program: &Program,
    timeout: Duration,
    report: &mut Report<'_>,
) -> Result<()> {
    let timeout = Some(timeout);
    let mut waits = 0;
    loop {
        port.write_all(b"EFSTART:PRG\0", timeout).await?;
        let mut reply = [0; 5];
        port.read_exact(&mut reply, timeout, "reply")
            .await
            .map_err(|e| match e {
                Error::Timeout(_) => Error::Timeout(NOT_ANSWERING.into()),
                e => e,
            })?;
        match &reply[..4] {
            b"LOAD" => break,
            b"WAIT" if waits < MAX_WAITS => {
                waits += 1;
                report(Event::Waiting("launcher is busy"));
            }
            b"ETYP" => {
                return Err(Error::Protocol(
                    "the launcher rejected the file type".into(),
                ))
            }
            _ => {
                return Err(Error::Protocol(format!(
                    "unexpected launcher reply {:?}",
                    String::from_utf8_lossy(&reply)
                )))
            }
        }
    }

    // The C64 asks for chunks; a request for 0 bytes closes the file.
    let data = &program.data;
    let mut sent = 0;
    loop {
        let mut request = [0; 2];
        port.read_exact(&mut request, timeout, "data request")
            .await?;
        let request = u16::from_le_bytes(request) as usize;
        if request == 0 {
            break;
        }
        let n = request.min(data.len() - sent);
        port.write_all(&(n as u16).to_le_bytes(), timeout).await?;
        port.write_paced(&data[sent..sent + n], n * BYTE_CYCLES, timeout)
            .await?;
        sent += n;
        report(Event::Progress {
            done: sent,
            total: data.len(),
        });
        if n == 0 {
            break;
        }
    }
    if sent < data.len() {
        return Err(Error::Protocol(format!(
            "the C64 stopped after {sent} of {} bytes",
            data.len()
        )));
    }
    Ok(())
}
