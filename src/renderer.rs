use std::ffi::CStr;
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDeviceAndSwapChain, ID3D11BlendState, ID3D11Buffer, ID3D11Device,
    ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState,
    ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER,
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA,
    D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_SRC_ALPHA, D3D11_BUFFER_DESC,
    D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_WRITE,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_WRITE_DISCARD,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC,
    D3D11_VIEWPORT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_DESC, DXGI_MODE_SCALING_UNSPECIFIED,
    DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGISurface, IDXGISwapChain, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::GetDC;

const SHADER_SOURCE: &str = include_str!("glass_shader.hlsl");

#[repr(C)]
#[derive(Clone, Copy)]
struct BackdropCB {
    resolution: [f32; 2],
    time: f32,
    dark: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GlassCB {
    resolution: [f32; 2],
    rect_pos: [f32; 2],
    rect_size: [f32; 2],
    touch: [f32; 2],
    radii: [f32; 4],
    tint: [f32; 4],
    band: f32,
    depth: f32,
    blur: f32,
    bevel: f32,
    touch_amt: f32,
    specular: f32,
    mirror: f32,
    shadow_alpha: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GlassPanel {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub tint: [f32; 4],
    pub band: f32,
    pub depth: f32,
    pub blur: f32,
    pub bevel: f32,
    pub specular: f32,
    pub mirror: f32,
    pub shadow_alpha: f32,
    pub touch_x: f32,
    pub touch_y: f32,
    pub touch_amt: f32,
}

impl GlassPanel {
    /// Regular surface card matching liquidglass-1.0.0 parameters.
    pub fn card(x: f32, y: f32, w: f32, h: f32, radius: f32, dark: bool) -> Self {
        let tint = if dark {
            [0.09, 0.10, 0.14, 0.34]
        } else {
            [0.98, 0.99, 1.00, 0.42]
        };
        Self {
            x,
            y,
            w,
            h,
            radius,
            tint,
            band: 26.0,
            depth: 14.0,
            blur: 10.0,
            bevel: 4.5,
            specular: if dark { 0.48 } else { 0.70 },
            mirror: 0.18,
            shadow_alpha: if dark { 0.34 } else { 0.14 },
            touch_x: w * 0.5,
            touch_y: h * 0.5,
            touch_amt: 0.0,
        }
    }

    /// Clear interactive pill/button matching liquidglass-1.0.0 Clear/Regular controls.
    pub fn pill(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tint: [f32; 4],
        dark: bool,
        hovered: bool,
    ) -> Self {
        Self {
            x,
            y,
            w,
            h,
            radius: h * 0.5,
            tint,
            band: 18.0,
            depth: 11.0,
            blur: 6.0,
            bevel: 3.5,
            specular: if dark {
                if hovered { 0.68 } else { 0.52 }
            } else if hovered {
                0.85
            } else {
                0.72
            },
            mirror: 0.22,
            shadow_alpha: if dark { 0.28 } else { 0.12 },
            touch_x: w * 0.5,
            touch_y: h * 0.5,
            touch_amt: if hovered { 0.7 } else { 0.0 },
        }
    }

    pub fn with_touch(mut self, mx: f32, my: f32, active: bool) -> Self {
        self.touch_x = mx - self.x;
        self.touch_y = my - self.y;
        self.touch_amt = if active { 0.9 } else { 0.0 };
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub enum TextAlign {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug)]
pub enum TextWeight {
    Normal,
    SemiBold,
    Bold,
}

pub struct GlassRenderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain,
    backbuffer_rtv: Option<ID3D11RenderTargetView>,
    backdrop_tex: Option<ID3D11Texture2D>,
    backdrop_rtv: Option<ID3D11RenderTargetView>,
    backdrop_srv: Option<ID3D11ShaderResourceView>,

    vs_fullscreen: ID3D11VertexShader,
    ps_backdrop: ID3D11PixelShader,
    ps_glass: ID3D11PixelShader,
    backdrop_cb: ID3D11Buffer,
    glass_cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    alpha_blend: ID3D11BlendState,

    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    d2d_target: Option<ID2D1RenderTarget>,

    pub width: u32,
    pub height: u32,
    pub dpi_scale: f32,
}

impl GlassRenderer {
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi_scale: f32) -> Result<Self, String> {
        let width = width.max(1);
        let height = height.max(1);

        let swap_desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC {
                Width: width,
                Height: height,
                RefreshRate: DXGI_RATIONAL {
                    Numerator: 60,
                    Denominator: 1,
                },
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                ScanlineOrdering: DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED,
                Scaling: DXGI_MODE_SCALING_UNSPECIFIED,
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            OutputWindow: hwnd,
            Windowed: true.into(),
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            Flags: 0,
        };

        let mut swap_chain: Option<IDXGISwapChain> = None;
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];

        unsafe {
            let mut hr = D3D11CreateDeviceAndSwapChain(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&swap_desc),
                Some(&mut swap_chain),
                Some(&mut device),
                None,
                Some(&mut context),
            );
            if hr.is_err() {
                hr = D3D11CreateDeviceAndSwapChain(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&swap_desc),
                    Some(&mut swap_chain),
                    Some(&mut device),
                    None,
                    Some(&mut context),
                );
            }
            hr.map_err(|e| format!("D3D11 init failed: {e}"))?;
        }

        let device = device.ok_or("No D3D11 device")?;
        let context = context.ok_or("No D3D11 context")?;
        let swap_chain = swap_chain.ok_or("No DXGI swap chain")?;

        let vs_blob = compile_shader("vs_fullscreen", "vs_4_0")?;
        let ps_bg_blob = compile_shader("ps_backdrop", "ps_4_0")?;
        let ps_gl_blob = compile_shader("ps_glass", "ps_4_0")?;

        let (vs_fullscreen, ps_backdrop, ps_glass, backdrop_cb, glass_cb, sampler, alpha_blend) = unsafe {
            let vs = {
                let mut s = None;
                device
                    .CreateVertexShader(blob_bytes(&vs_blob), None, Some(&mut s))
                    .map_err(|e| e.to_string())?;
                s.ok_or("VS creation failed")?
            };
            let ps_bg = {
                let mut s = None;
                device
                    .CreatePixelShader(blob_bytes(&ps_bg_blob), None, Some(&mut s))
                    .map_err(|e| e.to_string())?;
                s.ok_or("Backdrop PS creation failed")?
            };
            let ps_gl = {
                let mut s = None;
                device
                    .CreatePixelShader(blob_bytes(&ps_gl_blob), None, Some(&mut s))
                    .map_err(|e| e.to_string())?;
                s.ok_or("Glass PS creation failed")?
            };

            let bg_cb = create_cb(&device, std::mem::size_of::<BackdropCB>())?;
            let gl_cb = create_cb(&device, std::mem::size_of::<GlassCB>())?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut samp = None;
            device
                .CreateSamplerState(&samp_desc, Some(&mut samp))
                .map_err(|e| e.to_string())?;
            let samp = samp.ok_or("Sampler failed")?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_SRC_ALPHA,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            device
                .CreateBlendState(&blend_desc, Some(&mut blend))
                .map_err(|e| e.to_string())?;
            let blend = blend.ok_or("Blend state failed")?;

            (vs, ps_bg, ps_gl, bg_cb, gl_cb, samp, blend)
        };

        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;

        let _ = unsafe { GetDC(Some(hwnd)) };

        let mut renderer = Self {
            device,
            context,
            swap_chain,
            backbuffer_rtv: None,
            backdrop_tex: None,
            backdrop_rtv: None,
            backdrop_srv: None,
            vs_fullscreen,
            ps_backdrop,
            ps_glass,
            backdrop_cb,
            glass_cb,
            sampler,
            alpha_blend,
            d2d_factory,
            dwrite_factory,
            d2d_target: None,
            width,
            height,
            dpi_scale: dpi_scale.max(1.0),
        };
        renderer.rebuild_targets(width, height)?;
        Ok(renderer)
    }

    pub fn resize(&mut self, width: u32, height: u32, dpi_scale: f32) -> Result<(), String> {
        let width = width.max(1);
        let height = height.max(1);
        self.dpi_scale = dpi_scale.max(1.0);
        if width == self.width && height == self.height && self.d2d_target.is_some() {
            return Ok(());
        }

        self.d2d_target = None;
        self.backbuffer_rtv = None;
        self.backdrop_srv = None;
        self.backdrop_rtv = None;
        self.backdrop_tex = None;

        unsafe {
            self.context.OMSetRenderTargets(None, None);
            self.swap_chain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_B8G8R8A8_UNORM, Default::default())
                .map_err(|e| format!("ResizeBuffers failed: {e}"))?;
        }
        self.rebuild_targets(width, height)
    }

    fn rebuild_targets(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.width = width;
        self.height = height;

        unsafe {
            let backbuffer: ID3D11Texture2D = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| e.to_string())?;
            let mut rtv = None;
            self.device
                .CreateRenderTargetView(&backbuffer, None, Some(&mut rtv))
                .map_err(|e| e.to_string())?;
            self.backbuffer_rtv = rtv;

            let bg_desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let mut bg_tex = None;
            self.device
                .CreateTexture2D(&bg_desc, None, Some(&mut bg_tex))
                .map_err(|e| e.to_string())?;
            let bg_tex = bg_tex.ok_or("Backdrop tex failed")?;

            let mut bg_rtv = None;
            self.device
                .CreateRenderTargetView(&bg_tex, None, Some(&mut bg_rtv))
                .map_err(|e| e.to_string())?;
            let mut bg_srv = None;
            self.device
                .CreateShaderResourceView(&bg_tex, None, Some(&mut bg_srv))
                .map_err(|e| e.to_string())?;

            self.backdrop_tex = Some(bg_tex);
            self.backdrop_rtv = bg_rtv;
            self.backdrop_srv = bg_srv;

            let surface: IDXGISurface = backbuffer.cast().map_err(|e| e.to_string())?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * self.dpi_scale,
                dpiY: 96.0 * self.dpi_scale,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let d2d_rt = self
                .d2d_factory
                .CreateDxgiSurfaceRenderTarget(&surface, &props)
                .map_err(|e| format!("CreateDxgiSurfaceRenderTarget failed: {e}"))?;
            d2d_rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.d2d_target = Some(d2d_rt);
        }

        Ok(())
    }

    pub fn render_frame(
        &self,
        time_sec: f32,
        dark: bool,
        panels: &[GlassPanel],
        draw_ui: impl FnOnce(&DrawCtx<'_>),
    ) {
        let Some(ref bg_rtv) = self.backdrop_rtv else {
            return;
        };
        let Some(ref bg_srv) = self.backdrop_srv else {
            return;
        };
        let Some(ref bb_rtv) = self.backbuffer_rtv else {
            return;
        };
        let Some(ref bg_tex) = self.backdrop_tex else {
            return;
        };
        let Some(ref d2d_rt) = self.d2d_target else {
            return;
        };

        let s = self.dpi_scale;
        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: self.width as f32,
            Height: self.height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };

        unsafe {
            // 1. Render animated fluid aurora backdrop into offscreen texture.
            let cb_data = BackdropCB {
                resolution: [self.width as f32, self.height as f32],
                time: time_sec,
                dark: if dark { 1.0 } else { 0.0 },
            };
            update_cb(&self.context, &self.backdrop_cb, &cb_data);

            self.context.RSSetViewports(Some(&[vp]));
            self.context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs_fullscreen, None);
            self.context.PSSetShader(&self.ps_backdrop, None);
            self.context.PSSetConstantBuffers(0, Some(&[Some(self.backdrop_cb.clone())]));
            self.context.OMSetBlendState(None, None, 0xFFFF_FFFF);
            self.context.OMSetRenderTargets(Some(&[Some(bg_rtv.clone())]), None);
            self.context.Draw(3, 0);

            // 2. Copy clean backdrop to backbuffer.
            if let Ok(backbuffer) = self.swap_chain.GetBuffer::<ID3D11Texture2D>(0) {
                self.context.CopyResource(&backbuffer, bg_tex);
            }

            // 3. Draw every Liquid Glass panel with real Snell refraction over the backdrop.
            self.context.OMSetRenderTargets(Some(&[Some(bb_rtv.clone())]), None);
            self.context.OMSetBlendState(Some(&self.alpha_blend), None, 0xFFFF_FFFF);
            self.context.PSSetShader(&self.ps_glass, None);
            self.context.PSSetShaderResources(0, Some(&[Some(bg_srv.clone())]));
            self.context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

            for panel in panels {
                let r = panel.radius * s;
                let gcb = GlassCB {
                    resolution: [self.width as f32, self.height as f32],
                    rect_pos: [panel.x * s, panel.y * s],
                    rect_size: [panel.w * s, panel.h * s],
                    touch: [panel.touch_x * s, panel.touch_y * s],
                    radii: [r, r, r, r],
                    tint: panel.tint,
                    band: panel.band * s,
                    depth: panel.depth * s,
                    blur: panel.blur * s,
                    bevel: panel.bevel * s,
                    touch_amt: panel.touch_amt,
                    specular: panel.specular,
                    mirror: panel.mirror,
                    shadow_alpha: panel.shadow_alpha,
                };
                update_cb(&self.context, &self.glass_cb, &gcb);
                self.context.PSSetConstantBuffers(0, Some(&[Some(self.glass_cb.clone())]));
                self.context.Draw(3, 0);
            }

            // Unbind SRV so next frame can render into backdrop texture cleanly.
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.context.OMSetRenderTargets(None, None);

            // 4. Direct2D + DirectWrite crisp vector & Arabic/English RTL/LTR overlay.
            d2d_rt.BeginDraw();
            let ctx = DrawCtx {
                rt: d2d_rt,
                dwrite: &self.dwrite_factory,
            };
            draw_ui(&ctx);
            let _ = d2d_rt.EndDraw(None, None);

            let _ = self.swap_chain.Present(1, Default::default());
        }
    }
}

pub struct DrawCtx<'a> {
    rt: &'a ID2D1RenderTarget,
    dwrite: &'a IDWriteFactory,
}

impl<'a> DrawCtx<'a> {
    fn brush(&self, r: f32, g: f32, b: f32, a: f32) -> Option<ID2D1SolidColorBrush> {
        unsafe {
            self.rt
                .CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
                .ok()
        }
    }

    pub fn fill_rounded(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: (f32, f32, f32, f32)) {
        let Some(br) = self.brush(color.0, color.1, color.2, color.3) else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.rt.FillRoundedRectangle(&rr, &br);
        }
    }

    pub fn stroke_rounded(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke_w: f32,
        color: (f32, f32, f32, f32),
    ) {
        let Some(br) = self.brush(color.0, color.1, color.2, color.3) else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.rt.DrawRoundedRectangle(&rr, &br, stroke_w, None);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: (f32, f32, f32, f32)) {
        self.fill_rounded(cx - radius, cy - radius, radius * 2.0, radius * 2.0, radius, color);
    }

    pub fn stroke_circle(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        stroke_w: f32,
        color: (f32, f32, f32, f32),
    ) {
        self.stroke_rounded(
            cx - radius,
            cy - radius,
            radius * 2.0,
            radius * 2.0,
            radius,
            stroke_w,
            color,
        );
    }

    pub fn draw_line(
        &self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke_w: f32,
        color: (f32, f32, f32, f32),
    ) {
        let half = stroke_w * 0.5;
        let left = x1.min(x2) - half;
        let top = y1.min(y2);
        let width = (x2 - x1).abs() + stroke_w;
        let height = (y2 - y1).abs().max(stroke_w);
        self.fill_rounded(left, top, width, height, half, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: TextWeight,
        align: TextAlign,
        rtl: bool,
        wrap: bool,
        color: (f32, f32, f32, f32),
    ) {
        let Some(br) = self.brush(color.0, color.1, color.2, color.3) else {
            return;
        };
        let dw_weight = match weight {
            TextWeight::Normal => DWRITE_FONT_WEIGHT_NORMAL,
            TextWeight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            TextWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        let family: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let locale: Vec<u16> = if rtl {
            "ar-SA\0".encode_utf16().collect()
        } else {
            "en-US\0".encode_utf16().collect()
        };

        unsafe {
            let Ok(fmt): windows::core::Result<IDWriteTextFormat> = self.dwrite.CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                dw_weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(locale.as_ptr()),
            ) else {
                return;
            };
            let _ = fmt.SetReadingDirection(if rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            });
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });

            let wide: Vec<u16> = text.encode_utf16().collect();
            let rect = D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            self.rt.DrawText(
                &wide,
                &fmt,
                &rect,
                &br,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                Default::default(),
            );
        }
    }
}

fn compile_shader(entry: &str, target: &str) -> Result<ID3DBlob, String> {
    let entry_c = std::ffi::CString::new(entry).unwrap();
    let target_c = std::ffi::CString::new(target).unwrap();
    let mut blob: Option<ID3DBlob> = None;
    let mut err_blob: Option<ID3DBlob> = None;

    unsafe {
        let hr = D3DCompile(
            SHADER_SOURCE.as_ptr() as *const _,
            SHADER_SOURCE.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(entry_c.as_ptr() as *const u8),
            PCSTR(target_c.as_ptr() as *const u8),
            0,
            0,
            &mut blob,
            Some(&mut err_blob),
        );
        if hr.is_err() {
            let msg = err_blob
                .map(|b| {
                    let ptr = b.GetBufferPointer() as *const i8;
                    CStr::from_ptr(ptr).to_string_lossy().into_owned()
                })
                .unwrap_or_else(|| format!("{hr:?}"));
            return Err(format!("HLSL compile error ({entry}): {msg}"));
        }
    }
    blob.ok_or_else(|| format!("Empty shader blob ({entry})"))
}

unsafe fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
}

unsafe fn create_cb(device: &ID3D11Device, size: usize) -> Result<ID3D11Buffer, String> {
    let aligned = ((size + 15) & !15) as u32;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: aligned,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        ..Default::default()
    };
    let mut buf = None;
    device
        .CreateBuffer(&desc, None, Some(&mut buf))
        .map_err(|e| e.to_string())?;
    buf.ok_or_else(|| "Constant buffer creation failed".to_string())
}

unsafe fn update_cb<T: Copy>(ctx: &ID3D11DeviceContext, buf: &ID3D11Buffer, data: &T) {
    let mut mapped = Default::default();
    if ctx.Map(buf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
        std::ptr::copy_nonoverlapping(data as *const T as *const u8, mapped.pData as *mut u8, std::mem::size_of::<T>());
        ctx.Unmap(buf, 0);
    }
}
