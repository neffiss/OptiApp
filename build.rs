//! Writes the icon and version information as a compiled Windows resource, which the linker adds to the program.
//! Doing it here instead of with rc.exe means that nothing but Rust is needed to build.
use std::path::Path;

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn pad(data: &mut Vec<u8>) {
    data.resize(data.len().next_multiple_of(4), 0);
}

fn resource(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes()); // header size
    out.extend([0xFFFF, kind, 0xFFFF, name].iter().flat_map(|v: &u16| v.to_le_bytes()));
    out.extend([0; 4]); // data version
    out.extend([0x30, 0x10, 0x09, 0x04]); // memory flags, language (en-US)
    out.extend([0; 8]); // version, characteristics
    out.extend(data);
    pad(out);
}

/// One node of the version information tree.
fn node(key: &str, value: &[u8], value_len: usize, is_text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = [[0, 0], (value_len as u16).to_le_bytes(), u16::from(is_text).to_le_bytes()].concat();
    out.extend(wide(key));
    pad(&mut out);
    out.extend(value);
    for child in children {
        pad(&mut out);
        out.extend(child);
    }
    let len = (out.len() as u16).to_le_bytes();
    out[..2].copy_from_slice(&len);
    out
}

fn main() {
    println!("cargo:rerun-if-changed=OptiApp.ico");
    let mut out = Vec::new();
    resource(&mut out, 0, 0, &[]); // marks the file as a 32-bit resource file

    // An .ico file is a list of pictures: 16 bytes about each, the last 8 of them its size and position.
    let ico = std::fs::read("OptiApp.ico").unwrap();
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for id in 1..=count {
        let entry = &ico[6 + 16 * (usize::from(id) - 1)..][..16];
        let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        resource(&mut out, 3, id, &ico[number(12)..][..number(8)]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut out, 14, 1, &group);

    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap()).collect();
    let number = [parts[0] << 16 | parts[1], parts[2] << 16];
    let fixed = [0xFEEF_04BD, 0x10000, number[0], number[1], number[0], number[1], 0x3F, 0, 0x40004, 1, 0, 0, 0];
    let fixed: Vec<u8> = fixed.iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    let texts = [("FileDescription", "OptiApp"), ("ProductName", "OptiApp"), ("FileVersion", &version), ("ProductVersion", &version), ("OriginalFilename", "OptiApp.exe")];
    let texts: Vec<_> = texts.iter().map(|(k, v)| node(k, &wide(v), v.len() + 1, true, &[])).collect();
    let table = node("040904b0", &[], 0, true, &texts);
    let translation = node("Translation", &[0x09, 0x04, 0xB0, 0x04], 4, false, &[]);
    let info = node("VS_VERSION_INFO", &fixed, fixed.len(), false, &[node("StringFileInfo", &[], 0, true, &[table]), node("VarFileInfo", &[], 0, true, &[translation])]);
    resource(&mut out, 16, 1, &info);

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let file = Path::new(&out_dir).join("app.res");
    std::fs::write(&file, out).unwrap();
    println!("cargo:rustc-link-arg-bins={}", file.display());

    // The gnullvm toolchain has no import library for OpenGL, but its linker can use the DLL itself.
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let system = std::env::var("SystemRoot").unwrap();
        std::fs::copy(Path::new(&system).join(r"System32\opengl32.dll"), Path::new(&out_dir).join("opengl32.dll")).unwrap();
        println!("cargo:rustc-link-search=native={out_dir}");
    }
}
