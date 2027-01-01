//! Puts the icon inside the program, in the format the linker reads, without the Windows SDK.
use std::path::Path;

const ICON: &str = "icon.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

/// One entry of a `.res` file: a header, then the data, both in steps of four bytes.
fn resource(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for id in [kind, name] {
        out.extend([0xFF, 0xFF]);
        out.extend(id.to_le_bytes());
    }
    out.extend([0; 16]);
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

fn main() {
    println!("cargo::rerun-if-changed={ICON}");
    let icon = std::fs::read(ICON).expect(ICON);
    let number = |at: usize| u32::from_le_bytes(icon[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([icon[4], icon[5]]);

    let mut out = Vec::new();
    resource(&mut out, 0, 0, &[]);
    let mut group = icon[..6].to_vec();
    for id in 1..=count {
        let entry = 6 + 16 * (id as usize - 1);
        let (size, at) = (number(entry + 8), number(entry + 12));
        resource(&mut out, RT_ICON, id, &icon[at..at + size]);
        // Inside a program, the entry has the number of the picture instead of its place in the file.
        group.extend(&icon[entry..entry + 12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut out, RT_GROUP_ICON, 1, &group);

    let path = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("icon.res");
    std::fs::write(&path, out).expect("icon.res");
    println!("cargo::rustc-link-arg-bins={}", path.display());
}
