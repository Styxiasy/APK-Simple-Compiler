//! ZIP reading and writing tailored to APKs.
//!
//! Writing preserves raw compressed data for untouched entries (no
//! recompression), keeps STORED entries stored, and pads the local extra
//! field so STORED data lands on a 4-byte boundary (4096 for native
//! libraries), which is what zipalign does and what Android requires for
//! mmap'd entries.
//!
//! قراءة ملفات ZIP وكتابتها بما يناسب ملفات APK: الحفاظ على البيانات المضغوطة
//! للمداخل غير المعدَّلة، ومحاذاة مداخل STORED كما يفعل zipalign.

use anyhow::{bail, Context, Result};
use std::io::Write;

const EOCD_SIG: u32 = 0x0605_4b50;
const CD_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;

pub const METHOD_STORED: u16 = 0;
pub const METHOD_DEFLATE: u16 = 8;

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub crc32: u32,
    pub comp_size: u32,
    pub uncomp_size: u32,
    pub local_offset: u32,
}

pub struct ZipFile {
    pub data: Vec<u8>,
    pub entries: Vec<ZipEntry>,
}

fn rd16(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
fn rd32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

pub fn parse(data: Vec<u8>) -> Result<ZipFile> {
    // Find EOCD: scan the last 64KB+22 bytes from the end.
    let tail_start = data.len().saturating_sub(65557 + 22);
    let mut eocd = None;
    for i in (tail_start..data.len().saturating_sub(3)).rev() {
        if rd32(&data, i) == EOCD_SIG {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.context("not a zip file: end-of-central-directory not found")?;
    if eocd + 22 > data.len() {
        bail!("truncated end-of-central-directory");
    }
    let count = rd16(&data, eocd + 10) as usize;
    let cd_offset = rd32(&data, eocd + 16) as usize;

    let mut entries = Vec::with_capacity(count);
    let mut p = cd_offset;
    for _ in 0..count {
        if p.checked_add(46).map_or(true, |end| end > data.len()) || rd32(&data, p) != CD_SIG {
            bail!("corrupt central directory at offset {p}");
        }
        let name_len = rd16(&data, p + 28) as usize;
        let extra_len = rd16(&data, p + 30) as usize;
        let comment_len = rd16(&data, p + 32) as usize;
        let name_start = p + 46;
        let name_end = name_start
            .checked_add(name_len)
            .context("bad entry name length")?;
        // The whole entry record must sit inside the file, so no length read
        // from an untrusted archive can make a slice panic.
        let next = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .context("bad entry size")?;
        if next > data.len() {
            bail!("corrupt central directory at offset {p}: entry runs past end of file");
        }
        let name_bytes = &data[name_start..name_end];
        entries.push(ZipEntry {
            name: String::from_utf8_lossy(name_bytes).into_owned(),
            method: rd16(&data, p + 10),
            crc32: rd32(&data, p + 16),
            comp_size: rd32(&data, p + 20),
            uncomp_size: rd32(&data, p + 24),
            local_offset: rd32(&data, p + 42),
        });
        p = next;
    }
    Ok(ZipFile { data, entries })
}

impl ZipFile {
    fn data_start(&self, e: &ZipEntry) -> Result<usize> {
        let o = e.local_offset as usize;
        let header_end = o.checked_add(30).context("bad local header offset")?;
        if header_end > self.data.len() || rd32(&self.data, o) != LFH_SIG {
            bail!("bad local header for {}", e.name);
        }
        let name_len = rd16(&self.data, o + 26) as usize;
        let extra_len = rd16(&self.data, o + 28) as usize;
        let s = header_end
            .checked_add(name_len)
            .and_then(|v| v.checked_add(extra_len))
            .context("bad local header size")?;
        if s > self.data.len() {
            bail!("local header runs past end of file for {}", e.name);
        }
        Ok(s)
    }

    pub fn raw_compressed(&self, e: &ZipEntry) -> Result<Vec<u8>> {
        let s = self.data_start(e)?;
        let end = s.checked_add(e.comp_size as usize).context("bad entry size")?;
        if end > self.data.len() {
            bail!("truncated data for {}", e.name);
        }
        Ok(self.data[s..end].to_vec())
    }

    pub fn uncompressed(&self, e: &ZipEntry) -> Result<Vec<u8>> {
        let raw = self.raw_compressed(e)?;
        match e.method {
            METHOD_STORED => Ok(raw),
            METHOD_DEFLATE => {
                use std::io::Read;
                let declared = e.uncomp_size as usize;
                // Never size an allocation from the archive's own number: a
                // hostile entry could claim 4 GB. Grow as data arrives and
                // stop one byte past the declared size.
                let mut out = Vec::with_capacity(declared.min(1 << 20));
                let mut d =
                    flate2::read::DeflateDecoder::new(&raw[..]).take(declared as u64 + 1);
                d.read_to_end(&mut out)
                    .with_context(|| format!("inflate failed for {}", e.name))?;
                if out.len() != declared {
                    bail!(
                        "entry {} does not match its declared size ({} read, {} declared)",
                        e.name,
                        out.len(),
                        declared
                    );
                }
                Ok(out)
            }
            m => bail!("entry {} uses unsupported compression method {m}", e.name),
        }
    }
}

/// Where the bytes of an output entry come from.
pub enum Source {
    /// Copy compressed bytes through unchanged (crc/sizes already known).
    Raw {
        method: u16,
        crc32: u32,
        comp: Vec<u8>,
        uncomp_size: u32,
    },
    /// Fresh uncompressed bytes; we deflate them (unless `force_stored`).
    Bytes(Vec<u8>),
}

pub struct OutEntry {
    pub name: String,
    pub source: Source,
    pub force_stored: bool,
}

fn alignment_for(name: &str) -> usize {
    if name.ends_with(".so") {
        4096
    } else {
        4
    }
}

struct Pending {
    name: String,
    method: u16,
    crc32: u32,
    comp: Vec<u8>,
    uncomp_size: u32,
    stored: bool,
}

/// Serialize entries into a complete zip (stored entries aligned).
pub fn write(entries: Vec<OutEntry>) -> Result<Vec<u8>> {
    let mut pend: Vec<Pending> = Vec::with_capacity(entries.len());
    for e in entries {
        let (method, crc32, comp, uncomp_size, stored) = match e.source {
            Source::Raw {
                method,
                crc32,
                comp,
                uncomp_size,
            } => (method, crc32, comp, uncomp_size, method == METHOD_STORED),
            Source::Bytes(bytes) => {
                let crc32 = crc32fast::hash(&bytes);
                if e.force_stored {
                    let n = bytes.len();
                    (METHOD_STORED, crc32, bytes, n as u32, true)
                } else {
                    let mut enc = flate2::write::DeflateEncoder::new(
                        Vec::new(),
                        flate2::Compression::new(6),
                    );
                    enc.write_all(&bytes)?;
                    let comp = enc.finish()?;
                    let n = bytes.len();
                    // Stored is smaller for tiny/incompressible data; either is valid.
                    if comp.len() >= n {
                        (METHOD_STORED, crc32, bytes, n as u32, true)
                    } else {
                        (METHOD_DEFLATE, crc32, comp, n as u32, false)
                    }
                }
            }
        };
        if comp.len() >= 0xFFFF_FFFF || uncomp_size >= 0xFFFF_FFFF {
            bail!("entry {} too large (ZIP64 not supported)", e.name);
        }
        pend.push(Pending {
            name: e.name,
            method,
            crc32,
            comp,
            uncomp_size,
            stored,
        });
    }

    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();

    for p in &pend {
        let name = p.name.as_bytes();
        let align = if p.stored { alignment_for(&p.name) } else { 1 };
        let base = out.len() + 30 + name.len();
        let mut extra_len = (align - (base % align)) % align;
        if extra_len > 0 && extra_len < 4 {
            extra_len += align; // smallest well-formed extra record is 4 bytes
        }

        let local_offset = out.len() as u32;
        // Local file header
        out.extend_from_slice(&LFH_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&p.method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // date 1980-01-01
        out.extend_from_slice(&p.crc32.to_le_bytes());
        out.extend_from_slice(&(p.comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&p.uncomp_size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&(extra_len as u16).to_le_bytes());
        out.extend_from_slice(name);
        if extra_len > 0 {
            out.extend_from_slice(&0xFFFFu16.to_le_bytes()); // padding record id
            out.extend_from_slice(&(extra_len as u16 - 4).to_le_bytes());
            out.resize(out.len() + extra_len - 4, 0);
        }
        debug_assert_eq!((out.len()) % align, 0, "{} misaligned", p.name);
        out.extend_from_slice(&p.comp);

        // Central directory record
        central.extend_from_slice(&CD_SIG.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&p.method.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x21u16.to_le_bytes());
        central.extend_from_slice(&p.crc32.to_le_bytes());
        central.extend_from_slice(&(p.comp.len() as u32).to_le_bytes());
        central.extend_from_slice(&p.uncomp_size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(pend.len() as u16).to_le_bytes());
    out.extend_from_slice(&(pend.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_stored_alignment() {
        let entries = vec![
            OutEntry {
                name: "resources.arsc".into(),
                source: Source::Bytes(vec![1, 2, 3, 4, 5]),
                force_stored: true,
            },
            OutEntry {
                name: "lib/arm64-v8a/x.so".into(),
                source: Source::Bytes(vec![9u8; 100]),
                force_stored: true,
            },
            OutEntry {
                name: "assets/www/index.html".into(),
                source: Source::Bytes(b"<html>hello world hello world hello world</html>".to_vec()),
                force_stored: false,
            },
        ];
        let zip = write(entries).unwrap();
        let zf = parse(zip).unwrap();
        assert_eq!(zf.entries.len(), 3);

        // Alignment of stored data
        for e in &zf.entries {
            if e.method == METHOD_STORED {
                let start = zf.data_start(e).unwrap();
                let want = alignment_for(&e.name);
                assert_eq!(start % want, 0, "{} at {}", e.name, start);
            }
        }
        assert_eq!(zf.uncompressed(&zf.entries[0]).unwrap(), vec![1, 2, 3, 4, 5]);
        assert_eq!(zf.uncompressed(&zf.entries[1]).unwrap(), vec![9u8; 100]);
        assert_eq!(
            zf.uncompressed(&zf.entries[2]).unwrap(),
            b"<html>hello world hello world hello world</html>".to_vec()
        );
    }

    #[test]
    fn corrupt_archives_return_errors_not_panics() {
        assert!(parse(b"not a zip".to_vec()).is_err());

        // EOCD that says one entry exists, but the central directory offset
        // points far outside the file.
        let mut eocd = vec![0u8; 22];
        eocd[0..4].copy_from_slice(&EOCD_SIG.to_le_bytes());
        eocd[10..12].copy_from_slice(&1u16.to_le_bytes());
        eocd[16..20].copy_from_slice(&9999u32.to_le_bytes());
        let err = parse(eocd).err().expect("must fail");
        assert!(format!("{err}").contains("corrupt central directory"), "{err}");

        // Central directory entry whose name length runs past the file.
        let mut bad = vec![0u8; 46 + 2];
        bad[0..4].copy_from_slice(&CD_SIG.to_le_bytes());
        bad[28..30].copy_from_slice(&0xffffu16.to_le_bytes());
        let mut eocd = vec![0u8; 22];
        eocd[0..4].copy_from_slice(&EOCD_SIG.to_le_bytes());
        eocd[10..12].copy_from_slice(&1u16.to_le_bytes());
        eocd[16..20].copy_from_slice(&0u32.to_le_bytes());
        bad.extend_from_slice(&eocd);
        assert!(parse(bad).is_err());

        // An entry whose deflate stream is bigger than its declared size
        // (zip-bomb style) is rejected instead of being inflated in full.
        let zip = write(vec![OutEntry {
            name: "a.bin".into(),
            source: Source::Bytes(vec![7u8; 5000]),
            force_stored: false,
        }])
        .unwrap();
        let mut zf = parse(zip).unwrap();
        zf.entries[0].uncomp_size = 10;
        assert!(zf.uncompressed(&zf.entries[0]).is_err());

        // A huge declared size must not try to allocate that much memory.
        let zip = write(vec![OutEntry {
            name: "b.bin".into(),
            source: Source::Bytes(vec![1u8; 32]),
            force_stored: false,
        }])
        .unwrap();
        let mut zf = parse(zip).unwrap();
        zf.entries[0].uncomp_size = u32::MAX;
        assert!(zf.uncompressed(&zf.entries[0]).is_err());
    }
}
