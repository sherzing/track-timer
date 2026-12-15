//! Write-once store for original files. Bytes are never modified after they land:
//! temp file → write → fsync → verify SHA-256 → rename into place → fsync directory.
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct RawStore {
    root: PathBuf,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

impl RawStore {
    pub fn open(root: impl Into<PathBuf>) -> io::Result<RawStore> {
        let root = root.into();
        fs::create_dir_all(root.join("tmp"))?;
        Ok(RawStore { root })
    }

    pub fn path_of(&self, sha: &str) -> PathBuf {
        self.root.join(&sha[..2]).join(sha)
    }

    /// Store bytes; returns their SHA-256. Idempotent: an existing file with the right hash is kept.
    /// An existing file with a *wrong* hash is never overwritten: that is reported as an error.
    pub fn put(&self, bytes: &[u8]) -> io::Result<String> {
        let sha = sha256_hex(bytes);
        let dest = self.path_of(&sha);
        if dest.exists() {
            return match self.verify(&sha)? {
                true => Ok(sha),
                false => Err(io::Error::other(format!(
                    "stored file {sha} is damaged; refusing to overwrite it"
                ))),
            };
        }
        let dir = dest.parent().unwrap();
        fs::create_dir_all(dir)?;
        let tmp = self
            .root
            .join("tmp")
            .join(format!("{sha}.{}", std::process::id()));
        {
            let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        if sha256_file(&tmp)? != sha {
            let _ = fs::remove_file(&tmp);
            return Err(io::Error::other(
                "write verification failed (hash mismatch); nothing stored",
            ));
        }
        fs::rename(&tmp, &dest)?;
        File::open(dir)?.sync_all()?;
        crash_point("after_raw_write");
        Ok(sha)
    }

    /// Read and verify. Errors if the file is missing or its hash no longer matches.
    pub fn get(&self, sha: &str) -> io::Result<Vec<u8>> {
        let mut b = Vec::new();
        File::open(self.path_of(sha))?.read_to_end(&mut b)?;
        if sha256_hex(&b) != sha {
            return Err(io::Error::other(format!(
                "stored file {sha} is damaged (hash mismatch)"
            )));
        }
        Ok(b)
    }

    pub fn verify(&self, sha: &str) -> io::Result<bool> {
        Ok(sha256_file(&self.path_of(sha))? == sha)
    }

    /// Only used when the user empties the trash.
    pub fn remove(&self, sha: &str) -> io::Result<()> {
        match fs::remove_file(self.path_of(sha)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }

    /// All stored hashes (file names), for integrity checks.
    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        for d in fs::read_dir(&self.root)? {
            let d = d?;
            let name = d.file_name().to_string_lossy().to_string();
            if name.len() != 2 || !d.file_type()?.is_dir() {
                continue;
            }
            for f in fs::read_dir(d.path())? {
                out.push(f?.file_name().to_string_lossy().to_string());
            }
        }
        out.sort();
        Ok(out)
    }
}

pub fn sha256_file(p: &Path) -> io::Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Test hook for the crash tests (spec check 15): `TT_CRASH_AT=<name>` aborts the process
/// (no destructors, no flushing) when execution reaches that point.
pub fn crash_point(name: &str) {
    if std::env::var("TT_CRASH_AT").is_ok_and(|v| v == name) {
        eprintln!("TT_CRASH_AT={name}: aborting");
        std::process::abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn put_is_write_once_and_verified() {
        let d = tempfile::tempdir().unwrap();
        let s = RawStore::open(d.path().join("raw")).unwrap();
        let sha = s.put(b"hello").unwrap();
        assert_eq!(s.get(&sha).unwrap(), b"hello");
        assert_eq!(s.put(b"hello").unwrap(), sha); // idempotent
        // damage it: get must refuse, put must not overwrite
        fs::write(s.path_of(&sha), b"HELLO").unwrap();
        assert!(s.get(&sha).is_err());
        assert!(s.put(b"hello").is_err());
        assert_eq!(fs::read(s.path_of(&sha)).unwrap(), b"HELLO");
        assert_eq!(s.list().unwrap(), vec![sha]);
    }
}
