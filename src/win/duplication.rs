//! Display capture through DXGI Desktop Duplication, as OBS Studio's Display Capture does. Unlike
//! Windows Graphics Capture it also sees a game in exclusive full screen (an OpenGL game such as
//! Minecraft Java), which Windows Graphics Capture shows as one frozen picture. Window Capture uses
//! it too, while such a game fills its screen.

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_RESOURCE_MISC_GDI_COMPATIBLE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC,
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_INVALID_CALL, DXGI_ERROR_NOT_CURRENTLY_AVAILABLE, DXGI_ERROR_NOT_FOUND, DXGI_ERROR_SESSION_DISCONNECTED,
    DXGI_ERROR_UNSUPPORTED, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIFactory1,
    DXGI_OUTPUT_DESC, IDXGIAdapter1, IDXGIOutput, IDXGIOutput1, IDXGIOutput6, IDXGIOutputDuplication, IDXGISurface1,
};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, HCURSOR, HICON, ICONINFO,
};
use windows::core::Interface;

use super::encoder::Com;
use super::picture::{Converter, plain};

type BoxError = Box<dyn Error + Send + Sync>;

/// What a new picture is handed to: the device it is on, its context, the picture and
/// how Windows sent it.
pub type OnFrame = Box<dyn FnMut(&ID3D11Device, &ID3D11DeviceContext, &ID3D11Texture2D, Arrival) -> Result<(), BoxError> + Send>;

/// How Windows sent a picture, for the diagnostics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrival {
    pub format: DXGI_FORMAT,
    /// Only the pointer moved: the screen itself is the same as in the last picture.
    pub pointer_only: bool,
}

/// A running duplication of one monitor, on its own thread.
pub struct Duplication {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl Duplication {
    /// Starts duplicating `monitor`, at most `fps` pictures a second, each handed to `on_frame`;
    /// `on_end` runs when the thread ends. Fails when the monitor cannot be duplicated: Mirilla
    /// runs on another graphics card than the screen's (some laptops), the screen is rotated, or
    /// too many apps are duplicating it.
    pub fn start(monitor: isize, fps: u32, cursor: bool, mut on_frame: OnFrame, on_end: Box<dyn FnOnce() + Send>) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let (started, is_started) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("display-capture".into())
            .spawn({
                let stop = stop.clone();
                move || {
                    let output = match Output::open(HMONITOR(monitor as *mut _), None) {
                        Ok(output) => output,
                        Err(e) => {
                            let _ = started.send(Err(e.to_string()));
                            return Ok(());
                        }
                    };
                    let _ = started.send(Ok(()));
                    let result = run(output, fps, cursor, &stop, &mut || true, &mut on_frame);
                    on_end();
                    result
                }
            })
            .map_err(|e| e.to_string())?;
        match is_started.recv() {
            Ok(Ok(())) => Ok(Self { stop, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(thread.join().err().map_or_else(|| "display capture ended".into(), |_| "display capture crashed".into())),
        }
    }

    /// The thread ended (an error, or stopped).
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Stops the thread and returns the error it ended with, if any.
    pub fn stop(mut self) -> Result<(), String> {
        self.end()
    }

    fn end(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        match self.thread.take() {
            Some(t) => t.join().unwrap_or_else(|_| Err("display capture crashed".into())),
            None => Ok(()),
        }
    }
}

impl Drop for Duplication {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

/// A screen ready to be duplicated on the calling thread, on the device of another capture.
pub struct Screen((Output, IDXGIOutputDuplication));

impl Screen {
    /// Fails when `device` is not on the graphics card the screen is connected to, or as
    /// [`Duplication::start`] does.
    pub fn open_on(monitor: isize, device: &ID3D11Device) -> windows::core::Result<Self> {
        Output::open(HMONITOR(monitor as *mut _), Some(device)).map(Self)
    }

    /// Hands on new pictures, at most `fps` a second, until `stop` or until `keep` says no. `keep`
    /// is asked after each picture is taken and before it is handed on, so a picture taken once
    /// it says no is never handed on.
    pub fn run(self, fps: u32, cursor: bool, stop: &AtomicBool, keep: &mut dyn FnMut() -> bool, on_frame: &mut OnFrame) -> Result<(), String> {
        run(self.0, fps, cursor, stop, keep, on_frame)
    }
}

/// The monitor's output on the graphics card it is connected to, and a device on that card.
struct Output {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// Held while the pointer is drawn: other threads use the same context.
    lock: ID3D11Multithread,
    output: IDXGIOutput1,
    monitor: HMONITOR,
    /// Where the monitor is on the desktop, to place the mouse pointer.
    origin: (i32, i32),
}

impl Output {
    /// Duplicates the screen again after Windows took it away (a new display mode, the secure
    /// desktop of a UAC prompt). The screen may have moved on the desktop meanwhile.
    fn duplicate_again(&mut self) -> windows::core::Result<IDXGIOutputDuplication> {
        unsafe {
            let desc = self.output.GetDesc()?;
            if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
                return Err(windows::core::Error::new(E_FAIL, "the screen was rotated"));
            }
            self.origin = (desc.DesktopCoordinates.left, desc.DesktopCoordinates.top);
            self.output.DuplicateOutput(&self.device)
        }
    }

    /// Whether the screen is still connected.
    fn connected(&self) -> bool {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(self.monitor, &mut info) }.as_bool()
    }

    /// On `device` if one is given (it must be on that card), else on a new one.
    fn open(monitor: HMONITOR, device: Option<&ID3D11Device>) -> windows::core::Result<(Self, IDXGIOutputDuplication)> {
        unsafe {
            let (adapter, output, desc) = find(monitor)?;
            if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
                return Err(windows::core::Error::new(DXGI_ERROR_UNSUPPORTED, "rotated screen"));
            }
            let (device, context) = match device {
                Some(device) => (device.clone(), device.GetImmediateContext()?),
                None => create_device(&adapter)?,
            };
            // The encoder and the screenshot use the device from other threads.
            let lock: ID3D11Multithread = context.cast()?;
            let _ = lock.SetMultithreadProtected(true);
            let output: IDXGIOutput1 = output.cast()?;
            let duplication = output.DuplicateOutput(&device)?;
            let origin = (desc.DesktopCoordinates.left, desc.DesktopCoordinates.top);
            Ok((Self { device, context, lock, output, monitor, origin }, duplication))
        }
    }
}

/// A device on the graphics card `monitor` is connected to, which can duplicate that screen.
pub fn device_for(monitor: isize) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (adapter, ..) = find(HMONITOR(monitor as *mut _))?;
    create_device(&adapter)
}

/// The graphics card `monitor` is connected to, its output there and that output's description.
fn find(monitor: HMONITOR) -> windows::core::Result<(IDXGIAdapter1, IDXGIOutput, DXGI_OUTPUT_DESC)> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let mut j = 0;
            while let Ok(output) = adapter.EnumOutputs(j) {
                j += 1;
                let desc = output.GetDesc()?;
                if desc.Monitor == monitor {
                    return Ok((adapter, output, desc));
                }
            }
        }
        Err(windows::core::Error::new(DXGI_ERROR_NOT_FOUND, "screen not found"))
    }
}

/// How each connected screen shows colour, for the diagnostics: size, bits and colour space.
pub fn screens() -> Vec<String> {
    let mut found = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return found };
        for i in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(i) else { break };
            for j in 0.. {
                let Ok(output) = adapter.EnumOutputs(j) else { break };
                let Ok(desc) = output.cast::<IDXGIOutput6>().and_then(|o| o.GetDesc1()) else { continue };
                let r = desc.DesktopCoordinates;
                let space = match desc.ColorSpace {
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 => "SDR".to_owned(),
                    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 => "HDR".to_owned(),
                    other => format!("espacio de color {}", other.0),
                };
                found.push(format!("{}×{}, {} bits, {space}", r.right - r.left, r.bottom - r.top, desc.BitsPerColor));
            }
        }
    }
    found
}

/// A device on the graphics card with LUID `luid` (Settings › Output › GPU), if it is there.
pub fn device_on(luid: u64) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let adapter = super::mf::adapter_by_luid(luid).ok_or_else(|| windows::core::Error::new(DXGI_ERROR_NOT_FOUND, "graphics card not found"))?;
    create_device(&adapter)
}

fn create_device(adapter: &IDXGIAdapter1) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
    }
    Ok((device.expect("D3D11CreateDevice returned no device"), context.expect("D3D11CreateDevice returned no context")))
}

/// Hands on new pictures until `stop` or until `keep` says no, at most `fps` a second.
fn run(
    (mut output, duplication): (Output, IDXGIOutputDuplication),
    fps: u32,
    cursor: bool,
    stop: &AtomicBool,
    keep: &mut dyn FnMut() -> bool,
    on_frame: &mut OnFrame,
) -> Result<(), String> {
    let interval = Duration::from_secs_f64(1.0 / fps.max(1) as f64);
    let mut duplication = Some(duplication);
    // A new duplication's first picture can come before the desktop is in it (black).
    let mut have_image = false;
    let mut desktop = Desktop::default();
    let mut pointer = Pointer::default();
    let mut next = Instant::now();
    // Invalid calls since the last picture.
    let mut invalid_calls = 0;
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        if next > now {
            // At most 100 ms at a time: a stop is seen soon even at a few frames a second.
            thread::sleep((next - now).min(Duration::from_millis(100)));
            continue;
        }
        // Lost when the screen changes mode (a game going full screen), or the secure desktop
        // (a UAC prompt) is shown: duplicated again once Windows allows it.
        let Some(dup) = duplication.as_ref() else {
            // Unplugged: the capture ends, as a closed window's does.
            if !output.connected() || !keep() {
                return Ok(());
            }
            match output.duplicate_again() {
                Ok(d) => (duplication, have_image) = (Some(d), false),
                Err(e) if [E_ACCESSDENIED, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_UNSUPPORTED, DXGI_ERROR_NOT_CURRENTLY_AVAILABLE, DXGI_ERROR_SESSION_DISCONNECTED].contains(&e.code()) => {
                    next = now + Duration::from_millis(250);
                }
                Err(e) => return Err(e.to_string()),
            }
            continue;
        };
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        // Looked for without waiting, as OBS Studio does: waits one after another kept the device's
        // lock, and the frame producer and the encoder, on the same device, waited for it, at times
        // for hundreds of milliseconds, and frames were lost.
        match unsafe { dup.AcquireNextFrame(0, &mut info, &mut resource) } {
            Ok(()) => {}
            // Looked for again a step later, on the same steady steps as the pictures (a step from
            // now if it fell behind).
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                next += interval;
                if next <= now {
                    next = now + interval;
                }
                continue;
            }
            // Also an invalid call for a duplication made while the screen was still changing mode
            // (unless it keeps coming). Made again after a moment: while a game changes mode, it
            // can be lost again at once.
            Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST || (e.code() == DXGI_ERROR_INVALID_CALL && invalid_calls < 20) => {
                invalid_calls += u32::from(e.code() == DXGI_ERROR_INVALID_CALL);
                duplication = None;
                next = Instant::now() + Duration::from_millis(50);
                continue;
            }
            Err(e) => return Err(e.to_string()),
        }
        let acquired = Instant::now();
        invalid_calls = 0;
        // Asked after the picture was taken: one taken when it no longer applies is not used.
        if !keep() {
            let _ = unsafe { dup.ReleaseFrame() };
            return Ok(());
        }
        // Only the pointer moved, and it is not drawn (or there is no desktop picture yet):
        // nothing new to show.
        let pointer_only = info.LastPresentTime == 0;
        if pointer_only && !(cursor && have_image) {
            let _ = unsafe { dup.ReleaseFrame() };
            continue;
        }
        have_image = true;
        let copied = resource.ok_or_else(|| "no picture".into()).and_then(|r| desktop.take(&output.device, &output.context, &r.cast()?, pointer_only));
        // Held as short as possible: Windows waits for it to draw the next desktop picture.
        let _ = unsafe { dup.ReleaseFrame() };
        let arrived = copied.map_err(|e: BoxError| e.to_string())?;
        let place = if cursor { pointer.place(&output, desktop.size()) } else { None };
        let draw = place.map(|(icon, x, y)| {
            let output = &output;
            move |picture: &ID3D11Texture2D| draw_pointer(picture, icon, x, y, &output.lock)
        });
        let picture = desktop.show(&output.device, &output.context, draw).map_err(|e| e.to_string())?;
        on_frame(&output.device, &output.context, &picture, arrived).map_err(|e| e.to_string())?;
        // Steady steps; after a hold-up (a slow picture, the thread held up), a step from now.
        next += interval;
        if next < acquired {
            next = acquired + interval;
        }
    }
    Ok(())
}

/// Our own copy of the desktop picture, always plain BGRA: GDI can draw the pointer on it, and
/// nothing after it needs to know in which format Windows sent it.
#[derive(Default)]
struct Desktop {
    /// The last picture of the screen, without the pointer.
    clean: Option<Com<ID3D11Texture2D>>,
    /// The same with the pointer on it.
    pointed: Option<Com<ID3D11Texture2D>>,
    /// A picture in another format, on its way to BGRA.
    foreign: Option<Com<ID3D11Texture2D>>,
    converter: Option<Converter>,
}

impl Desktop {
    /// Keeps the picture Windows sent, and returns how it came. When only the pointer moved the
    /// last one is kept: Windows does not say what the one it sends then holds, and it can be the
    /// game's screen in another format or with other colours.
    fn take(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, source: &ID3D11Texture2D, pointer_only: bool) -> Result<Arrival, BoxError> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut desc) };
        let arrived = Arrival { format: desc.Format, pointer_only };
        if pointer_only && self.clean.is_some() {
            return Ok(arrived);
        }
        let (size, format) = ((desc.Width, desc.Height), plain(desc.Format));
        let clean = keep(device, &mut self.clean, size, DXGI_FORMAT_B8G8R8A8_UNORM, false)?;
        if format == DXGI_FORMAT_B8G8R8A8_UNORM {
            unsafe { context.CopyResource(&clean, source) };
            return Ok(arrived);
        }
        let foreign = keep(device, &mut self.foreign, size, format, false)?;
        unsafe { context.CopyResource(&foreign, source) };
        if self.converter.is_none() {
            self.converter = Some(Converter::new(device)?);
        }
        self.converter.as_ref().expect("set above").convert(context, &foreign, &clean)?;
        Ok(arrived)
    }

    fn size(&self) -> (u32, u32) {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        if let Some(clean) = &self.clean {
            unsafe { clean.0.GetDesc(&mut desc) };
        }
        (desc.Width, desc.Height)
    }

    /// The picture to hand on: the last one, with what `draw` puts on a copy of it (the pointer).
    /// Without a pointer to draw there is no copy to make.
    fn show(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, draw: Option<impl FnOnce(&ID3D11Texture2D) -> windows::core::Result<()>>) -> windows::core::Result<ID3D11Texture2D> {
        let clean = self.clean.as_ref().expect("a picture was taken").0.clone();
        let Some(draw) = draw else { return Ok(clean) };
        let size = self.size();
        let pointed = keep(device, &mut self.pointed, size, DXGI_FORMAT_B8G8R8A8_UNORM, true)?;
        unsafe { context.CopyResource(&pointed, &clean) };
        // A pointer that cannot be drawn leaves the picture without it.
        let _ = draw(&pointed);
        Ok(pointed)
    }
}

/// The texture in `kept`, made (again) when its size or format changes; one GDI can draw on, if
/// `gdi`.
fn keep(device: &ID3D11Device, kept: &mut Option<Com<ID3D11Texture2D>>, (w, h): (u32, u32), format: DXGI_FORMAT, gdi: bool) -> windows::core::Result<ID3D11Texture2D> {
    if let Some(Com(texture)) = kept {
        let mut have = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut have) };
        if (have.Width, have.Height, have.Format) == (w, h, format) {
            return Ok(texture.clone());
        }
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: if gdi { D3D11_RESOURCE_MISC_GDI_COMPATIBLE.0 as u32 } else { 0 },
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
    let texture = texture.expect("CreateTexture2D returned no texture");
    *kept = Some(Com(texture.clone()));
    Ok(texture)
}

/// The mouse pointer, drawn by us: duplication leaves it out of the picture.
#[derive(Default)]
struct Pointer {
    /// The last pointer shape and its hot spot, which Windows only gives with two bitmaps to free.
    shape: Option<(HCURSOR, (i32, i32))>,
}

impl Pointer {
    /// What to draw and where on a picture of `size`, if the pointer shows on that screen.
    fn place(&mut self, output: &Output, size: (u32, u32)) -> Option<(HCURSOR, i32, i32)> {
        let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        unsafe { GetCursorInfo(&mut info) }.ok()?;
        if info.flags.0 & CURSOR_SHOWING.0 == 0 || info.hCursor.is_invalid() {
            return None;
        }
        let hot = match self.shape {
            Some((shape, hot)) if shape == info.hCursor => hot,
            _ => {
                let mut icon = ICONINFO::default();
                unsafe { GetIconInfo(HICON(info.hCursor.0), &mut icon) }.ok()?;
                unsafe {
                    let _ = DeleteObject(icon.hbmMask.into());
                    let _ = DeleteObject(icon.hbmColor.into());
                }
                let hot = (icon.xHotspot as i32, icon.yHotspot as i32);
                self.shape = Some((info.hCursor, hot));
                hot
            }
        };
        let (x, y) = (info.ptScreenPos.x - output.origin.0 - hot.0, info.ptScreenPos.y - output.origin.1 - hot.1);
        // On another screen: no need to draw (pointers are at most 256 pixels).
        let on_it = x < size.0 as i32 && y < size.1 as i32 && x + 256 > 0 && y + 256 > 0;
        on_it.then_some((info.hCursor, x, y))
    }
}

/// Draws the pointer on `picture`, one GDI can draw on. `lock` is held meanwhile: no other thread
/// may use the context until the GDI drawing is handed back.
fn draw_pointer(picture: &ID3D11Texture2D, icon: HCURSOR, x: i32, y: i32, lock: &ID3D11Multithread) -> windows::core::Result<()> {
    let surface: IDXGISurface1 = picture.cast()?;
    unsafe {
        lock.Enter();
        let drawn = surface.GetDC(false).and_then(|dc| {
            let drawn = DrawIconEx(dc, x, y, HICON(icon.0), 0, 0, 0, None, DI_NORMAL);
            surface.ReleaseDC(None).and(drawn)
        });
        lock.Leave();
        drawn
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
    use windows::Win32::Foundation::POINT;

    use super::*;

    #[test]
    fn a_desktop_picture_ends_as_plain_bgra_the_pointer_can_be_drawn_on() {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
        use windows::Win32::Graphics::Direct3D11::{D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_USAGE_STAGING, D3D11_VIEWPORT};
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT};
        use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW, LoadCursorW};
        let (mut device, mut context) = (None, None);
        unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)) }.unwrap();
        let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.unwrap(), context.unwrap());
        let mut desktop = Desktop::default();
        // Red 56, green 120, blue 200, as each format has it (linear 0.0395, 0.1878, 0.5776 as half floats).
        let ten = |v: u32| (v * 1023 + 127) / 255;
        let half: Vec<u8> = [0x2910u16, 0x3203, 0x389F, 0x3C00].into_iter().flat_map(u16::to_le_bytes).collect();
        let pictures = [
            (DXGI_FORMAT_B8G8R8A8_UNORM, vec![200, 120, 56, 255]),
            (DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, vec![200, 120, 56, 255]),
            (DXGI_FORMAT_R8G8B8A8_UNORM, vec![56, 120, 200, 255]),
            (DXGI_FORMAT_R10G10B10A2_UNORM, (ten(56) | ten(120) << 10 | ten(200) << 20 | 3 << 30).to_le_bytes().to_vec()),
            (DXGI_FORMAT_R16G16B16A16_FLOAT, half),
            (DXGI_FORMAT_B8G8R8A8_UNORM, vec![200, 120, 56, 255]),
        ];
        for (format, texel) in pictures {
            let pixels = texel.repeat(8 * 8);
            let mut desc = D3D11_TEXTURE2D_DESC { Width: 8, Height: 8, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, ..Default::default() };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: 8 * texel.len() as u32, SysMemSlicePitch: 0 };
            let mut source = None;
            unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut source)) }.unwrap();
            // What another thread had set on the shared context stays as it was.
            let before = D3D11_VIEWPORT { Width: 33.0, Height: 44.0, MaxDepth: 1.0, ..Default::default() };
            unsafe { context.RSSetViewports(Some(&[before])) };
            assert_eq!(desktop.take(&device, &context, source.as_ref().unwrap(), false).unwrap(), Arrival { format, pointer_only: false }, "the log is told how it came");
            let (mut after, mut count) = (D3D11_VIEWPORT::default(), 1);
            unsafe { context.RSGetViewports(&mut count, Some(&mut after)) };
            assert_eq!((after.Width, after.Height), (33.0, 44.0), "{format:?}");
            let lock: ID3D11Multithread = context.cast().unwrap();
            let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap();
            let mut drawn = None;
            let picture = desktop.show(&device, &context, Some(|picture: &ID3D11Texture2D| {
                let result = draw_pointer(picture, arrow, 1, 1, &lock);
                drawn = Some(result.clone());
                result
            })).unwrap();
            assert_eq!(drawn, Some(Ok(())), "{format:?}: GDI can draw the pointer on it");
            (desc.Format, desc.Usage, desc.CPUAccessFlags) = (DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_USAGE_STAGING, D3D11_CPU_ACCESS_READ.0 as u32);
            let mut staging = None;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            let got = unsafe {
                device.CreateTexture2D(&desc, None, Some(&mut staging)).unwrap();
                let staging = staging.unwrap();
                context.CopyResource(&staging, &picture);
                context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
                *(mapped.pData as *const [u8; 4])
            };
            assert!(got.iter().zip([200u8, 120, 56, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "{format:?}: {got:?}");
        }
    }

    #[test]
    fn a_pointer_that_moves_does_not_bring_another_picture_of_the_screen() {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
        use windows::Win32::Graphics::Direct3D11::D3D11_SUBRESOURCE_DATA;
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
        let (mut device, mut context) = (None, None);
        unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)) }.unwrap();
        let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.unwrap(), context.unwrap());
        let stage = super::super::compositor::Stage::new(&device, (8, 8)).unwrap();
        stage.set_composition(crate::scene::Composition::capture_only((8, 8), None, false, None));
        let solid = |format, texel: [u8; 4]| {
            let pixels = texel.repeat(8 * 8);
            let desc = D3D11_TEXTURE2D_DESC { Width: 8, Height: 8, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, ..Default::default() };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: 8 * 4, SysMemSlicePitch: 0 };
            let mut texture = None;
            unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }.unwrap();
            texture.unwrap()
        };
        let mut desktop = Desktop::default();
        let mut shown = |source: ID3D11Texture2D, pointer_only: bool| {
            desktop.take(&device, &context, &source, pointer_only).unwrap();
            let picture = desktop.show(&device, &context, None::<fn(&ID3D11Texture2D) -> windows::core::Result<()>>).unwrap();
            stage.push_capture(&device, &context, &picture).unwrap();
            let rgba = stage.snapshot().unwrap().2;
            [rgba[0], rgba[1], rgba[2]]
        };
        assert_eq!(shown(solid(DXGI_FORMAT_B8G8R8A8_UNORM, [200, 120, 56, 255]), false), [56, 120, 200]);
        // The mouse moves with the bag open: whatever Windows sends along is not the screen.
        for _ in 0..40 {
            assert_eq!(shown(solid(DXGI_FORMAT_R8G8B8A8_UNORM, [10, 48, 147, 255]), true), [56, 120, 200]);
        }
        // The game draws again.
        assert_eq!(shown(solid(DXGI_FORMAT_B8G8R8A8_UNORM, [90, 200, 30, 255]), false), [30, 200, 90]);
    }

    #[test]
    fn a_display_is_duplicated_with_the_pointer() {
        // Skipped where the screen cannot be duplicated (CI runners, a remote session).
        let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        let frames = Arc::new(AtomicU32::new(0));
        let size = Arc::new(std::sync::Mutex::new((0, 0)));
        let on_frame: OnFrame = Box::new({
            let (frames, size) = (frames.clone(), size.clone());
            move |_: &_, _: &_, texture: &ID3D11Texture2D, _| {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                unsafe { texture.GetDesc(&mut desc) };
                *size.lock().unwrap() = (desc.Width, desc.Height);
                frames.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        });
        let ended = Arc::new(AtomicBool::new(false));
        let on_end = Box::new({
            let ended = ended.clone();
            move || ended.store(true, Ordering::Release)
        });
        let Ok(duplication) = Duplication::start(monitor.0 as isize, 30, true, on_frame, on_end) else {
            return eprintln!("skipped, the screen cannot be duplicated here");
        };
        // The first picture comes at once, even on a still screen.
        let deadline = Instant::now() + Duration::from_secs(3);
        while frames.load(Ordering::Relaxed) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!duplication.is_finished());
        assert_eq!(duplication.stop(), Ok(()));
        assert!(ended.load(Ordering::Acquire));
        assert!(frames.load(Ordering::Relaxed) >= 1);
        let (w, h) = *size.lock().unwrap();
        assert!(w > 0 && h > 0);
    }
}
