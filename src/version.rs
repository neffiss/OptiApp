//! Reads the version information inside a Windows program file. Works on every system.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The first resource of type 16, which holds the version information.
fn block(file: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(file).ok()?;
    let mut read = |at: u64, len: u32| {
        let mut data = Vec::new();
        file.seek(SeekFrom::Start(at)).ok()?;
        (&mut file).take(len.min(1 << 20).into()).read_to_end(&mut data).ok()?;
        Some(data)
    };
    let head = read(0, 4096)?;
    let pe = u32_at(&head, 0x3C)? as usize;
    if !head.starts_with(b"MZ") || u32_at(&head, pe)? != u32::from_le_bytes(*b"PE\0\0") {
        return None;
    }
    let (sections, optional) = (u16_at(&head, pe + 6)?, usize::from(u16_at(&head, pe + 20)?));
    let folders = pe + 24 + if u16_at(&head, pe + 24)? == 0x20B { 112 } else { 96 }; // 64 or 32 bit
    let resources = u32_at(&head, folders + 16)?;
    // Addresses count from where the program is loaded; the section that holds one tells where it is in the file.
    let place = (0..usize::from(sections)).find_map(|i| {
        let section = pe + 24 + optional + 40 * i;
        let (start, size, in_file) = (u32_at(&head, section + 12)?, u32_at(&head, section + 16)?, u32_at(&head, section + 20)?);
        let below = resources.checked_sub(start).filter(|below| *below < size)?;
        Some(u64::from(in_file) + u64::from(below))
    })?;
    // Three levels of folders: type, name, language.
    let mut at = 0;
    for level in 0..3 {
        let counts = read(place + at, 16)?;
        let count = u32::from(u16_at(&counts, 12)?) + u32::from(u16_at(&counts, 14)?);
        let entries = read(place + at + 16, 8 * count)?;
        let entry = entries.chunks_exact(8).find(|e| level > 0 || u32_at(e, 0) == Some(16))?;
        at = u64::from(u32_at(entry, 4)? & 0x7FFF_FFFF);
    }
    let data = read(place + at, 8)?;
    read(place + u64::from(u32_at(&data, 0)?.checked_sub(resources)?), u32_at(&data, 4)?)
}

/// The four numbers of a program file's version.
pub fn file_version(file: &Path) -> Option<[u16; 4]> {
    const FIXED: usize = 40; // after the block's own header and name
    let block = block(file)?;
    (u32_at(&block, FIXED)? == 0xFEEF_04BD).then_some(())?;
    Some([u16_at(&block, FIXED + 10)?, u16_at(&block, FIXED + 8)?, u16_at(&block, FIXED + 14)?, u16_at(&block, FIXED + 12)?])
}

/// The "original file name" in a program file's version information.
pub fn original_file_name(file: &Path) -> Option<String> {
    let block = block(file)?;
    let key: Vec<u8> = "OriginalFilename\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let start = block.windows(key.len()).position(|w| w == key)?;
    if u16_at(&block, start.checked_sub(4)?)? == 0 {
        return None; // no value
    }
    let value = (start + key.len()).next_multiple_of(4);
    let units: Vec<u16> = (value..).step_by(2).map_while(|at| u16_at(&block, at)).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&units))
}
