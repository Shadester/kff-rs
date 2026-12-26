//! Gets `ef3usb.prg`, the helper for disks and tapes. Its authors give no license, so it is
//! not part of this program: it is downloaded from upstream once and then kept.

use kff_core::{Error, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

// The pinned commit and hash make sure that the C64 only ever gets this exact file. They are
// in `web/app.js` too.
const URL: &str = "https://codeberg.org/api/v1/repos/KimJorgensen/KungFuFlash/raw/3rd_party/ef3utils/ef3usb.prg?ref=c531db3779295cda2582294aabb6c3ff654b1e48";
const SHA256: &str = "521370467c1b6dd31a6cf5845e93c15946eb3593135e8056d6d3f8b6cb2ad391";

fn genuine(data: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(data)) == SHA256
}

fn cache() -> Option<PathBuf> {
    let (variable, folder) = if cfg!(windows) {
        ("LOCALAPPDATA", "kff")
    } else {
        ("HOME", ".cache/kff")
    };
    let base = std::env::var_os(variable).filter(|v| !v.is_empty())?;
    Some(PathBuf::from(base).join(folder).join("ef3usb.prg"))
}

pub fn program() -> Result<Vec<u8>> {
    let cache = cache();
    let kept = cache.as_ref().and_then(|path| fs::read(path).ok());
    if let Some(data) = kept.filter(|data| genuine(data)) {
        return Ok(data);
    }
    eprintln!("downloading the ef3usb helper from codeberg.org");
    let failed = |why: &str| {
        Error::Io(format!(
            "cannot download the helper: {why}. Get ef3usb.prg yourself and run \
             `kff helper ef3usb.prg`, then this command again:\n{URL}"
        ))
    };
    // curl is part of macOS, Windows and most Linux systems.
    let out = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "20", URL])
        .output()
        .map_err(|e| failed(&format!("curl: {e}")))?;
    if !out.status.success() {
        return Err(failed(String::from_utf8_lossy(&out.stderr).trim()));
    }
    if !genuine(&out.stdout) {
        return Err(failed("it is not the expected file"));
    }
    if let Some(path) = cache {
        // Without a copy the next time only needs another download.
        let _ = path.parent().map(fs::create_dir_all);
        let _ = fs::write(path, &out.stdout);
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_page_uses_the_same_file() {
        let page = include_str!("../../../web/app.js");
        assert!(page.contains(SHA256));
        assert!(page.contains(URL.split_once("?ref=").unwrap().1));
        assert!(!genuine(b"something else"));
    }
}
