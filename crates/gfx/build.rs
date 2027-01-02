//! Compiles the shaders here, so the program does not load a compiler to open its window.
use std::path::Path;

use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_PACK_MATRIX_ROW_MAJOR, D3DCompile};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::core::{PCSTR, s};

/// Goes before each of the others.
const LIGHT: &str = "src/light.hlsl";
const SCENE: &str = "src/scene.hlsl";
const DESK: &str = "src/desk.hlsl";

fn bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn main() {
    let [light, scene, desk] = [LIGHT, SCENE, DESK].map(|file| {
        println!("cargo::rerun-if-changed={file}");
        std::fs::read(file).expect(file)
    });
    let [scene, desk] = [scene, desk].map(|source| [&light[..], &source].concat());
    let folder = std::env::var("OUT_DIR").expect("OUT_DIR");
    let flags = D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_PACK_MATRIX_ROW_MAJOR;
    let compile = |source: &[u8], name: &str, entry: PCSTR, target: PCSTR| {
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
    for (name, entry, target) in [
        ("part.vs", s!("part"), s!("vs_5_0")),
        ("part.ps", s!("paint"), s!("ps_5_0")),
        ("caster.vs", s!("caster"), s!("vs_5_0")),
        ("floor.vs", s!("ground"), s!("vs_5_0")),
        ("floor.ps", s!("paint_ground"), s!("ps_5_0")),
    ] {
        compile(&scene, name, entry, target);
    }
    for (name, entry, target) in [
        ("desk_part.vs", s!("part"), s!("vs_5_0")),
        ("desk_soft.vs", s!("soft"), s!("vs_5_0")),
        ("desk_caster.vs", s!("caster"), s!("vs_5_0")),
        ("desk_soft_caster.vs", s!("soft_caster"), s!("vs_5_0")),
        ("desk_ground.vs", s!("ground"), s!("vs_5_0")),
        ("desk_whole.vs", s!("whole"), s!("vs_5_0")),
        ("desk_part.ps", s!("paint"), s!("ps_5_0")),
        ("desk_clear.ps", s!("paint_clear"), s!("ps_5_0")),
        ("desk_ground.ps", s!("paint_ground"), s!("ps_5_0")),
        ("desk_veil.ps", s!("paint_veil"), s!("ps_5_0")),
    ] {
        compile(&desk, name, entry, target);
    }
}
