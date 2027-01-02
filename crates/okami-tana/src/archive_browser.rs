use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Debug)]
pub(crate) struct ZipEntry {
    name: String,
    size: u32,
    dir: bool,
}
#[derive(Debug)]
pub(crate) struct ZipDisplayEntry {
    pub name: String,
    pub size: u32,
    pub dir: bool,
}

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
fn long(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "ZIP inválido ou não suportado (ZIP64, múltiplos volumes ou limite excedido)",
    )
}

pub(crate) fn read_zip(path: &Path) -> io::Result<Vec<ZipEntry>> {
    read_index(File::open(path)?)
}
fn read_index(mut file: impl Read + Seek) -> io::Result<Vec<ZipEntry>> {
    let end = file.seek(SeekFrom::End(0))?;
    let mut tail = vec![0; end.min(65535 + 22) as usize];
    let start = file.seek(SeekFrom::End(-(tail.len() as i64)))?;
    file.read_exact(&mut tail)?;
    let pos = tail
        .windows(22)
        .enumerate()
        .rev()
        .find(|(i, b)| long(b, 0) == 0x06054b50 && i + 22 + word(b, 20) as usize == tail.len())
        .map(|(i, _)| i)
        .ok_or_else(invalid)?;
    let e = &tail[pos..];
    let count = word(e, 10);
    let offset = long(e, 16) as u64;
    let len = long(e, 12) as u64;
    if long(e, 4) != 0 || word(e, 8) != count || count > 50000 || offset + len != start + pos as u64
    {
        return Err(invalid());
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut reader = io::BufReader::new(file.take(len));
    let mut entries = Vec::with_capacity(count as usize);
    let mut name_bytes = 0usize;
    for _ in 0..count {
        let mut h = [0; 46];
        reader.read_exact(&mut h)?;
        let size = long(&h, 24);
        if long(&h, 0) != 0x02014b50
            || word(&h, 34) != 0
            || size == u32::MAX
            || long(&h, 42) as u64 >= offset
        {
            return Err(invalid());
        }
        let n = word(&h, 28) as usize;
        name_bytes += n;
        if name_bytes > 16 * 1024 * 1024 {
            return Err(invalid());
        }
        let mut raw = vec![0; n];
        reader.read_exact(&mut raw)?;
        let skip = word(&h, 30) as u64 + word(&h, 32) as u64;
        if io::copy(&mut reader.by_ref().take(skip), &mut io::sink())? != skip {
            return Err(invalid());
        }
        let name = String::from_utf8_lossy(&raw);
        if name.contains(['\0', '\\', ':'])
            || name
                .trim_end_matches('/')
                .split('/')
                .any(|s| matches!(s, "" | "." | ".."))
        {
            continue;
        }
        let dir = name.ends_with('/') || long(&h, 38) & 16 != 0 || long(&h, 38) >> 28 == 4;
        entries.push(ZipEntry {
            name: name.into_owned(),
            size,
            dir,
        });
    }
    Ok(entries)
}

pub(crate) fn list_zip_level(entries: &[ZipEntry], prefix: &str) -> Vec<ZipDisplayEntry> {
    let mut items = BTreeMap::new();
    for entry in entries {
        let Some(rest) = entry.name.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        let (name, dir) = rest
            .split_once('/')
            .map_or((rest, entry.dir), |(s, _)| (s, true));
        items
            .entry((!dir, name))
            .or_insert_with(|| ZipDisplayEntry {
                name: name.to_owned(),
                dir,
                size: if dir { 0 } else { entry.size },
            });
    }
    items.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    fn sample() -> Vec<u8> {
        let mut zip = Vec::new();
        let mut index = Vec::new();
        let names = [
            "root.txt",
            "docs/sub/file",
            "../escape.txt",
            "/abs",
            "\\abs",
            "bad\0name",
            "a/../b",
            "C:/abs",
        ];
        for name in names {
            let mut local = [0u8; 30];
            local[..4].copy_from_slice(b"PK\x03\x04");
            local[4] = 20;
            local[26] = name.len() as u8;
            let mut h = [0u8; 46];
            h[..4].copy_from_slice(b"PK\x01\x02");
            h[4] = 20;
            h[6..32].copy_from_slice(&local[4..]);
            h[42..].copy_from_slice(&(zip.len() as u32).to_le_bytes());
            zip.extend(local);
            zip.extend(name.bytes());
            index.extend(h);
            index.extend(name.bytes());
        }
        let mut e = [0u8; 22];
        e[..4].copy_from_slice(b"PK\x05\x06");
        e[8] = names.len() as u8;
        e[10] = e[8];
        e[12..16].copy_from_slice(&(index.len() as u32).to_le_bytes());
        e[16..20].copy_from_slice(&(zip.len() as u32).to_le_bytes());
        zip.extend(index);
        zip.extend(e);
        zip
    }
    #[test]
    fn implicit_levels_and_unsafe_paths() {
        let entries = read_index(Cursor::new(sample())).unwrap();
        assert_eq!(entries.len(), 2);
        let root = list_zip_level(&entries, "");
        assert_eq!(root.len(), 2);
        assert!(root[0].dir);
        assert_eq!(root[0].name, "docs");
        assert_eq!(root[1].name, "root.txt");
        assert_eq!(list_zip_level(&entries, "docs/")[0].name, "sub");
        assert_eq!(list_zip_level(&entries, "docs/sub/")[0].name, "file");
    }
    #[test]
    fn rejects_truncation_and_excess_entries() {
        let mut data = sample();
        let n = data.len();
        assert!(read_index(Cursor::new(&data[..n - 1])).is_err());
        for i in [n - 14, n - 12] {
            data[i..i + 2].copy_from_slice(&50001u16.to_le_bytes());
        }
        assert!(read_index(Cursor::new(data)).is_err());
    }
}
