//! Direct3D 11 with a transparent surface, so the corners of the window can be of any size.
use egui_directx11::{Renderer, RendererOutput};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};

use crate::stage::{Picture, Stage};

pub struct Gpu {
    device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub composition: IDCompositionDevice,
    chain: IDXGISwapChain1,
    renderer: Renderer,
    stage: Option<Stage>,
    _target: IDCompositionTarget,
}

fn device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let create = |driver| {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        Ok((device.expect("device"), context.expect("context")))
    };
    // Without a working graphics card, Windows draws with the processor.
    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
}

impl Gpu {
    pub fn new(window: HWND, width: u32, height: u32) -> Result<Self> {
        let (device, context) = device()?;
        let dxgi: IDXGIDevice = device.cast()?;
        unsafe {
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(
                &device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: width.max(1),
                    Height: height.max(1),
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = composition.CreateTargetForHwnd(window, true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            Ok(Self {
                renderer: Renderer::new(&device)?,
                stage: None,
                device,
                context,
                composition,
                chain,
                _target: target,
            })
        }
    }

    pub fn resize(&self, width: u32, height: u32) -> Result<()> {
        unsafe {
            self.context.ClearState();
            self.chain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        }
    }

    /// Gives back the memory that is not on the screen. The 3D model is made again when it is needed.
    pub fn rest(&mut self) {
        if let Some(stage) = self.stage.take() {
            stage.close(&mut self.renderer);
        }
        unsafe {
            self.context.ClearState();
            self.context.Flush();
            // Without this, the driver keeps the memory in case it is needed again.
            if let Ok(card) = self.device.cast::<IDXGIDevice3>() {
                card.Trim();
            }
        }
    }

    pub fn show(&mut self, egui: &egui::Context, mut output: RendererOutput, picture: Option<Picture>) -> Result<()> {
        if let Some(picture) = picture {
            if self.stage.as_ref().is_none_or(|stage| !stage.shows(&picture)) {
                self.rest();
                self.stage = Some(Stage::new(&self.device, &self.context, &picture)?);
            }
            let stage = self.stage.as_mut().expect("made above");
            stage.draw(&picture, &mut self.renderer, &mut output.shapes)?;
        } else if self.stage.is_some() {
            self.rest();
        }
        unsafe {
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let mut view = None;
            self.device.CreateRenderTargetView(&back, None, Some(&mut view))?;
            let view = view.expect("render target");
            self.context.ClearRenderTargetView(&view, &[0.0; 4]);
            self.renderer.render(&self.context, &view, egui, output)?;
            self.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}
