//! Files carried at the end of the exe: the chatbot and its model. They are
//! written out the first time the chat is used.
//!
//! Layout: exe, every file one after another, a JSON list of names and sizes,
//! the list's length as 8 bytes, then the mark.
use std::{fs::{self, File}, io::{self, copy, BufWriter, Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}};

const MARK: &[u8; 16] = b"STARLIGHT-PACK-1";

pub struct Pack {
    exe: PathBuf,
    from: u64,
    files: Vec<(String, u64)>,
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

impl Pack {
    /// None if this exe carries nothing, or was cut short while downloading.
    pub fn of(exe: &Path) -> Option<Pack> {
        let mut f = File::open(exe).ok()?;
        let end = f.seek(SeekFrom::End(0)).ok()?;
        f.seek(SeekFrom::Start(end.checked_sub(24)?)).ok()?;
        let mut tail = [0; 24];
        f.read_exact(&mut tail).ok()?;
        if &tail[8..] != MARK {
            return None;
        }
        let long = u64::from_le_bytes(tail[..8].try_into().ok()?);
        let list = end.checked_sub(24)?.checked_sub(long).filter(|_| long < 1 << 20)?;
        f.seek(SeekFrom::Start(list)).ok()?;
        let mut json = vec![0; long as usize];
        f.read_exact(&mut json).ok()?;
        let files: Vec<(String, u64)> = serde_json::from_slice(&json).ok()?;
        // Plain file names only, so nothing can land outside the folder.
        if files.iter().any(|(n, _)| n.is_empty() || n.contains(['/', '\\', ':']) || n.starts_with('.')) {
            return None;
        }
        let from = list.checked_sub(files.iter().map(|f| f.1).sum())?;
        Some(Pack { exe: exe.into(), from, files })
    }

    /// Where the files go. A different chatbot gets a different folder.
    pub fn folder(&self) -> PathBuf {
        let mut h = 0xcbf29ce484222325u64;
        for (n, s) in &self.files {
            for b in n.bytes().chain(s.to_le_bytes()) {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        base.join("Starlight").join(format!("chatbot-{h:016x}"))
    }

    /// Writes the files to `to` unless they're already there.
    pub fn unpack(&self, to: &Path, mut progress: impl FnMut(f32)) -> io::Result<()> {
        let there = |n: &str, size: u64| fs::metadata(to.join(n)).is_ok_and(|m| m.len() == size);
        fs::create_dir_all(to)?;
        let all: u64 = self.files.iter().map(|f| f.1).sum();
        let (mut f, mut at, mut done) = (File::open(&self.exe)?, self.from, 0u64);
        for (name, size) in &self.files {
            if !there(name, *size) {
                f.seek(SeekFrom::Start(at))?;
                // Under another name until it's whole, so a half-written file is never used.
                let part = to.join(format!("{name}.part"));
                let mut out = BufWriter::new(File::create(&part)?);
                let mut left = *size;
                while left > 0 {
                    let n = copy(&mut (&mut f).take(left.min(8 << 20)), &mut out)?;
                    if n == 0 {
                        return Err(bad("the exe is cut short"));
                    }
                    left -= n;
                    progress((done + size - left) as f32 / all as f32);
                }
                out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
                fs::rename(part, to.join(name))?;
            }
            at += size;
            done += size;
        }
        Ok(())
    }
}

/// Makes `out` from `exe` and every file in `dir`.
pub fn pack(exe: &Path, dir: &Path, out: &Path) -> io::Result<()> {
    let mut names: Vec<String> = fs::read_dir(dir)?.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    names.sort();
    let mut o = BufWriter::new(File::create(out)?);
    copy(&mut File::open(exe)?, &mut o)?;
    let mut files = vec![];
    for n in names {
        let size = copy(&mut File::open(dir.join(&n))?, &mut o)?;
        files.push((n, size));
    }
    let list = serde_json::to_vec(&files)?;
    o.write_all(&list)?;
    o.write_all(&(list.len() as u64).to_le_bytes())?;
    o.write_all(MARK)?;
    o.flush()?;
    if o.get_ref().metadata()?.len() >= 1 << 32 {
        return Err(bad("Windows can't run an exe of 4 GB or more"));
    }
    Ok(())
}
