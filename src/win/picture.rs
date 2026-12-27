//! What every captured picture goes through before it is drawn, whichever way it was captured.
//!
//! - Its format is made plain: 8-bit sRGB values, as the canvas has. Windows can hand a picture
//!   over marked as sRGB, or in linear light (`R16G16B16A16_FLOAT`), and drawn as it comes it
//!   would look dark.
//! - A picture that is the last one with its colours made linear once too often is left out, and
//!   the last one stays. Windows sends such pictures, one at a time and without the pointer, while
//!   a game shows its pointer (a bag or a menu opened); in a plain format, nothing but the pixels
//!   tells them apart. Looked for on the graphics card, on a few points of the picture: nothing is
//!   read back, so nothing waits.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_READ, D3D11_CULL_NONE,
    D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RASTERIZER_DESC, D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11_VIEWPORT, ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RasterizerState,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_B8G8R8X8_TYPELESS,
    DXGI_FORMAT_B8G8R8X8_UNORM, DXGI_FORMAT_B8G8R8X8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_TYPELESS, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_TYPELESS, DXGI_FORMAT_R32G32_FLOAT,
};
use windows::core::s;

use super::compositor::{Layer, Size, Target, compile_source, layer, target_of, texture_desc};

type Result<T> = windows::core::Result<T>;

const SHADER: &str = r#"
cbuffer Intake : register(b0) {
    float linear_light;  // 1 when the new picture is in linear light
    float has_shown;     // 1 when there is a last picture to compare with
    float most_held;     // how many pictures in a row may be left out
    float unused;
};
Texture2D incoming : register(t0);
Texture2D shown : register(t1);
Texture2D verdict : register(t2);   // pictures left out: in a row, and in all
SamplerState linear_sampler : register(s0);

float4 vs_full(uint id : SV_VertexID) : SV_Position {
    float2 corner = float2(id & 1, id >> 1);
    return float4(corner.x * 2 - 1, 1 - corner.y * 2, 0, 1);
}

float3 to_linear(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow(abs((c + 0.055) / 1.055), 2.4);
}

float3 to_srgb(float3 c) {
    c = saturate(c);
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(abs(c), 1 / 2.4) - 0.055;
}

float4 as_plain(float4 c) {
    return linear_light > 0 ? float4(to_srgb(c.rgb), saturate(c.a)) : c;
}

float4 ps_convert(float4 at : SV_Position) : SV_Target {
    return as_plain(incoming.Load(int3(at.xy, 0)));
}

// The point `i` of 16 by 16 spread over the picture.
float2 point_at(uint i) {
    return (float2(i % 16, i / 16) + 0.5) / 16;
}

float4 ps_verdict(float4 at : SV_Position) : SV_Target {
    float2 before = verdict.Load(int3(0, 0, 0)).xy;
    float new_light = 0;
    float last_light = 0;
    [loop] for (uint i = 0; i < 256; i++) {
        new_light += dot(as_plain(incoming.SampleLevel(linear_sampler, point_at(i), 0)).rgb, 1.0 / 768);
        last_light += dot(shown.SampleLevel(linear_sampler, point_at(i), 0).rgb, 1.0 / 768);
    }
    // How far the new picture is, on average, from the last one as it is, dimmed to the same
    // light, and with its colours made linear; and how light this last is.
    float dim = new_light / max(last_light, 0.0001);
    float same = 0;
    float dimmed = 0;
    float linearized = 0;
    float light = 0;
    [loop] for (uint j = 0; j < 256; j++) {
        float3 new_colour = as_plain(incoming.SampleLevel(linear_sampler, point_at(j), 0)).rgb;
        float3 last_colour = shown.SampleLevel(linear_sampler, point_at(j), 0).rgb;
        float3 too_dark = to_linear(last_colour);
        same += dot(abs(new_colour - last_colour), 1.0 / 768);
        dimmed += dot(abs(new_colour - last_colour * dim), 1.0 / 768);
        linearized += dot(abs(new_colour - too_dark), 1.0 / 768);
        light += dot(too_dark, 1.0 / 768);
    }
    // In the recording this was found in, the bad pictures give 0.2 of `same`, 0.25 of `dimmed`
    // and 0.09 of `light`; every other picture is above 1.1 of `same`. A game that dims its screen
    // behind a menu, or cuts to black, is told apart by the last two.
    bool leave_out = has_shown > 0 && same > 0.02 && linearized < same * 0.4 && linearized < dimmed * 0.5 && linearized < light * 0.25
        && before.x < most_held;
    return leave_out ? float4(before + 1, 0, 1) : float4(0, before.y, 0, 1);
}

float4 ps_accept(float4 at : SV_Position) : SV_Target {
    if (verdict.Load(int3(0, 0, 0)).x > 0) {
        discard;
    }
    return as_plain(incoming.Load(int3(at.xy, 0)));
}
"#;

/// How many pictures in a row may be left out: a screen that really gets that dark shows after
/// this many (a quarter of a second at 60 fps). The ones Windows sends come one at a time.
pub(super) const MOST_HELD: u32 = 15;

/// How often, in pictures, the count of those left out is read back.
const READ_EVERY: u32 = 30;

struct Bytecode {
    vs: Vec<u8>,
    convert: Vec<u8>,
    verdict: Vec<u8>,
    accept: Vec<u8>,
}

/// The shaders compiled, once for the whole program.
fn bytecode() -> std::result::Result<&'static Bytecode, String> {
    static CODE: OnceLock<std::result::Result<Bytecode, String>> = OnceLock::new();
    let compile = |entry, target| compile_source(SHADER, s!("picture.hlsl"), entry, target);
    CODE.get_or_init(|| {
        Ok(Bytecode {
            vs: compile(s!("vs_full"), s!("vs_4_0"))?,
            convert: compile(s!("ps_convert"), s!("ps_4_0"))?,
            verdict: compile(s!("ps_verdict"), s!("ps_4_0"))?,
            accept: compile(s!("ps_accept"), s!("ps_4_0"))?,
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The format to copy a picture in, of the same group (so `CopyResource` takes both): sRGB and
/// typeless ones as plain values. Copied as sRGB, it would be read in linear light (a dark
/// picture), and GDI could not draw the pointer on it.
pub fn plain(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_B8G8R8X8_UNORM_SRGB | DXGI_FORMAT_B8G8R8X8_TYPELESS => DXGI_FORMAT_B8G8R8X8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        other => other,
    }
}

/// Whether pictures of this format are in linear light (what Windows composes in on a screen with
/// HDR or automatic colour management).
fn in_linear_light(format: DXGI_FORMAT) -> bool {
    format == DXGI_FORMAT_R16G16B16A16_FLOAT
}

/// The shader's constants, as `cbuffer Intake`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Params {
    linear_light: f32,
    has_shown: f32,
    most_held: f32,
    unused: f32,
}

/// What both users below draw with.
struct Quad {
    vs: ID3D11VertexShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
}

impl Quad {
    fn new(device: &ID3D11Device, code: &Bytecode) -> Result<Self> {
        let (mut vs, mut constants, mut sampler, mut raster) = (None, None, None, None);
        let buffer = D3D11_BUFFER_DESC { ByteWidth: size_of::<Params>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
        let sampling = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let rasterizer = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() };
        unsafe {
            device.CreateVertexShader(&code.vs, None, Some(&mut vs))?;
            device.CreateBuffer(&buffer, None, Some(&mut constants))?;
            device.CreateSamplerState(&sampling, Some(&mut sampler))?;
            device.CreateRasterizerState(&rasterizer, Some(&mut raster))?;
        }
        Ok(Self { vs: vs.expect("vertex shader"), constants: constants.expect("constant buffer"), sampler: sampler.expect("sampler"), raster: raster.expect("rasterizer") })
    }

    fn bind(&self, context: &ID3D11DeviceContext, params: Params) {
        unsafe {
            context.UpdateSubresource(&self.constants, 0, None, (&raw const params).cast(), 0, 0);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.IASetInputLayout(None);
            context.VSSetShader(&self.vs, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.OMSetBlendState(None::<&ID3D11BlendState>, None, u32::MAX);
            context.RSSetState(&self.raster);
        }
    }

    /// Runs `shader` over all of a `size`d target, reading `views`.
    fn draw(context: &ID3D11DeviceContext, shader: &ID3D11PixelShader, target: &ID3D11RenderTargetView, size: Size, views: [Option<ID3D11ShaderResourceView>; 3]) {
        let viewport = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 };
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.RSSetViewports(Some(&[viewport]));
            context.PSSetShader(shader, None);
            context.PSSetShaderResources(0, Some(&views));
            context.Draw(4, 0);
            // Nothing stays bound that is written to next.
            context.PSSetShaderResources(0, Some(&[None, None, None]));
            context.OMSetRenderTargets(None, None);
        }
    }
}

fn pixel_shader(device: &ID3D11Device, code: &[u8]) -> Result<ID3D11PixelShader> {
    let mut shader = None;
    unsafe { device.CreatePixelShader(code, None, Some(&mut shader))? };
    Ok(shader.expect("CreatePixelShader returned no shader"))
}

fn view_of(device: &ID3D11Device, texture: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> {
    let mut view = None;
    unsafe { device.CreateShaderResourceView(texture, None, Some(&mut view))? };
    Ok(view.expect("CreateShaderResourceView returned no view"))
}

fn describe(texture: &ID3D11Texture2D) -> D3D11_TEXTURE2D_DESC {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    desc
}

/// Takes capture pictures in for the compositor, on its device and with its lock held: keeps the
/// last good one, in a plain format.
pub struct Intake {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    quad: Quad,
    verdict: ID3D11PixelShader,
    accept: ID3D11PixelShader,
    shown: Option<Target>,
    /// Holds a picture that cannot be read where it is: another format, or from memory.
    copy: Option<(DXGI_FORMAT, Layer)>,
    /// One pixel each, by turns: how many pictures were left out, in a row and in all.
    verdicts: [Target; 2],
    last: usize,
    counting: ID3D11Texture2D,
    count_asked: bool,
    taken: u32,
    held: Arc<AtomicU64>,
}

impl Intake {
    pub fn new(device: &ID3D11Device) -> std::result::Result<Self, String> {
        let code = bytecode()?;
        let make = || -> Result<Self> {
            let one = || target_of(device, (1, 1), DXGI_FORMAT_R32G32_FLOAT);
            let verdicts = [one()?, one()?];
            let mut desc = texture_desc((1, 1), DXGI_FORMAT_R32G32_FLOAT, 0);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut counting = None;
            let context = unsafe { device.GetImmediateContext()? };
            unsafe {
                device.CreateTexture2D(&desc, None, Some(&mut counting))?;
                for v in &verdicts {
                    context.ClearRenderTargetView(&v.rtv, &[0.0; 4]);
                }
            }
            Ok(Self {
                device: device.clone(),
                context,
                quad: Quad::new(device, code)?,
                verdict: pixel_shader(device, &code.verdict)?,
                accept: pixel_shader(device, &code.accept)?,
                shown: None,
                copy: None,
                verdicts,
                last: 0,
                counting: counting.expect("CreateTexture2D returned no texture"),
                count_asked: false,
                taken: 0,
                held: Arc::default(),
            })
        };
        make().map_err(|e| e.to_string())
    }

    /// The last good picture.
    pub fn shown(&self) -> Option<(&ID3D11ShaderResourceView, Size)> {
        self.shown.as_ref().map(|t| (&t.view, t.size))
    }

    /// Lets the picture go: the next one is another capture's.
    pub fn clear(&mut self) {
        (self.shown, self.copy) = (None, None);
    }

    /// How many pictures were left out so far (a moment late: it is read without waiting).
    /// Kept up to date for whoever holds it.
    pub fn held(&self) -> Arc<AtomicU64> {
        self.held.clone()
    }

    /// Takes in a picture on this device.
    pub fn take(&mut self, source: &ID3D11Texture2D) -> Result<()> {
        let desc = describe(source);
        let (size, format) = ((desc.Width, desc.Height), plain(desc.Format));
        // Read where it is if it can be: one copy less.
        let view = if format == desc.Format && desc.BindFlags & D3D11_BIND_SHADER_RESOURCE.0 as u32 != 0 {
            view_of(&self.device, source)?
        } else {
            let (texture, view) = self.copy_texture(size, format)?;
            unsafe { self.context.CopyResource(&texture, source) };
            view
        };
        self.accept(view, size, format)
    }

    /// Takes in a picture from memory: rows `pitch` bytes apart, in `format`.
    pub fn take_rows(&mut self, size: Size, format: DXGI_FORMAT, data: &[u8], pitch: u32) -> Result<()> {
        let format = plain(format);
        let (texture, view) = self.copy_texture(size, format)?;
        unsafe { self.context.UpdateSubresource(&texture, 0, None, data.as_ptr().cast(), pitch, 0) };
        self.accept(view, size, format)
    }

    fn copy_texture(&mut self, size: Size, format: DXGI_FORMAT) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
        if self.copy.as_ref().is_none_or(|(f, l)| *f != format || l.size != size) {
            self.copy = Some((format, layer(&self.device, size, format, None)?));
        }
        let (_, copy) = self.copy.as_ref().expect("set above");
        Ok((copy.texture.clone(), copy.view.clone()))
    }

    fn accept(&mut self, incoming: ID3D11ShaderResourceView, size: Size, format: DXGI_FORMAT) -> Result<()> {
        let has_shown = self.shown.as_ref().is_some_and(|t| t.size == size);
        if !has_shown {
            self.shown = Some(target_of(&self.device, size, DXGI_FORMAT_B8G8R8A8_UNORM)?);
        }
        let shown = self.shown.as_ref().expect("set above");
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        self.quad.bind(&self.context, Params { linear_light: flag(in_linear_light(format)), has_shown: flag(has_shown), most_held: MOST_HELD as f32, unused: 0.0 });
        let (before, now) = (&self.verdicts[self.last], &self.verdicts[self.last ^ 1]);
        Quad::draw(&self.context, &self.verdict, &now.rtv, (1, 1), [Some(incoming.clone()), Some(shown.view.clone()), Some(before.view.clone())]);
        Quad::draw(&self.context, &self.accept, &shown.rtv, size, [Some(incoming), None, Some(now.view.clone())]);
        self.last ^= 1;
        self.count();
        Ok(())
    }

    /// Reads how many pictures were left out, now and then and only once the GPU has it ready.
    fn count(&mut self) {
        self.taken = self.taken.wrapping_add(1);
        if self.count_asked {
            self.read_count(D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32);
        } else if self.taken.is_multiple_of(READ_EVERY) {
            unsafe { self.context.CopyResource(&self.counting, &self.verdicts[self.last].texture) };
            self.count_asked = true;
        }
    }

    fn read_count(&mut self, flags: u32) {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            if self.context.Map(&self.counting, 0, D3D11_MAP_READ, flags, Some(&mut mapped)).is_ok() {
                self.held.store(*(mapped.pData as *const f32).add(1) as u64, Ordering::Relaxed);
                self.context.Unmap(&self.counting, 0);
                self.count_asked = false;
            }
        }
    }

    /// How many pictures were left out so far, waiting for the GPU.
    #[cfg(test)]
    pub fn held_now(&mut self) -> u64 {
        unsafe { self.context.CopyResource(&self.counting, &self.verdicts[self.last].texture) };
        self.read_count(0);
        self.held.load(Ordering::Relaxed)
    }
}

/// Turns a picture of any format into a plain one. For the capture's thread: its device's context
/// is also used by others, so what it draws is recorded apart and run in one go, which leaves
/// their state as it was.
pub struct Converter {
    device: ID3D11Device,
    apart: ID3D11DeviceContext,
    quad: Quad,
    convert: ID3D11PixelShader,
}

impl Converter {
    pub fn new(device: &ID3D11Device) -> std::result::Result<Self, String> {
        let code = bytecode()?;
        let make = || -> Result<Self> {
            let mut apart = None;
            unsafe { device.CreateDeferredContext(0, Some(&mut apart))? };
            Ok(Self { device: device.clone(), apart: apart.expect("CreateDeferredContext returned no context"), quad: Quad::new(device, code)?, convert: pixel_shader(device, &code.convert)? })
        };
        make().map_err(|e| e.to_string())
    }

    /// Draws `from` (of a [`plain`] format, readable by shaders) into `to`, of the same size.
    pub fn convert(&self, context: &ID3D11DeviceContext, from: &ID3D11Texture2D, to: &ID3D11Texture2D) -> Result<()> {
        let desc = describe(from);
        let view = view_of(&self.device, from)?;
        let (mut target, mut commands) = (None, None);
        unsafe { self.device.CreateRenderTargetView(to, None, Some(&mut target))? };
        let target = target.expect("CreateRenderTargetView returned no view");
        let linear_light = if in_linear_light(desc.Format) { 1.0 } else { 0.0 };
        self.quad.bind(&self.apart, Params { linear_light, has_shown: 0.0, most_held: 0.0, unused: 0.0 });
        Quad::draw(&self.apart, &self.convert, &target, (desc.Width, desc.Height), [Some(view), None, None]);
        unsafe {
            self.apart.FinishCommandList(false, Some(&mut commands))?;
            context.ExecuteCommandList(&commands.expect("FinishCommandList returned no commands"), true);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_marked_as_srgb_are_read_as_plain_values() {
        assert_eq!(plain(DXGI_FORMAT_B8G8R8A8_UNORM_SRGB), DXGI_FORMAT_B8G8R8A8_UNORM);
        assert_eq!(plain(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB), DXGI_FORMAT_R8G8B8A8_UNORM);
        assert_eq!(plain(DXGI_FORMAT_B8G8R8A8_TYPELESS), DXGI_FORMAT_B8G8R8A8_UNORM);
        for same in [DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT] {
            assert_eq!(plain(same), same);
        }
    }

    #[test]
    fn the_shaders_compile_for_shader_model_4() {
        assert!(bytecode().is_ok(), "{:?}", bytecode().err());
    }
}
