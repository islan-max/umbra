//! Compiles the shaders here, so the program does not load a compiler to open its window.
use std::path::Path;

use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_PACK_MATRIX_ROW_MAJOR, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::{PCSTR, s};

const SOURCE: &str = "src/scene.hlsl";

fn bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn main() {
    println!("cargo::rerun-if-changed={SOURCE}");
    let source = std::fs::read(SOURCE).expect(SOURCE);
    let folder = std::env::var("OUT_DIR").expect("OUT_DIR");
    let flags = D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_PACK_MATRIX_ROW_MAJOR;
    let compile = |name: &str, entry: PCSTR, target: PCSTR| {
        let (mut code, mut errors) = (None, None);
        let done = unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                None,
                None,
                None,
                entry,
                target,
                flags,
                0,
                &mut code,
                Some(&mut errors),
            )
        };
        match (done, code) {
            (Ok(()), Some(code)) => std::fs::write(Path::new(&folder).join(name), bytes(&code)).expect(name),
            _ => panic!(
                "{name}: {}",
                errors.map_or(String::new(), |e| String::from_utf8_lossy(bytes(&e)).into_owned())
            ),
        }
    };
    compile("part.vs", s!("part"), s!("vs_5_0"));
    compile("part.ps", s!("paint"), s!("ps_5_0"));
    compile("caster.vs", s!("caster"), s!("vs_5_0"));
    compile("floor.vs", s!("ground"), s!("vs_5_0"));
    compile("floor.ps", s!("paint_ground"), s!("ps_5_0"));
}
