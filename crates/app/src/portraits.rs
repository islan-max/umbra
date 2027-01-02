//! Pictures of the devices, for the first screen. They come from the 3D models: after changing one, take them again with
//! `cargo test -p umbra portraits -- --ignored`.
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::Result;

use crate::keyboard::board::Finish;

/// The width of every picture over its height.
pub const ASPECT: f32 = 1.6;

macro_rules! portrait {
    ($name:literal) => {
        include_bytes!(concat!("../portraits/", $name, ".png"))
    };
}

/// One for each of `ui::DEVICES`, in the same order.
fn file(device: usize, black: bool, finish: Finish) -> &'static [u8] {
    match (device, finish) {
        (0, _) if black => portrait!("mouse-black"),
        (0, _) => portrait!("mouse-white"),
        (1, Finish::Black) => portrait!("keyboard-black"),
        (1, Finish::White) => portrait!("keyboard-white"),
        (1, Finish::Grey) => portrait!("keyboard-grey"),
        (2, _) => portrait!("controller"),
        (3, _) => portrait!("headphones"),
        _ => portrait!("earbuds"),
    }
}

/// Windows opens the picture, already in the size it has on the screen.
fn open(file: &[u8], [width, height]: [u32; 2]) -> Result<ColorImage> {
    let mut bytes = vec![0; (width * height * 4) as usize];
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        // The colors are already multiplied by how clear they are when they are mixed, or the edges would change color.
        // Then again, because what comes out of the scaler is not always what went in.
        let frame = decoder.GetFrame(0)?;
        let ready = factory.CreateFormatConverter()?;
        let format = &GUID_WICPixelFormat32bppPBGRA;
        ready.Initialize(&frame, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&ready, width, height, WICBitmapInterpolationModeFant)?;
        let colors = factory.CreateFormatConverter()?;
        let format = &GUID_WICPixelFormat32bppPRGBA;
        colors.Initialize(&scaler, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        colors.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
    }
    Ok(ColorImage::from_rgba_premultiplied([width as usize, height as usize], &bytes))
}

/// The pictures on the screen. They are only kept while the first screen is open.
#[derive(Default)]
pub struct Portraits([Option<Kept>; 5]);

/// What is on the screen: the file it came from, and in what size.
struct Kept {
    file: &'static [u8],
    size: [u32; 2],
    texture: TextureHandle,
}

impl Portraits {
    /// The picture of a device with this height, in pixels.
    pub fn of(&mut self, egui: &Context, device: usize, (black, finish): (bool, Finish), height: f32) -> Option<&TextureHandle> {
        let (file, height) = (file(device, black, finish), height.round().max(1.0));
        let size = [(height * ASPECT).round() as u32, height as u32];
        let kept = &mut self.0[device];
        if kept.as_ref().is_none_or(|kept| !std::ptr::eq(kept.file, file) || kept.size != size) {
            let texture = egui.load_texture("portrait", open(file, size).ok()?, TextureOptions::LINEAR);
            *kept = Some(Kept { file, size, texture });
        }
        kept.as_ref().map(|kept| &kept.texture)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::stage::Shown;
    use umbra_gfx::{Desk, Scene};
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{HSTRING, Interface};

    /// Draws something and leaves it with the other pictures.
    pub fn take(name: &str, shown: &Shown) -> Result<()> {
        let (mut device, mut context, mut copy) = (None, None, None);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let (level, flags) = (D3D_FEATURE_LEVEL_11_0, D3D11_CREATE_DEVICE_BGRA_SUPPORT);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                flags,
                Some(&[level]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context) = (device.unwrap(), context.unwrap());
            let (picture, [width, height]) = match shown {
                Shown::Model(one) => {
                    let mut scene = Scene::new(&device, &context, &one.model)?;
                    (scene.picture(&one.model, &one.view, &one.look, one.size)?.clone(), one.size)
                }
                Shown::Desk(one) => {
                    let mut desk = Desk::new(&device, &context, &one.keyboard, &one.triangles)?;
                    (desk.picture([Some(&one.keyboard), None], &one.shot, one.size)?.clone(), one.size)
                }
            };
            let texture: ID3D11Texture2D = picture.GetResource()?.cast()?;
            let mut about = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut about);
            (about.Usage, about.BindFlags, about.MiscFlags) = (D3D11_USAGE_STAGING, 0, 0);
            about.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            device.CreateTexture2D(&about, None, Some(&mut copy))?;
            let copy = copy.unwrap();
            context.CopyResource(&copy, &texture);
            context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let mut bytes = std::slice::from_raw_parts(map.pData.cast::<u8>(), (map.RowPitch * height) as usize).to_vec();
            // The floor ends before the picture does.
            let out = |at: usize, side: u32| (at as f32 + 0.5) / side as f32 * 2.0 - 1.0;
            for (y, row) in bytes.chunks_mut(map.RowPitch as usize).enumerate() {
                for (x, pixel) in row.chunks_mut(4).take(width as usize).enumerate() {
                    let near = ((1.0 - out(x, width).hypot(out(y, height))) / 0.3).clamp(0.0, 1.0);
                    let left = near * near * (3.0 - 2.0 * near);
                    pixel.iter_mut().for_each(|part| *part = (*part as f32 * left).round() as u8);
                }
            }

            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let drawn = factory.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppPRGBA, map.RowPitch, &bytes)?;
            let stream = factory.CreateStream()?;
            let path = format!("{}/portraits/{name}.png", env!("CARGO_MANIFEST_DIR"));
            stream.InitializeFromFilename(&HSTRING::from(path), windows::Win32::Foundation::GENERIC_WRITE.0)?;
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut options) = (None, None);
            encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.unwrap();
            frame.Initialize(None)?;
            frame.SetSize(width, height)?;
            frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone())?;
            frame.WriteSource(&drawn, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }

    #[test]
    fn every_picture_opens() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for device in 0..5 {
            for (black, finish) in [(false, Finish::Black), (true, Finish::White), (true, Finish::Grey)] {
                let image = open(file(device, black, finish), [160, 100]).unwrap();
                // Nothing is brighter than how much of it there is, and the white mouse is not blue.
                assert!(
                    image
                        .pixels
                        .iter()
                        .all(|pixel| pixel.r().max(pixel.g()).max(pixel.b()) <= pixel.a())
                );
                let clear = image.pixels.iter().filter(|pixel| pixel.a() < 250).count();
                assert!((3200..15000).contains(&clear), "{device}: {clear}");
            }
        }
    }
}
