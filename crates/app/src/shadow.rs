//! The shadow of the window. The one Windows makes follows its own corners of 8 px, so this is a
//! window right behind that never takes clicks: eight small pictures, the edges stretched.
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D11::{D3D11_BOX, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};
use windows_numerics::Matrix3x2;

use crate::gpu::Gpu;
use crate::theme::RADIUS;

/// How far it spreads around the window, how soft and how dark it is.
const SPREAD: f32 = 34.0;
const SIGMA: f32 = 16.0;
const DARKNESS: f32 = 0.4;

pub struct Shadow {
    window: HWND,
    composition: IDCompositionDevice,
    _target: IDCompositionTarget,
    pieces: Vec<(IDCompositionVisual, Part, Part)>,
    spread: i32,
    corner: i32,
}

/// One third of a side.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Start,
    Middle,
    End,
}

/// A black square with round corners and `spread` pixels around it, blurred: how opaque each pixel is.
fn blurred(side: usize, spread: f32, radius: f32, sigma: f32) -> Vec<f32> {
    let half = side as f32 / 2.0;
    let inner = half - spread - radius;
    let square = (0..side * side).map(|i| {
        let [x, y] = [i % side, i / side].map(|p| (p as f32 + 0.5 - half).abs() - inner);
        let distance = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius;
        (0.5 - distance).clamp(0.0, 1.0)
    });
    let reach = (sigma * 3.0).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = weights.iter().sum();
    let mut picture: Vec<f32> = square.collect();
    // Along the rows, turning the picture on its side: twice brings it back.
    for _ in 0..2 {
        picture = (0..side * side)
            .map(|i| {
                let (row, middle) = (i % side, (i / side) as isize);
                let near = weights.iter().zip(middle - reach..);
                let sum: f32 = near
                    .filter(|(_, x)| (0..side as isize).contains(x))
                    .map(|(weight, x)| weight * picture[row * side + x as usize])
                    .sum();
                sum / total
            })
            .collect();
    }
    picture
}

impl Shadow {
    pub fn new(gpu: &Gpu, scale: f32) -> Result<Self> {
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("Static"),
                w!("Sombra do Umbra"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        Self::fill(gpu, scale, window).inspect_err(|_| unsafe {
            let _ = DestroyWindow(window);
        })
    }

    fn fill(gpu: &Gpu, scale: f32, window: HWND) -> Result<Self> {
        let spread = (SPREAD * scale).round();
        let radius = RADIUS * scale;
        let corner = 2 * spread as usize + radius.ceil() as usize;
        let side = 2 * corner + 1;
        let shades = blurred(side, spread, radius, SIGMA * scale);
        let composition = gpu.composition.clone();
        let mut pieces = Vec::new();
        unsafe {
            let target = composition.CreateTargetForHwnd(window, true)?;
            let root = composition.CreateVisual()?;
            let along = [(Part::Start, 0, corner), (Part::Middle, corner, 1), (Part::End, corner + 1, corner)];
            for (row, top, height) in along {
                for (column, left, width) in along {
                    if (row, column) == (Part::Middle, Part::Middle) {
                        continue;
                    }
                    let pixels: Vec<u32> = (0..width * height)
                        .map(|i| shades[(top + i / width) * side + left + i % width])
                        .map(|shade| ((shade * DARKNESS * 255.0).round() as u32) << 24)
                        .collect();
                    let surface = composition.CreateSurface(
                        width as u32,
                        height as u32,
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_ALPHA_MODE_PREMULTIPLIED,
                    )?;
                    let mut at = POINT::default();
                    let texture: ID3D11Texture2D = surface.BeginDraw(None, &mut at)?;
                    let place = D3D11_BOX {
                        left: at.x as u32,
                        top: at.y as u32,
                        front: 0,
                        right: at.x as u32 + width as u32,
                        bottom: at.y as u32 + height as u32,
                        back: 1,
                    };
                    gpu.context
                        .UpdateSubresource(&texture, 0, Some(&place), pixels.as_ptr().cast(), 4 * width as u32, 0);
                    surface.EndDraw()?;
                    let visual = composition.CreateVisual()?;
                    visual.SetContent(&surface)?;
                    visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
                    root.AddVisual(&visual, false, None)?;
                    pieces.push((visual, column, row));
                }
            }
            target.SetRoot(&root)?;
            Ok(Self {
                window,
                composition,
                _target: target,
                pieces,
                spread: spread as i32,
                corner: corner as i32,
            })
        }
    }

    /// Right behind `front`, around it.
    pub fn follow(&self, front: HWND) -> Result<()> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(front, &mut r)? };
        let (width, height) = (r.right - r.left + 2 * self.spread, r.bottom - r.top + 2 * self.spread);
        // Where a part starts and how much it is stretched.
        let place = |part, size: i32| match part {
            Part::Start => (0, 1),
            Part::Middle => (self.corner, size - 2 * self.corner),
            Part::End => (size - self.corner, 1),
        };
        unsafe {
            for (visual, column, row) in &self.pieces {
                let ((x, wide), (y, tall)) = (place(*column, width), place(*row, height));
                visual.SetTransform2(&Matrix3x2 {
                    M11: wide as f32,
                    M12: 0.0,
                    M21: 0.0,
                    M22: tall as f32,
                    M31: x as f32,
                    M32: y as f32,
                })?;
            }
            self.composition.Commit()?;
            SetWindowPos(
                self.window,
                Some(front),
                r.left - self.spread,
                r.top - self.spread,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_is_even_on_every_side() {
        let side = 61;
        let picture = blurred(side, 10.0, 8.0, 4.0);
        let at = |x: usize, y: usize| picture[y * side + x];
        for (x, y) in [(3, 30), (12, 9), (20, 20)] {
            assert!((at(x, y) - at(y, x)).abs() < 1e-4);
            assert!((at(x, y) - at(side - 1 - x, y)).abs() < 1e-4);
        }
        assert!(at(30, 30) > 0.99 && at(0, 0) < 0.01);
    }
}
