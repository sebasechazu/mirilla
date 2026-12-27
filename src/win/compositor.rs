//! The GPU compositor: draws the scene's layers, bottom to top, onto the canvas the encoder
//! converts and the preview reads back. One quad per layer through a small HLSL shader (compiled
//! at start with `D3DCompile`, from Windows' own d3dcompiler_47.dll) with straight alpha
//! blending, linear filtering, rounded corners or a circle with an anti-aliased border, mirroring,
//! a chroma key, and a blurred fill behind a picture that does not cover the canvas. A fade
//! between scenes draws a still of the last canvas over the new scene, less and less opaque.
//!
//! A [`Stage`] owns the canvas and the compositor on one graphics device; the capture of the
//! moment hands its pictures to it from its own device ([`Bridge`]), so the capture can change
//! while the encoder, which reads the canvas, goes on.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, ID3DBlob};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA,
    D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_SRC_ALPHA, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_NEVER,
    D3D11_CPU_ACCESS_READ, D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RASTERIZER_DESC, D3D11_RENDER_TARGET_BLEND_DESC, D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX, D3D11_SAMPLER_DESC, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11_VIEWPORT, ID3D11BlendState,
    ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11PixelShader, ID3D11RasterizerState, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Direct3D11::D3D11_MAP_FLAG_DO_NOT_WAIT;
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_WAS_STILL_DRAWING, IDXGIKeyedMutex, IDXGIResource};
use windows::core::{Interface, PCSTR, s};

use super::picture::{Intake, plain};
use crate::camera::CameraFrame;
use crate::scene::{Composition, Content, Crop, DrawLayer, RectF};

type Result<T> = windows::core::Result<T>;
pub(super) type Size = (u32, u32);

const SHADER: &str = r#"
cbuffer Params : register(b0) {
    float4 dst;          // left, top, right, bottom in clip space
    float4 uv;           // left, top, right, bottom of the texture
    float4 rect;         // drawn width, height (pixels); blur step in uv (x, y)
    float4 shape;        // corner radius, border (pixels); opacity; blur on (1)
    float4 border_color;
    float4 key;          // key colour, 1 when keying
    float4 key_params;   // similarity, smoothness, spill; 1 when the alpha is ignored
    float4 tint;         // multiplies the colour
    float4 grade;        // brightness, contrast, saturation; 1 when the colour is graded
};
Texture2D picture : register(t0);
SamplerState linear_sampler : register(s0);

struct Vertex {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
    float2 local : TEXCOORD1;
};

Vertex vs_main(uint id : SV_VertexID) {
    float2 corner = float2(id & 1, id >> 1);
    Vertex v;
    v.position = float4(lerp(dst.x, dst.z, corner.x), lerp(dst.y, dst.w, corner.y), 0, 1);
    v.uv = float2(lerp(uv.x, uv.z, corner.x), lerp(uv.y, uv.w, corner.y));
    v.local = corner * rect.xy;
    return v;
}

float2 chroma(float3 rgb) {
    float y = dot(rgb, float3(0.2126, 0.7152, 0.0722));
    return float2((rgb.b - y) * 0.5389, (rgb.r - y) * 0.6350);
}

float4 ps_main(Vertex v) : SV_Target {
    float4 c;
    if (shape.w > 0) {
        float2 s = rect.zw;
        c = picture.Sample(linear_sampler, v.uv) * 0.25;
        c += (picture.Sample(linear_sampler, v.uv + float2(s.x, 0)) + picture.Sample(linear_sampler, v.uv - float2(s.x, 0))
            + picture.Sample(linear_sampler, v.uv + float2(0, s.y)) + picture.Sample(linear_sampler, v.uv - float2(0, s.y))) * 0.125;
        c += (picture.Sample(linear_sampler, v.uv + s) + picture.Sample(linear_sampler, v.uv - s)
            + picture.Sample(linear_sampler, v.uv + float2(s.x, -s.y)) + picture.Sample(linear_sampler, v.uv + float2(-s.x, s.y))) * 0.0625;
    } else {
        c = picture.Sample(linear_sampler, v.uv);
    }
    if (key_params.w > 0) {
        c.a = 1;
    }
    if (key.w > 0) {
        float distance_to_key = distance(chroma(c.rgb), chroma(key.rgb));
        float base = distance_to_key - key_params.x;
        float mask = pow(saturate(base / max(key_params.y, 0.0001)), 1.5);
        float spill = pow(saturate(base / max(key_params.z, 0.0001)), 1.5);
        float grey = dot(c.rgb, float3(0.2126, 0.7152, 0.0722));
        c.rgb = lerp(float3(grey, grey, grey), c.rgb, spill);
        c.a *= mask;
    }
    if (grade.w > 0) {
        c.rgb = (c.rgb - 0.5) * (1 + grade.y) + 0.5 + grade.x * 0.5;
        float grey = dot(c.rgb, float3(0.2126, 0.7152, 0.0722));
        c.rgb = saturate(lerp(float3(grey, grey, grey), c.rgb, 1 + grade.z));
    }
    float2 half_size = rect.xy * 0.5;
    float radius = min(shape.x, min(half_size.x, half_size.y));
    float2 q = abs(v.local - half_size) - half_size + radius;
    float d = length(max(q, 0)) + min(max(q.x, q.y), 0) - radius;
    if (shape.y > 0) {
        float b = smoothstep(-shape.y - 0.5, -shape.y + 0.5, d);
        c.rgb = lerp(c.rgb, border_color.rgb, b);
        c.a = lerp(c.a, border_color.a, b);
    }
    c.a *= (1 - smoothstep(-0.5, 0.5, d)) * shape.z;
    c.rgb *= tint.rgb;
    return c;
}
"#;

/// The shader's constants, as `cbuffer Params`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Params {
    dst: [f32; 4],
    uv: [f32; 4],
    rect: [f32; 4],
    shape: [f32; 4],
    border_color: [f32; 4],
    key: [f32; 4],
    key_params: [f32; 4],
    tint: [f32; 4],
    grade: [f32; 4],
}

/// Compiles one entry point of the shader (`vs_4_0` or `ps_4_0`).
pub fn compile(entry: PCSTR, target: PCSTR) -> std::result::Result<Vec<u8>, String> {
    compile_source(SHADER, s!("compositor.hlsl"), entry, target)
}

/// Compiles one entry point of `source`.
pub(super) fn compile_source(source: &str, name: PCSTR, entry: PCSTR, target: PCSTR) -> std::result::Result<Vec<u8>, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let compiled = unsafe {
        D3DCompile(source.as_ptr().cast(), source.len(), name, None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut errors))
    };
    let bytes = |blob: &ID3DBlob| unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec() };
    match (compiled, code) {
        (Ok(()), Some(code)) => Ok(bytes(&code)),
        (result, _) => {
            let message = errors.as_ref().map(|e| String::from_utf8_lossy(&bytes(e)).into_owned()).unwrap_or_default();
            Err(format!("{} {}", result.err().map(|e| e.to_string()).unwrap_or_default(), message.trim()))
        }
    }
}

/// The compositor's own shader compiled: (vertex, pixel).
type MainBytecode = std::result::Result<(Vec<u8>, Vec<u8>), String>;

fn main_bytecode() -> &'static MainBytecode {
    static MAIN: OnceLock<MainBytecode> = OnceLock::new();
    MAIN.get_or_init(|| Ok((compile(s!("vs_main"), s!("vs_4_0"))?, compile(s!("ps_main"), s!("ps_4_0"))?)))
}

/// A picture on the GPU, ready to be drawn.
pub(super) struct Layer {
    pub(super) texture: ID3D11Texture2D,
    pub(super) view: ID3D11ShaderResourceView,
    pub(super) size: Size,
}

/// A texture that can be drawn into and drawn from.
pub(super) struct Target {
    pub(super) texture: ID3D11Texture2D,
    pub(super) rtv: ID3D11RenderTargetView,
    pub(super) view: ID3D11ShaderResourceView,
    pub(super) size: Size,
}

pub(super) fn texture_desc((w, h): Size, format: DXGI_FORMAT, bind: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

pub(super) fn layer(device: &ID3D11Device, size: Size, format: DXGI_FORMAT, data: Option<(&[u8], u32)>) -> Result<Layer> {
    let desc = texture_desc(size, format, D3D11_BIND_SHADER_RESOURCE.0 as u32);
    let init = data.map(|(bytes, pitch)| D3D11_SUBRESOURCE_DATA { pSysMem: bytes.as_ptr().cast(), SysMemPitch: pitch, SysMemSlicePitch: 0 });
    let mut texture = None;
    let mut view = None;
    unsafe {
        device.CreateTexture2D(&desc, init.as_ref().map(|d| d as *const _), Some(&mut texture))?;
        let texture = texture.as_ref().expect("CreateTexture2D returned no texture");
        device.CreateShaderResourceView(texture, None, Some(&mut view))?;
    }
    Ok(Layer { texture: texture.expect("texture"), view: view.expect("CreateShaderResourceView returned no view"), size })
}

fn target(device: &ID3D11Device, size: Size) -> Result<Target> {
    target_of(device, size, DXGI_FORMAT_B8G8R8A8_UNORM)
}

pub(super) fn target_of(device: &ID3D11Device, size: Size, format: DXGI_FORMAT) -> Result<Target> {
    let desc = texture_desc(size, format, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32);
    let (mut texture, mut rtv, mut view) = (None, None, None);
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = texture.as_ref().expect("CreateTexture2D returned no texture");
        device.CreateRenderTargetView(texture, None, Some(&mut rtv))?;
        device.CreateShaderResourceView(texture, None, Some(&mut view))?;
    }
    Ok(Target { texture: texture.expect("texture"), rtv: rtv.expect("view"), view: view.expect("view"), size })
}

/// The preview picture made on the GPU: the canvas scaled down (in halves, then to its size) into
/// an RGBA target, copied into one of two staging textures in turn, read back once the copy is
/// done. The CPU only copies its rows.
struct Preview {
    target: Target,
    /// Halves of the canvas between it and the preview, largest first.
    steps: Vec<Target>,
    staging: [ID3D11Texture2D; 2],
    /// The staging texture copied into last and not read yet.
    pending: Option<usize>,
    next: usize,
}

/// A preview picture asked for with `queue_preview`.
pub enum PreviewRead {
    /// RGBA rows, packed, and the size.
    Ready(Vec<u8>, [usize; 2]),
    /// The GPU has not finished it yet.
    Busy,
    /// None was asked for.
    Nothing,
}

/// The preview's size for a canvas drawn `width` pixels wide: at most the canvas, at least 64.
fn preview_size((w, h): Size, width: usize) -> Size {
    let pw = (width as u32).clamp(64.min(w), w.max(1));
    (pw, (h as u64 * pw as u64 / w.max(1) as u64).max(1) as u32)
}

pub struct Compositor {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    constants: ID3D11Buffer,
    blend: ID3D11BlendState,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
    canvas: Target,
    /// Takes the capture's pictures in, and holds the one to draw.
    capture: Intake,
    camera: Option<Layer>,
    bitmaps: HashMap<u64, Layer>,
    /// The canvas as it was when a fade started.
    previous: Option<Target>,
    /// Small targets for the blurred fill.
    blur: Option<(Target, Target)>,
    fade: Option<(Instant, Duration)>,
    composition: Composition,
    dirty: bool,
    preview: Option<Preview>,
}

impl Compositor {
    pub fn new(device: &ID3D11Device, canvas: Size) -> std::result::Result<Self, String> {
        let (vs_code, ps_code) = main_bytecode().as_ref().map_err(Clone::clone)?;
        let mut intake = Some(Intake::new(device)?);
        let mut make = || -> Result<Self> {
            let (mut vs, mut ps, mut constants, mut blend, mut sampler, mut raster) = (None, None, None, None, None, None);
            unsafe {
                device.CreateVertexShader(vs_code, None, Some(&mut vs))?;
                device.CreatePixelShader(ps_code, None, Some(&mut ps))?;
                let cb = D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
                device.CreateBuffer(&cb, None, Some(&mut constants))?;
                // Straight alpha: the colour by its alpha over what is there.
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
                device.CreateBlendState(&blend_desc, Some(&mut blend))?;
                let sampler_desc = D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                device.CreateSamplerState(&sampler_desc, Some(&mut sampler))?;
                let raster_desc = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() };
                device.CreateRasterizerState(&raster_desc, Some(&mut raster))?;
                // Several threads draw on this device (capture, camera, encoder, preview).
                let _ = device.GetImmediateContext()?.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            }
            Ok(Self {
                device: device.clone(),
                context: unsafe { device.GetImmediateContext()? },
                vs: vs.expect("vertex shader"),
                ps: ps.expect("pixel shader"),
                constants: constants.expect("constant buffer"),
                blend: blend.expect("blend state"),
                sampler: sampler.expect("sampler"),
                raster: raster.expect("rasterizer"),
                canvas: target(device, canvas)?,
                capture: intake.take().expect("made above"),
                camera: None,
                bitmaps: HashMap::new(),
                previous: None,
                blur: None,
                fade: None,
                composition: Composition { canvas, layers: Vec::new() },
                dirty: true,
                preview: None,
            })
        };
        make().map_err(|e| e.to_string())
    }

    pub fn canvas(&self) -> &ID3D11Texture2D {
        &self.canvas.texture
    }

    #[cfg(test)]
    pub fn capture_size(&self) -> Option<Size> {
        self.capture.shown().map(|(_, size)| size)
    }

    /// A capture picture on this compositor's device.
    pub fn set_capture(&mut self, source: &ID3D11Texture2D) -> Result<()> {
        self.dirty = true;
        self.capture.take(source)
    }

    /// A capture picture read back from another graphics card: rows `pitch` bytes apart, in `format`.
    pub fn upload_capture(&mut self, size: Size, format: DXGI_FORMAT, data: &[u8], pitch: u32) -> Result<()> {
        self.dirty = true;
        self.capture.take_rows(size, format, data, pitch)
    }

    pub fn clear_capture(&mut self) {
        self.capture.clear();
        self.dirty = true;
    }

    /// The newest webcam picture (top-down BGRA).
    pub fn set_camera(&mut self, frame: &CameraFrame) -> Result<()> {
        let size = (frame.width, frame.height);
        if frame.width == 0 || frame.height == 0 || frame.bgra.len() < (frame.width * frame.height * 4) as usize {
            return Ok(());
        }
        match &self.camera {
            Some(c) if c.size == size => unsafe { self.context.UpdateSubresource(&c.texture, 0, None, frame.bgra.as_ptr().cast(), frame.width * 4, 0) },
            _ => self.camera = Some(layer(&self.device, size, DXGI_FORMAT_B8G8R8A8_UNORM, Some((&frame.bgra, frame.width * 4)))?),
        }
        self.dirty = true;
        Ok(())
    }

    pub fn clear_camera(&mut self) {
        self.camera = None;
        self.dirty = true;
    }

    /// What to draw from now on. The pictures of images and texts new to it go to the GPU now;
    /// those no longer drawn are let go.
    pub fn set_composition(&mut self, composition: Composition) -> Result<()> {
        let mut created = Vec::new();
        for l in &composition.layers {
            if let Content::Bitmap(b) = &l.content
                && !self.bitmaps.contains_key(&b.id)
                && !created.iter().any(|(id, _)| *id == b.id)
            {
                created.push((b.id, layer(&self.device, (b.width, b.height), DXGI_FORMAT_R8G8B8A8_UNORM, Some((&b.rgba, b.width * 4)))?));
            }
        }
        for (id, tex) in created {
            self.bitmaps.insert(id, tex);
        }
        let used: Vec<u64> = composition.layers.iter().filter_map(|l| if let Content::Bitmap(b) = &l.content { Some(b.id) } else { None }).collect();
        self.bitmaps.retain(|id, _| used.contains(id));
        self.composition = composition;
        self.dirty = true;
        Ok(())
    }

    /// Keeps the canvas as it is now, to fade from it to what is drawn next over `duration`.
    pub fn start_fade(&mut self, duration: Duration) -> Result<()> {
        if self.previous.as_ref().is_none_or(|p| p.size != self.canvas.size) {
            self.previous = Some(target(&self.device, self.canvas.size)?);
        }
        let previous = self.previous.as_ref().expect("set above");
        unsafe { self.context.CopyResource(&previous.texture, &self.canvas.texture) };
        self.fade = Some((Instant::now(), duration));
        self.dirty = true;
        Ok(())
    }

    /// Whether a fade is going on.
    pub fn fading(&self) -> bool {
        self.fade.is_some()
    }

    /// Draws the canvas again if anything changed since (or a fade goes on); whether it did.
    pub fn compose(&mut self) -> Result<bool> {
        self.compose_at(Instant::now())
    }

    fn compose_at(&mut self, now: Instant) -> Result<bool> {
        if !self.dirty && self.fade.is_none() {
            return Ok(false);
        }
        let ctx = self.context.clone();
        let canvas = self.canvas.size;
        unsafe {
            self.bind_pipeline();
            self.bind_target(&self.canvas.rtv.clone(), canvas);
            ctx.ClearRenderTargetView(&self.canvas.rtv, &[0.0, 0.0, 0.0, 1.0]);
        }
        let layers = self.composition.layers.clone();
        for l in &layers {
            let Some((view, size)) = self.view_of(&l.content) else { continue };
            let Some(crop) = l.effective_crop(size) else { continue };
            let placed = l.placed(canvas, size, crop);
            if l.blur_fill {
                self.draw_blurred_fill(&view, size, crop)?;
            }
            let chroma = l.chroma.map(|k| ([k.color[0] as f32 / 255.0, k.color[1] as f32 / 255.0, k.color[2] as f32 / 255.0, 1.0], [k.similarity.clamp(0.0, 1.0), k.smoothness.clamp(0.0, 1.0), k.spill.clamp(0.0, 1.0)]));
            let params = Params {
                shape: [l.radius_px(placed.dst), l.border.max(0.0), l.opacity.clamp(0.0, 1.0), 0.0],
                border_color: [l.border_color[0] as f32 / 255.0, l.border_color[1] as f32 / 255.0, l.border_color[2] as f32 / 255.0, 1.0],
                key: chroma.map_or([0.0; 4], |c| c.0),
                key_params: { let p = chroma.map_or([0.0; 3], |c| c.1); [p[0], p[1], p[2], if l.opaque { 1.0 } else { 0.0 }] },
                tint: [1.0; 4],
                grade: l.webcam.map_or([0.0; 4], |s| {
                    // A hand-edited file may say anything: kept within range, and flat is not graded at all.
                    let unit = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
                    let g = [unit(s.color.brightness), unit(s.color.contrast), unit(s.color.saturation)];
                    if g == [0.0; 3] { [0.0; 4] } else { [g[0], g[1], g[2], 1.0] }
                }),
                ..Params::default()
            };
            self.draw(&view, canvas, placed.dst, placed.uv, params);
        }
        if let Some((start, duration)) = self.fade {
            let t = now.duration_since(start).as_secs_f32() / duration.as_secs_f32().max(1e-3);
            match &self.previous {
                Some(previous) if t < 1.0 => {
                    let view = previous.view.clone();
                    let full = RectF { x: 0.0, y: 0.0, w: canvas.0 as f32, h: canvas.1 as f32 };
                    let params = Params { shape: [0.0, 0.0, 1.0 - t, 0.0], key_params: [0.0, 0.0, 0.0, 1.0], tint: [1.0; 4], ..Params::default() };
                    self.draw(&view, canvas, full, [0.0, 0.0, 1.0, 1.0], params);
                }
                _ => self.fade = None,
            }
        }
        unsafe {
            // Nothing stays bound that the encoder or the next capture copy writes to.
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.context.OMSetRenderTargets(None, None);
        }
        self.dirty = false;
        Ok(true)
    }

    /// The shader, its constants, sampler, blending and rasterizer, for drawing quads.
    unsafe fn bind_pipeline(&self) {
        let ctx = &self.context;
        unsafe {
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.IASetInputLayout(None);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.ps, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            ctx.OMSetBlendState(&self.blend, None, u32::MAX);
            ctx.RSSetState(&self.raster);
        }
    }

    fn view_of(&self, content: &Content) -> Option<(ID3D11ShaderResourceView, Size)> {
        let l = match content {
            Content::Capture => return self.capture.shown().map(|(view, size)| (view.clone(), size)),
            Content::Camera => self.camera.as_ref()?,
            Content::Bitmap(b) => self.bitmaps.get(&b.id)?,
        };
        Some((l.view.clone(), l.size))
    }

    unsafe fn bind_target(&self, rtv: &ID3D11RenderTargetView, (w, h): Size) {
        let viewport = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0 };
        unsafe {
            self.context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            self.context.RSSetViewports(Some(&[viewport]));
        }
    }

    /// One quad of `view` at `dst` (pixels of a `target`-sized target), `uv` of it.
    fn draw(&self, view: &ID3D11ShaderResourceView, target: Size, dst: RectF, uv: [f32; 4], mut params: Params) {
        let (tw, th) = (target.0 as f32, target.1 as f32);
        params.dst = [dst.x / tw * 2.0 - 1.0, 1.0 - dst.y / th * 2.0, (dst.x + dst.w) / tw * 2.0 - 1.0, 1.0 - (dst.y + dst.h) / th * 2.0];
        params.uv = uv;
        params.rect[0] = dst.w;
        params.rect[1] = dst.h;
        unsafe {
            self.context.UpdateSubresource(&self.constants, 0, None, (&raw const params).cast(), 0, 0);
            self.context.PSSetShaderResources(0, Some(&[Some(view.clone())]));
            self.context.Draw(4, 0);
        }
    }

    /// A blurred copy of the picture filling the whole canvas (Fit + Blur on a vertical canvas):
    /// drawn small, blurred twice, and stretched back over the canvas a little darker.
    fn draw_blurred_fill(&mut self, view: &ID3D11ShaderResourceView, size: Size, crop: Crop) -> Result<()> {
        let canvas = self.canvas.size;
        let small = ((canvas.0 / 10).max(2), (canvas.1 / 10).max(2));
        if self.blur.as_ref().is_none_or(|(a, _)| a.size != small) {
            self.blur = Some((target(&self.device, small)?, target(&self.device, small)?));
        }
        let (a, b) = self.blur.as_ref().map(|(a, b)| ((a.rtv.clone(), a.view.clone()), (b.rtv.clone(), b.view.clone()))).expect("set above");
        let all = |s: Size| RectF { x: 0.0, y: 0.0, w: s.0 as f32, h: s.1 as f32 };
        let fill = DrawLayer {
            frame: crate::scene::Frame::Box { rect: crate::scene::Transform::default(), fit: crate::scene::Fit::Fill, upscale: true },
            ..crate::scene::Composition::capture_only((1, 1), None, false, None).layers[0].clone()
        };
        let placed = fill.placed(small, size, crop);
        let blur = |step: [f32; 2], tint: f32| Params { rect: [0.0, 0.0, step[0], step[1]], shape: [0.0, 0.0, 1.0, 1.0], key_params: [0.0, 0.0, 0.0, 1.0], tint: [tint, tint, tint, 1.0], ..Params::default() };
        let uv_per_pixel = [(placed.uv[2] - placed.uv[0]).abs() / small.0 as f32, (placed.uv[3] - placed.uv[1]).abs() / small.1 as f32];
        let texel = [1.5 / small.0 as f32, 1.5 / small.1 as f32];
        unsafe {
            self.bind_target(&a.0, small);
            self.draw(view, small, all(small), placed.uv, blur(uv_per_pixel, 1.0));
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.bind_target(&b.0, small);
            self.draw(&a.1, small, all(small), [0.0, 0.0, 1.0, 1.0], blur(texel, 1.0));
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.bind_target(&self.canvas.rtv.clone(), canvas);
            self.draw(&b.1, canvas, all(canvas), [0.0, 0.0, 1.0, 1.0], blur(texel, 0.7));
        }
        Ok(())
    }

    /// Whether an output (recording, replay buffer, stream) draws on this canvas.
    pub fn read_canvas(&self) -> Result<(u32, u32, Vec<u8>)> {
        let (w, h) = self.canvas.size;
        let mut staging_desc = texture_desc((w, h), DXGI_FORMAT_B8G8R8A8_UNORM, 0);
        staging_desc.Usage = D3D11_USAGE_STAGING;
        staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut staging = None;
        unsafe {
            self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
            let staging = staging.expect("CreateTexture2D returned no texture");
            self.context.CopyResource(&staging, &self.canvas.texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let pitch = mapped.RowPitch as usize;
            let bgra = std::slice::from_raw_parts(mapped.pData as *const u8, pitch * h as usize);
            let rgba = crate::capture::bgra_to_rgba(bgra, w as usize, h as usize, pitch);
            self.context.Unmap(&staging, 0);
            Ok((w, h, rgba))
        }
    }

    /// Scales the canvas down on the GPU to `width` pixels wide (at most its own), as RGBA, and
    /// starts copying it back: `take_preview` reads it once the GPU is done, without the CPU
    /// waiting on the whole pipeline or touching more than the preview's own pixels.
    pub fn queue_preview(&mut self, width: usize) -> Result<()> {
        let size = preview_size(self.canvas.size, width);
        // Halves first, so each step reads at most four texels a pixel: sharp, without aliasing.
        let mut steps = Vec::new();
        let mut step = self.canvas.size;
        while step.0 > size.0 * 2 {
            step = ((step.0 / 2).max(size.0), (step.1 / 2).max(size.1));
            steps.push(step);
        }
        let current = self.preview.as_ref().map(|p| (p.target.size, p.steps.iter().map(|t| t.size).collect::<Vec<_>>()));
        if current.as_ref() != Some(&(size, steps.clone())) {
            let staging = || -> Result<ID3D11Texture2D> {
                let mut desc = texture_desc(size, DXGI_FORMAT_R8G8B8A8_UNORM, 0);
                desc.Usage = D3D11_USAGE_STAGING;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut made = None;
                unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut made))? };
                Ok(made.expect("CreateTexture2D returned no texture"))
            };
            self.preview = Some(Preview {
                target: target_of(&self.device, size, DXGI_FORMAT_R8G8B8A8_UNORM)?,
                steps: steps.iter().map(|&s| target(&self.device, s)).collect::<Result<_>>()?,
                staging: [staging()?, staging()?],
                pending: None,
                next: 0,
            });
        }
        let preview = self.preview.as_ref().expect("set above");
        let copy = Params { shape: [0.0, 0.0, 1.0, 0.0], key_params: [0.0, 0.0, 0.0, 1.0], tint: [1.0; 4], ..Params::default() };
        let full = |s: Size| RectF { x: 0.0, y: 0.0, w: s.0 as f32, h: s.1 as f32 };
        let mut source = self.canvas.view.clone();
        unsafe {
            self.bind_pipeline();
            for t in preview.steps.iter().chain([&preview.target]) {
                self.bind_target(&t.rtv, t.size);
                self.draw(&source, t.size, full(t.size), [0.0, 0.0, 1.0, 1.0], copy);
                self.context.PSSetShaderResources(0, Some(&[None]));
                source = t.view.clone();
            }
            self.context.OMSetRenderTargets(None, None);
            let slot = preview.next;
            self.context.CopyResource(&preview.staging[slot], &preview.target.texture);
            self.context.Flush();
            let preview = self.preview.as_mut().expect("set above");
            (preview.pending, preview.next) = (Some(slot), slot ^ 1);
        }
        Ok(())
    }

    /// The preview picture `queue_preview` started, if the GPU has made it (`wait`: waiting for it).
    pub fn take_preview(&mut self, wait: bool) -> Result<PreviewRead> {
        let Some(preview) = self.preview.as_mut() else { return Ok(PreviewRead::Nothing) };
        let Some(slot) = preview.pending else { return Ok(PreviewRead::Nothing) };
        let (w, h) = (preview.target.size.0 as usize, preview.target.size.1 as usize);
        let staging = &preview.staging[slot];
        let flags = if wait { 0 } else { D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32 };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            match self.context.Map(staging, 0, D3D11_MAP_READ, flags, Some(&mut mapped)) {
                Err(e) if e.code() == DXGI_ERROR_WAS_STILL_DRAWING => return Ok(PreviewRead::Busy),
                result => result?,
            }
            let pitch = mapped.RowPitch as usize;
            let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, pitch * h);
            let mut rgba = Vec::with_capacity(w * h * 4);
            for row in bytes.chunks(pitch).take(h) {
                rgba.extend_from_slice(&row[..w * 4]);
            }
            self.context.Unmap(staging, 0);
            preview.pending = None;
            Ok(PreviewRead::Ready(rgba, [w, h]))
        }
    }

    /// The canvas scaled down to `width` pixels wide (at most its own), as RGBA, waiting for it.
    #[cfg(test)]
    pub fn read_preview(&mut self, width: usize) -> Result<(Vec<u8>, [usize; 2])> {
        self.queue_preview(width)?;
        match self.take_preview(true)? {
            PreviewRead::Ready(rgba, size) => Ok((rgba, size)),
            _ => Err(windows::core::Error::from(DXGI_ERROR_WAS_STILL_DRAWING)),
        }
    }
}

/// Carries capture pictures from the capture's graphics device to the stage's: through a texture
/// both share, guarded by its keyed mutex, on the same graphics card; read back to memory and
/// uploaded again from another card (a laptop's screen on one GPU, Mirilla's on the other).
pub struct Bridge {
    /// The capture device it serves (its pointer, to notice another one).
    from: usize,
    shared: Option<SharedTexture>,
    /// Sharing failed: another graphics card.
    across_cards: bool,
    staging: Option<ID3D11Texture2D>,
}

struct SharedTexture {
    size: Size,
    format: DXGI_FORMAT,
    near: ID3D11Texture2D,
    near_lock: IDXGIKeyedMutex,
    far: ID3D11Texture2D,
    far_lock: IDXGIKeyedMutex,
}

/// How long either side waits for the other's copy.
const SYNC_WAIT_MS: u32 = 100;

impl Bridge {
    fn new(from: &ID3D11Device) -> Self {
        Self { from: from.as_raw() as usize, shared: None, across_cards: false, staging: None }
    }

    fn shared_texture(&mut self, from: &ID3D11Device, to: &ID3D11Device, size: Size, format: DXGI_FORMAT) -> Result<&SharedTexture> {
        if self.shared.as_ref().is_none_or(|s| s.size != size || s.format != format) {
            self.shared = None;
            let mut desc = texture_desc(size, format, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32);
            desc.MiscFlags = D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0 as u32;
            let mut near = None;
            unsafe { from.CreateTexture2D(&desc, None, Some(&mut near))? };
            let near = near.expect("CreateTexture2D returned no texture");
            let handle = unsafe { near.cast::<IDXGIResource>()?.GetSharedHandle()? };
            let mut far: Option<ID3D11Texture2D> = None;
            unsafe { to.OpenSharedResource(handle, &mut far)? };
            let far = far.expect("OpenSharedResource returned no texture");
            self.shared = Some(SharedTexture { size, format, near_lock: near.cast()?, near, far_lock: far.cast()?, far });
        }
        Ok(self.shared.as_ref().expect("set above"))
    }

    /// Hands `texture` (on `device`) over to the compositor (on another device).
    fn send(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, texture: &ID3D11Texture2D, comp: &Mutex<Compositor>) -> Result<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        let (size, format) = ((desc.Width, desc.Height), plain(desc.Format));
        if !self.across_cards {
            let to = comp.lock().unwrap().device.clone();
            match self.shared_texture(device, &to, size, format) {
                Ok(shared) => unsafe {
                    shared.near_lock.AcquireSync(0, SYNC_WAIT_MS)?;
                    context.CopyResource(&shared.near, texture);
                    shared.near_lock.ReleaseSync(0)?;
                    let mut comp = comp.lock().unwrap();
                    shared.far_lock.AcquireSync(0, SYNC_WAIT_MS)?;
                    let taken = comp.set_capture(&shared.far);
                    shared.far_lock.ReleaseSync(0)?;
                    return taken;
                },
                Err(_) => self.across_cards = true,
            }
        }
        // Another graphics card: through memory.
        let same = self.staging.as_ref().is_some_and(|s| {
            let mut have = D3D11_TEXTURE2D_DESC::default();
            unsafe { s.GetDesc(&mut have) };
            (have.Width, have.Height) == size && have.Format == format
        });
        if !same {
            let mut sd = texture_desc(size, format, 0);
            sd.Usage = D3D11_USAGE_STAGING;
            sd.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut made = None;
            unsafe { device.CreateTexture2D(&sd, None, Some(&mut made))? };
            self.staging = made;
        }
        let staging = self.staging.as_ref().expect("set above");
        unsafe {
            context.CopyResource(staging, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, mapped.RowPitch as usize * size.1 as usize);
            let uploaded = comp.lock().unwrap().upload_capture(size, format, bytes, mapped.RowPitch);
            context.Unmap(staging, 0);
            uploaded
        }
    }
}

/// The canvas of a session, its compositor and the graphics device they are on. The capture,
/// the camera, the encoder and the preview all reach it from their own threads; the compositor's
/// lock keeps each one's GPU commands together.
pub struct Stage {
    pub device: ID3D11Device,
    pub size: Size,
    comp: Mutex<Compositor>,
    bridge: Mutex<Option<Bridge>>,
    /// Counts the canvases drawn.
    drawn: AtomicU64,
    /// Capture pictures left out (`Intake::held`).
    held: Arc<AtomicU64>,
    /// Counts the changes to what is drawn (a capture or camera picture, the layers, a fade):
    /// the preview waits on `changed` for the next one instead of polling.
    version: Mutex<u64>,
    changed: Condvar,
}

// D3D11 devices are free-threaded, and the immediate context is multithread-protected and only
// used with the compositor's lock held.
unsafe impl Send for Stage {}
unsafe impl Sync for Stage {}

impl Stage {
    pub fn new(device: &ID3D11Device, size: Size) -> std::result::Result<Self, String> {
        let comp = Compositor::new(device, size)?;
        Ok(Self {
            device: device.clone(),
            size,
            held: comp.capture.held(),
            comp: Mutex::new(comp),
            bridge: Mutex::new(None),
            drawn: AtomicU64::new(0),
            version: Mutex::new(0),
            changed: Condvar::new(),
        })
    }

    /// Something drawn changed: wakes the preview.
    fn changed(&self) {
        *self.version.lock().unwrap() += 1;
        self.changed.notify_all();
    }

    /// The number of changes so far.
    pub fn version(&self) -> u64 {
        *self.version.lock().unwrap()
    }

    /// Waits up to `timeout` for a change after `seen`; the version then.
    pub fn wait_change(&self, seen: u64, timeout: Duration) -> u64 {
        let version = self.version.lock().unwrap();
        let (version, _) = self.changed.wait_timeout_while(version, timeout, |v| *v == seen).unwrap();
        *version
    }

    /// Whether a fade between scenes is going on (the canvas changes every frame).
    pub fn fading(&self) -> bool {
        self.lock().fading()
    }

    /// The compositor, locked: GPU work on the canvas happens with it held.
    pub fn lock(&self) -> MutexGuard<'_, Compositor> {
        self.comp.lock().unwrap()
    }

    /// How many capture pictures that came too dark were left out so far (`picture::Intake`).
    pub fn held_captures(&self) -> u64 {
        self.held.load(Ordering::Relaxed)
    }

    /// A capture picture, from whichever device the capture runs on.
    pub fn push_capture(&self, device: &ID3D11Device, context: &ID3D11DeviceContext, texture: &ID3D11Texture2D) -> Result<()> {
        let sent = if device.as_raw() == self.device.as_raw() {
            self.lock().set_capture(texture)
        } else {
            let mut bridge = self.bridge.lock().unwrap();
            if bridge.as_ref().is_none_or(|b| b.from != device.as_raw() as usize) {
                *bridge = Some(Bridge::new(device));
            }
            bridge.as_mut().expect("set above").send(device, context, texture, &self.comp)
        };
        if sent.is_ok() {
            self.changed();
        }
        sent
    }

    /// The capture stopped (another scene, or it changed): its last picture goes.
    pub fn clear_capture(&self) {
        self.lock().clear_capture();
        *self.bridge.lock().unwrap() = None;
        self.changed();
    }

    pub fn push_camera(&self, frame: &CameraFrame) {
        if self.lock().set_camera(frame).is_ok() {
            self.changed();
        }
    }

    pub fn clear_camera(&self) {
        self.lock().clear_camera();
        self.changed();
    }

    pub fn set_composition(&self, composition: Composition) {
        if self.lock().set_composition(composition).is_ok() {
            self.changed();
        }
    }

    pub fn start_fade(&self, duration: Duration) {
        if self.lock().start_fade(duration).is_ok() {
            self.changed();
        }
    }

    /// Composes the canvas if anything changed, then runs `then` with the compositor still
    /// locked (the encoder converts the canvas so, with nothing drawn in between).
    pub fn compose_then<R>(&self, then: impl FnOnce() -> R) -> Result<R> {
        let mut comp = self.lock();
        if comp.compose()? {
            self.drawn.fetch_add(1, Ordering::Release);
        }
        let result = then();
        drop(comp);
        Ok(result)
    }

    /// The canvas as it is, drawn first if needed: what a screenshot saves.
    pub fn snapshot(&self) -> Result<(u32, u32, Vec<u8>)> {
        let mut comp = self.lock();
        comp.compose()?;
        comp.read_canvas()
    }

    #[cfg(test)]
    pub fn capture_size(&self) -> Option<Size> {
        self.lock().capture_size()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Place;
    use crate::overlay::Bitmap;
    use crate::scene::{CaptureItem, ChromaKey, ColorCorrection, Fit, Frame, IdSource, ImageItem, LayerKind, Scene, Transform, WebcamItem, WebcamStyle};
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT};
    use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice};

    fn gpu() -> Option<ID3D11Device> {
        let mut device = None;
        // Without a graphics card (a CI runner), Windows' own software one.
        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            if unsafe { D3D11CreateDevice(None, driver, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None) }.is_ok() {
                break;
            }
        }
        device
    }

    /// A `size` BGRA texture on `device`, one colour all over (given as RGBA).
    fn solid(device: &ID3D11Device, size: Size, [r, g, b, a]: [u8; 4]) -> ID3D11Texture2D {
        let pixels = [b, g, r, a].repeat((size.0 * size.1) as usize);
        layer(device, size, DXGI_FORMAT_B8G8R8A8_UNORM, Some((&pixels, size.0 * 4))).unwrap().texture
    }

    fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * width + x) * 4) as usize;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    }

    fn near(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
    }

    #[test]
    fn the_shader_compiles_for_shader_model_4() {
        for (entry, target) in [(s!("vs_main"), s!("vs_4_0")), (s!("ps_main"), s!("ps_4_0"))] {
            let code = compile(entry, target).unwrap();
            assert!(code.len() > 100, "{} bytes", code.len());
        }
        let e = compile(s!("no_such_entry"), s!("ps_4_0")).unwrap_err();
        assert!(!e.is_empty());
    }

    #[test]
    fn layers_are_blended_bottom_to_top_with_their_alpha_and_opacity() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (64, 64);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        // A red screen, a half-transparent blue picture over its left half, a green one at half
        // opacity over the bottom right quarter.
        comp.set_capture(&solid(&device, (32, 32), [255, 0, 0, 0])).unwrap();
        let mut ids = IdSource::after(&[]);
        let mut scene = Scene::default();
        scene.add(&mut ids, LayerKind::Display(CaptureItem::default()), Transform::default());
        let blue = scene.add(&mut ids, LayerKind::Image(ImageItem::default()), Transform::at(0.0, 0.0, 0.5, 1.0));
        let green = scene.add(&mut ids, LayerKind::Image(ImageItem::default()), Transform { opacity: 0.5, ..Transform::at(0.5, 0.5, 0.5, 0.5) });
        let pictures = [(blue, Arc::new(Bitmap::solid(8, 16, [0, 0, 255, 128]))), (green, Arc::new(Bitmap::solid(8, 8, [0, 255, 0, 255])))];
        let composition = scene.composition(canvas, |item| pictures.iter().find(|(id, _)| *id == item.id).map(|(_, b)| b.clone()));
        assert_eq!(composition.layers.len(), 3);
        comp.set_composition(composition).unwrap();
        assert!(comp.compose().unwrap());
        assert!(!comp.compose().unwrap(), "nothing changed: not drawn again");
        let (w, _, rgba) = comp.read_canvas().unwrap();
        assert!(near(pixel(&rgba, w, 48, 8), [255, 0, 0, 255], 1), "the screen, its alpha ignored: {:?}", pixel(&rgba, w, 48, 8));
        assert!(near(pixel(&rgba, w, 8, 8), [127, 0, 128, 255], 2), "blue at half alpha over red: {:?}", pixel(&rgba, w, 8, 8));
        assert!(near(pixel(&rgba, w, 56, 56), [127, 128, 0, 255], 2), "green at half opacity: {:?}", pixel(&rgba, w, 56, 56));
    }

    #[test]
    fn the_webcam_is_mirrored_rounded_bordered_and_keyed() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (100, 100);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        comp.set_capture(&solid(&device, (100, 100), [0, 0, 0, 255])).unwrap();
        // A camera picture: green screen on the left, a red person on the right.
        let (cw, ch) = (40u32, 40u32);
        let bgra: Vec<u8> = (0..cw * ch).flat_map(|i| if i % cw < cw / 2 { [0x40, 0xB1, 0x00, 0] } else { [0, 0, 255, 0] }).collect();
        comp.set_camera(&CameraFrame { width: cw, height: ch, bgra }).unwrap();
        let style = WebcamStyle { flip_h: true, circle: true, border: 0.0, chroma: ChromaKey { enabled: true, ..ChromaKey::default() }, ..WebcamStyle::default() };
        let mut ids = IdSource::after(&[]);
        let mut scene = Scene::default();
        scene.add(&mut ids, LayerKind::Display(CaptureItem::default()), Transform::default());
        let webcam = WebcamItem { place: Place { x: 0.5, y: 0.5, width: 0.8 }, style, ..WebcamItem::default() };
        scene.add(&mut ids, LayerKind::Webcam(webcam), Transform::default());
        let composition = scene.composition(canvas, |_| None);
        let placed = composition.layers[1].placed(canvas, (cw, ch), composition.layers[1].effective_crop((cw, ch)).unwrap());
        comp.set_composition(composition).unwrap();
        comp.compose().unwrap();
        let (w, _, rgba) = comp.read_canvas().unwrap();
        let (cx, cy) = ((placed.dst.x + placed.dst.w / 2.0) as u32, (placed.dst.y + placed.dst.h / 2.0) as u32);
        let quarter = (placed.dst.w / 4.0) as u32;
        // Mirrored: the person shows on the left; the green screen, on the right, is keyed out.
        assert!(near(pixel(&rgba, w, cx - quarter, cy), [255, 0, 0, 255], 8), "{:?}", pixel(&rgba, w, cx - quarter, cy));
        assert!(near(pixel(&rgba, w, cx + quarter, cy), [0, 0, 0, 255], 8), "keyed out: {:?}", pixel(&rgba, w, cx + quarter, cy));
        // A circle: its box's corner shows what is under it.
        let corner = (placed.dst.x as u32 + 1, placed.dst.y as u32 + 1);
        assert!(near(pixel(&rgba, w, corner.0, corner.1), [0, 0, 0, 255], 8), "outside the circle: {:?}", pixel(&rgba, w, corner.0, corner.1));
        // With a white border, its edge is white.
        let mut bordered = scene.clone();
        if let Some(LayerKind::Webcam(item)) = bordered.webcam_item_mut().map(|i| &mut i.kind) {
            (item.style.chroma.enabled, item.style.border) = (false, 6.0 * 1080.0 / 100.0);
        }
        comp.set_composition(bordered.composition(canvas, |_| None)).unwrap();
        comp.compose().unwrap();
        let (_, _, rgba) = comp.read_canvas().unwrap();
        let top_edge = (cx, placed.dst.y as u32 + 2);
        assert!(near(pixel(&rgba, w, top_edge.0, top_edge.1), [255, 255, 255, 255], 12), "border: {:?}", pixel(&rgba, w, top_edge.0, top_edge.1));
    }

    #[test]
    fn the_webcam_colour_is_graded_only_when_asked() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (64, 64);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        // A camera picture of one colour: 200, 100, 50 (BGRA).
        let bgra = [50u8, 100, 200, 255].repeat((canvas.0 * canvas.1) as usize);
        comp.set_camera(&CameraFrame { width: canvas.0, height: canvas.1, bgra }).unwrap();
        let drawn = |color: ColorCorrection| {
            let mut ids = IdSource::after(&[]);
            let mut scene = Scene::default();
            let webcam = WebcamItem { place: Place { x: 0.5, y: 0.5, width: 0.8 }, style: WebcamStyle { color, ..WebcamStyle::default() }, ..WebcamItem::default() };
            scene.add(&mut ids, LayerKind::Webcam(webcam), Transform::default());
            scene.composition(canvas, |_| None)
        };
        let neutral = drawn(ColorCorrection::default());
        let layer = &neutral.layers[0];
        let placed = layer.placed(canvas, canvas, layer.effective_crop(canvas).unwrap());
        let (cx, cy) = ((placed.dst.x + placed.dst.w / 2.0) as u32, (placed.dst.y + placed.dst.h / 2.0) as u32);
        comp.set_composition(neutral).unwrap();
        comp.compose().unwrap();
        let (w, _, rgba) = comp.read_canvas().unwrap();
        let plain = pixel(&rgba, w, cx, cy);
        assert!(near(plain, [200, 100, 50, 255], 2), "neutral leaves the picture alone: {plain:?}");
        comp.set_composition(drawn(ColorCorrection { saturation: -1.0, ..ColorCorrection::default() })).unwrap();
        comp.compose().unwrap();
        let (_, _, rgba) = comp.read_canvas().unwrap();
        let grey = pixel(&rgba, w, cx, cy);
        assert!(grey[0].abs_diff(grey[1]) <= 2 && grey[1].abs_diff(grey[2]) <= 2, "no colour left: {grey:?}");
    }

    #[test]
    fn a_fade_goes_from_the_last_scene_to_the_next() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (32, 32);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        let only_capture = Composition::capture_only(canvas, None, false, None);
        comp.set_composition(only_capture.clone()).unwrap();
        comp.set_capture(&solid(&device, canvas, [255, 255, 255, 255])).unwrap();
        comp.compose().unwrap();
        comp.start_fade(Duration::from_secs(1)).unwrap();
        // The next scene is black (its capture is gone).
        comp.clear_capture();
        let start = comp.fade.unwrap().0;
        let at = |comp: &mut Compositor, ms: u64| {
            comp.compose_at(start + Duration::from_millis(ms)).unwrap();
            pixel(&comp.read_canvas().unwrap().2, canvas.0, 16, 16)
        };
        let early = at(&mut comp, 100);
        let half = at(&mut comp, 500);
        let late = at(&mut comp, 900);
        assert!(early[0] > half[0] && half[0] > late[0], "{early:?} {half:?} {late:?}");
        assert!(near(half, [128, 128, 128, 255], 8), "{half:?}");
        assert!(comp.fading());
        assert_eq!(at(&mut comp, 1100), [0, 0, 0, 255]);
        assert!(!comp.fading());
    }

    #[test]
    fn a_blurred_copy_fills_the_room_around_a_fitted_screen() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (90, 160);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        comp.set_capture(&solid(&device, (160, 90), [200, 100, 50, 255])).unwrap();
        let mut ids = IdSource::after(&[]);
        let mut scene = Scene::default();
        scene.add(&mut ids, LayerKind::Display(CaptureItem { fit: Fit::Contain, blur_fill: true, ..CaptureItem::default() }), Transform::default());
        let composition = scene.composition(canvas, |_| None);
        assert!(matches!(composition.layers[0].frame, Frame::Box { fit: Fit::Contain, .. }));
        comp.set_composition(composition).unwrap();
        comp.compose().unwrap();
        let (w, _, rgba) = comp.read_canvas().unwrap();
        let above = pixel(&rgba, w, 45, 10);
        assert!(above[0] > 100 && above[0] < 200 && above[1] > 40, "a darker copy above: {above:?}");
        assert!(near(pixel(&rgba, w, 45, 80), [200, 100, 50, 255], 2), "the screen itself in the middle");
    }

    #[test]
    fn the_preview_is_scaled_down_on_the_gpu_as_rgba() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (1920, 1080);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        // Left half red, right half blue (BGRA).
        let bgra: Vec<u8> = (0..1920 * 1080).flat_map(|i| if i % 1920 < 960 { [0, 0, 255, 255] } else { [255, 0, 0, 255] }).collect();
        let source = layer(&device, canvas, DXGI_FORMAT_B8G8R8A8_UNORM, Some((&bgra, 1920 * 4))).unwrap().texture;
        comp.set_capture(&source).unwrap();
        comp.set_composition(Composition::capture_only(canvas, None, false, None)).unwrap();
        comp.compose().unwrap();
        // 1920 → 240: three halvings then the last step.
        let (rgba, size) = comp.read_preview(240).unwrap();
        assert_eq!(size, [240, 135]);
        assert_eq!(rgba.len(), 240 * 135 * 4, "packed rows");
        assert!(near(pixel(&rgba, 240, 20, 60), [255, 0, 0, 255], 2), "RGBA, not BGRA: {:?}", pixel(&rgba, 240, 20, 60));
        assert!(near(pixel(&rgba, 240, 220, 60), [0, 0, 255, 255], 2), "{:?}", pixel(&rgba, 240, 220, 60));
        // Another width: made again at that size; the two staging textures take turns.
        comp.queue_preview(500).unwrap();
        let read = loop {
            match comp.take_preview(false).unwrap() {
                PreviewRead::Busy => std::thread::sleep(Duration::from_millis(1)),
                other => break other,
            }
        };
        assert!(matches!(read, PreviewRead::Ready(_, [500, 281])));
        assert!(matches!(comp.take_preview(false).unwrap(), PreviewRead::Nothing), "read once");
        // Never wider than the canvas.
        assert_eq!(comp.read_preview(5000).unwrap().1, [1920, 1080]);
    }

    #[test]
    fn a_layer_hanging_off_the_canvas_is_clipped_not_squashed() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let canvas = (100, 100);
        let mut comp = Compositor::new(&device, canvas).unwrap();
        // Top half white, bottom half black, the screen moved half off the left edge, zoomed 2×.
        let bgra: Vec<u8> = (0..100 * 100).flat_map(|i| if i / 100 < 50 { [255u8; 4] } else { [0, 0, 0, 255] }).collect();
        comp.set_capture(&layer(&device, canvas, DXGI_FORMAT_B8G8R8A8_UNORM, Some((&bgra, 400))).unwrap().texture).unwrap();
        let mut ids = IdSource::after(&[]);
        let mut scene = Scene::default();
        scene.add(&mut ids, LayerKind::Display(CaptureItem::default()), Transform { x: -0.5, y: -0.5, w: 2.0, h: 2.0, ..Transform::default() });
        comp.set_composition(scene.composition(canvas, |_| None)).unwrap();
        comp.compose().unwrap();
        let (w, _, rgba) = comp.read_canvas().unwrap();
        // The middle of the picture is the middle of the canvas: white above 50, black below.
        assert!(near(pixel(&rgba, w, 50, 40), [255, 255, 255, 255], 2), "{:?}", pixel(&rgba, w, 50, 40));
        assert!(near(pixel(&rgba, w, 50, 60), [0, 0, 0, 255], 2), "{:?}", pixel(&rgba, w, 50, 60));
        assert!(near(pixel(&rgba, w, 0, 0), [255, 255, 255, 255], 2), "the canvas' corner is still the picture");
    }

    #[test]
    fn a_change_wakes_whoever_waits_for_one() {
        let Some(device) = gpu() else { return eprintln!("skipped, no GPU") };
        let stage = std::sync::Arc::new(Stage::new(&device, (16, 16)).unwrap());
        let seen = stage.version();
        let start = Instant::now();
        assert_eq!(stage.wait_change(seen, Duration::from_millis(30)), seen, "nothing changed: back after the timeout");
        assert!(start.elapsed() >= Duration::from_millis(25));
        let waiter = std::thread::spawn({
            let stage = stage.clone();
            move || {
                let start = Instant::now();
                (stage.wait_change(seen, Duration::from_secs(5)), start.elapsed())
            }
        });
        std::thread::sleep(Duration::from_millis(20));
        stage.set_composition(Composition::capture_only((16, 16), None, false, None));
        let (version, waited) = waiter.join().unwrap();
        assert!(version > seen && waited < Duration::from_secs(1), "{version} {waited:?}");
    }

    #[test]
    fn a_capture_from_another_device_reaches_the_canvas() {
        let (Some(capture_device), Some(stage_device)) = (gpu(), gpu()) else { return eprintln!("skipped, no GPU") };
        let canvas = (16, 16);
        let stage = Stage::new(&stage_device, canvas).unwrap();
        stage.set_composition(Composition::capture_only(canvas, None, false, None));
        let context = unsafe { capture_device.GetImmediateContext() }.unwrap();
        stage.push_capture(&capture_device, &context, &solid(&capture_device, canvas, [10, 200, 30, 255])).unwrap();
        let (w, _, rgba) = stage.snapshot().unwrap();
        assert!(near(pixel(&rgba, w, 8, 8), [10, 200, 30, 255], 1), "{:?}", pixel(&rgba, w, 8, 8));
        assert_eq!(stage.capture_size(), Some(canvas));
        // Then a picture of another size, again from that device.
        stage.push_capture(&capture_device, &context, &solid(&capture_device, (32, 32), [250, 0, 0, 255])).unwrap();
        let (_, _, rgba) = stage.snapshot().unwrap();
        assert!(near(pixel(&rgba, w, 8, 8), [250, 0, 0, 255], 1));
    }

    /// The ways a capture picture reaches the canvas.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Way {
        /// Captured on the canvas' own device.
        SameDevice,
        /// From another device of the same graphics card, through a shared texture.
        Shared,
        /// From another graphics card, through memory.
        Memory,
    }

    const WAYS: [Way; 3] = [Way::SameDevice, Way::Shared, Way::Memory];

    /// A canvas fed one way, and the device its pictures are captured on.
    fn fed(way: Way, canvas: Size) -> (Stage, ID3D11Device, ID3D11DeviceContext) {
        let device = gpu().expect("Windows always has a software device");
        let capture = if way == Way::SameDevice { device.clone() } else { gpu().expect("a second one") };
        let stage = Stage::new(&device, canvas).unwrap();
        stage.set_composition(Composition::capture_only(canvas, None, false, None));
        if way == Way::Memory {
            let mut bridge = Bridge::new(&capture);
            bridge.across_cards = true;
            *stage.bridge.lock().unwrap() = Some(bridge);
        }
        let context = unsafe { capture.GetImmediateContext() }.unwrap();
        (stage, capture, context)
    }

    fn linear(v: u8) -> f32 {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    }

    /// One colour in `format`, as Windows would hand it over.
    fn solid_in(device: &ID3D11Device, size: Size, [r, g, b]: [u8; 3], format: DXGI_FORMAT) -> ID3D11Texture2D {
        let half = |v: f32| -> [u8; 2] {
            // Enough of a half float for 0 to 1: rounded, no infinities.
            if v < 6.2e-5 {
                return ((v * 16_777_216.0).round() as u16).to_le_bytes();
            }
            let exponent = v.log2().floor();
            let bits = ((exponent as i32 + 15) << 10) + ((v / exponent.exp2() - 1.0) * 1024.0).round() as i32;
            (bits as u16).to_le_bytes()
        };
        let texel: Vec<u8> = match format {
            DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => vec![b, g, r, 255],
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => vec![r, g, b, 255],
            DXGI_FORMAT_R10G10B10A2_UNORM => {
                let ten = |v: u8| (v as f32 / 255.0 * 1023.0).round() as u32;
                (ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30).to_le_bytes().to_vec()
            }
            DXGI_FORMAT_R16G16B16A16_FLOAT => [linear(r), linear(g), linear(b), 1.0].into_iter().flat_map(half).collect(),
            other => panic!("{other:?}"),
        };
        let pixels = texel.repeat((size.0 * size.1) as usize);
        layer(device, size, format, Some((&pixels, size.0 * texel.len() as u32))).unwrap().texture
    }

    #[test]
    fn a_picture_keeps_its_colours_whatever_its_format_and_way() {
        let formats = [DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT];
        let mut wrong = Vec::new();
        for way in WAYS {
            for format in formats {
                let canvas = (16, 16);
                let (stage, device, context) = fed(way, canvas);
                stage.push_capture(&device, &context, &solid_in(&device, canvas, [56, 120, 200], format)).unwrap();
                let got = pixel(&stage.snapshot().unwrap().2, canvas.0, 8, 8);
                if !near(got, [56, 120, 200, 255], 1) {
                    wrong.push(format!("{way:?}, {format:?}: {got:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// A made-up game screen: every shade from left to right, tinted by row; `shift` moves it.
    fn screen(size: Size, shift: u32) -> Vec<u8> {
        (0..size.0 * size.1)
            .flat_map(|i| {
                let (x, y) = ((i % size.0 + shift) % size.0, i / size.0);
                let shade = (x * 255 / size.0) as u8;
                [shade, if y % 32 < 16 { shade } else { 255 - shade }, shade / 2 + 60, 255]
            })
            .collect()
    }

    /// The picture Windows sends now and then while a game shows its pointer: the same screen,
    /// its colours made linear once too often.
    fn too_dark(bgra: &[u8]) -> Vec<u8> {
        bgra.chunks(4).flat_map(|p| [0, 1, 2].map(|i| (linear(p[i]) * 255.0).round() as u8).into_iter().chain([p[3]])).collect()
    }

    fn bgra(device: &ID3D11Device, size: Size, pixels: &[u8]) -> ID3D11Texture2D {
        layer(device, size, DXGI_FORMAT_B8G8R8A8_UNORM, Some((pixels, size.0 * 4))).unwrap().texture
    }

    /// The largest mean difference of a channel between the canvas (RGBA) and a screen (BGRA).
    fn difference(stage: &Stage, bgra: &[u8]) -> f32 {
        let rgba = stage.snapshot().unwrap().2;
        let sum: u64 = rgba.chunks(4).zip(bgra.chunks(4)).map(|(a, b)| u64::from(a[0].abs_diff(b[2])) + u64::from(a[1].abs_diff(b[1])) + u64::from(a[2].abs_diff(b[0]))).sum();
        sum as f32 / (rgba.len() / 4 * 3) as f32
    }

    #[test]
    fn a_picture_that_comes_too_dark_never_reaches_the_canvas() {
        let size = (256, 128);
        for way in WAYS {
            let (stage, device, context) = fed(way, size);
            let push = |pixels: &[u8]| stage.push_capture(&device, &context, &bgra(&device, size, pixels)).unwrap();
            // As in the recording of the 26th: one dark picture every dozen, the game moving on.
            let mut last = Vec::new();
            for i in 0..60 {
                let now = screen(size, i / 4);
                if i % 12 == 10 {
                    push(&too_dark(&now));
                    assert!(difference(&stage, &last) < 1.0, "{way:?}, picture {i}: the last good one stays ({})", difference(&stage, &last));
                } else {
                    push(&now);
                    assert!(difference(&stage, &now) < 1.0, "{way:?}, picture {i} is shown ({})", difference(&stage, &now));
                    last = now;
                }
            }
        }
    }

    #[test]
    fn a_screen_that_really_changes_is_shown_at_once() {
        let size = (256, 128);
        let (stage, device, context) = fed(Way::SameDevice, size);
        let push = |pixels: &[u8]| stage.push_capture(&device, &context, &bgra(&device, size, pixels)).unwrap();
        let dimmed = |by: f32| -> Vec<u8> { screen(size, 0).chunks(4).flat_map(|p| [(p[0] as f32 * by) as u8, (p[1] as f32 * by) as u8, (p[2] as f32 * by) as u8, 255]).collect() };
        // A menu that dims the game, a fade to black and back, another scene.
        let mut scenes = vec![screen(size, 0), dimmed(0.0), screen(size, 0), screen(size, 90), [240u8, 240, 240, 255].repeat(256 * 128)];
        for from in 1..=10 {
            for to in 0..10 {
                scenes.extend([dimmed(from as f32 / 10.0), dimmed(to as f32 / 10.0)]);
            }
        }
        for (i, scene) in scenes.iter().enumerate() {
            push(scene);
            assert!(difference(&stage, scene) < 1.0, "scene {i}: {}", difference(&stage, scene));
        }
        assert_eq!(stage.lock().capture.held_now(), 0);
    }

    #[test]
    fn a_screen_that_stays_that_dark_is_shown_after_a_few_pictures() {
        let size = (256, 128);
        let (stage, device, context) = fed(Way::SameDevice, size);
        let push = |pixels: &[u8]| stage.push_capture(&device, &context, &bgra(&device, size, pixels)).unwrap();
        let (light, dark) = (screen(size, 0), too_dark(&screen(size, 0)));
        push(&light);
        let held = (0..40).take_while(|_| {
            push(&dark);
            difference(&stage, &light) < 1.0
        });
        assert_eq!(held.count() as u32, super::super::picture::MOST_HELD);
        assert!(difference(&stage, &dark) < 1.0);
        assert_eq!(stage.lock().capture.held_now(), u64::from(super::super::picture::MOST_HELD));
        // The count reaches the diagnostics by itself, without anyone waiting for the GPU.
        for _ in 0..200 {
            push(&dark);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(stage.held_captures(), u64::from(super::super::picture::MOST_HELD));
    }
}
