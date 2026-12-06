//! Reflex (NVIDIA's low latency mode): the driver holds the title's update
//! thread at the start of a game tick until the card can take the frame that
//! tick makes, so the frame's input is read as late as it can be and no
//! frame waits in the queue behind another.
//!
//! The driver needs two things from an application: a call in which it may
//! sleep, just before a frame's simulation reads its input, and markers that
//! say where a frame's simulation, its submission and its present begin and
//! end, each with the frame's number. The title has neither (a console has
//! no such driver), so the layer gives both from what it knows of the
//! title's frame:
//!
//! - The sleep and the simulation's markers stand around the title's
//!   in-game tick (`larp_game::hooks::Hooks::ingame_tick`), on its update
//!   thread: the tick runs the job graph that reads the pads, updates the
//!   game, then waits for the render thread and builds the frame's draws.
//! - The submission begins where the title's submit thread begins a frame
//!   (the origin event, [`crate::frame`]) and ends at its present; the
//!   present's markers stand around the layer's present of it. With frame
//!   generation that is where the frame is handed over: the driver puts the
//!   number on the swap chain's next present, whichever picture that shows.
//!
//! A frame's number is given at its tick and has to stand on its present,
//! which another thread makes a tick or two later. It goes there with the
//! frame, by the three places where the title hands a frame on:
//!
//! - The update thread flips the frame heaps once in the tick, when the
//!   render thread has finished the frame before and before it is let into
//!   this one ([`frame_built`]): the tick's number waits there for the
//!   render thread. A number still waiting from an earlier flip is of a
//!   frame the render thread never began.
//! - The render thread begins a frame by posting its token item to the
//!   submit thread ([`frame_posted`], `Hooks::post_frame_token`): the
//!   number joins a queue in the items' order, or with no number waiting
//!   (a frame no tick built: the loading screen) a new one does.
//! - The submit thread runs that item as the origin event and takes the
//!   queue's oldest number; the present that follows carries it.
//!
//! A tick that builds no frame (a change of the game's state) marks a
//! simulation whose number no present takes.
//!
//! The calls are NVAPI's (`nvapi64.dll`): the driver's own on Windows, and
//! under Proton dxvk-nvapi's, which hands them to vkd3d-proton's low latency
//! device (`VK_NV_low_latency2`). dxvk-nvapi numbers the frames anew in the
//! order it first sees each; vkd3d-proton takes the number 0 as none,
//! expects the presents' numbers to rise, and gives each submission the
//! lowest number of a simulation start above the last present's end. Numbers
//! from one counter, first marked at their ticks and presented in the ticks'
//! order, meet all of it; where frames of ticks and frames of none mix (into
//! and out of the loading screen) a present can come out of order, and
//! vkd3d-proton then leaves it without a number.
//!
//! The mode is asked for ([`set`]: off, on, or on with boost, which also
//! holds the card at its highest clock whatever the load) by the layer's
//! settings, at the start and from its menu while the title runs. What is
//! asked for is given to the driver by the title's thread that next comes
//! to a tick, an origin event or a present, so NVAPI is first called where
//! the host device is sure to be there, and is not loaded at all while the
//! mode stays off.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use windows::Win32::Graphics::Dxgi::IDXGISwapChain3;
use windows::core::{GUID, Interface};

/// NVAPI's functions, by their numbers for `nvapi_QueryInterface`.
const INITIALIZE: u32 = 0x0150_E828;
const SET_SLEEP_MODE: u32 = 0xAC1C_A9E0;
const SLEEP: u32 = 0x852C_D1D2;
const SET_LATENCY_MARKER: u32 = 0xD998_4C05;

/// `NV_SET_SLEEP_MODE_PARAMS_V1`.
#[repr(C)]
struct SleepMode {
    version: u32,
    low_latency: u8,
    boost: u8,
    /// The shortest frame the driver's sleep allows, 0 for no limit.
    minimum_interval_us: u32,
    use_markers: u8,
    use_min_queue_time: u8,
    reserved: [u8; 30],
}

/// `NV_LATENCY_MARKER_PARAMS_V1`.
#[repr(C)]
struct Marker {
    version: u32,
    frame: u64,
    kind: u32,
    reserved0: u64,
    reserved: [u8; 56],
}

/// `IAmdExtAntiLagApi` GUID (`ffx_antilag2_dx12.h`).
const IID_IAMD_EXT_ANTILAG_API: GUID = GUID::from_values(
    0x4408_5fbe,
    0xe839,
    0x40c5,
    [0xbf, 0x38, 0x0e, 0xbc, 0x5a, 0xb4, 0xd0, 0xa6],
);

/// `IID_IFfxAntiLag2Data` GUID (`AntiLag2-SDK` README): poked into the DXGI
/// swap chain's private data so FidelityFX 3.1.1+ (`LARP_FSR_PROXY=1`) calls
/// `SetFrameGenFrameType` automatically for each real and interpolated frame.
const IID_IFFX_ANTILAG2_DATA: GUID = GUID::from_values(
    0x5083_ae5b,
    0x8070,
    0x4fca,
    [0x8e, 0xe5, 0x35, 0x82, 0xdd, 0x36, 0x7d, 0x13],
);

/// `AMD::AntiLag2DX12::Context` — exact C++ x64 layout, because FidelityFX's
/// `amd_fidelityfx_framegeneration_dx12.dll` dereferences the pointer passed
/// via `IID_IFfxAntiLag2Data`.
#[repr(C)]
struct AntiLag2Context {
    api: *mut c_void,
    enabled: bool,
    max_fps: u32,
}

/// `AMD::AntiLag2DX12::APIData_v1`.
#[repr(C)]
struct AntiLag2DataV1 {
    size: u32,
    version: u32,
    mode: u32,
    control_str: *const u8,
    control_str_len: u32,
    max_fps: u32,
}

/// `AMD::AntiLag2DX12::APIData_v2`.
#[repr(C)]
struct AntiLag2DataV2 {
    size: u32,
    version: u32,
    flags: u32,
    frame_idx: u64,
    reserved: [u64; 19],
}

/// `AntiLag2Data` passed to `IDXGISwapChain::SetPrivateData(IID_IFfxAntiLag2Data, ...)`.
#[repr(C)]
struct FfxAntiLag2Data {
    context: *mut AntiLag2Context,
    enabled: bool,
    _pad: [u8; 7],
}

const ANTILAG2_FLAG_SIGNAL_FG_FRAME_TYPE: u32 = 1 << 2;
const ANTILAG2_FLAG_IS_INTERPOLATED: u32 = 1 << 3;
const ANTILAG2_FLAG_SIGNAL_END_OF_FRAME: u32 = 1 << 5;

const _: () = assert!(
    size_of::<SleepMode>() == 44
        && size_of::<Marker>() == 88
        && size_of::<AntiLag2Context>() == 16
        && size_of::<AntiLag2DataV1>() == 32
        && size_of::<AntiLag2DataV2>() == 176
        && size_of::<FfxAntiLag2Data>() == 16
);

/// A structure's version word: its size, and version 1 above it.
const fn version<T>() -> u32 {
    size_of::<T>() as u32 | 1 << 16
}

/// `NV_LATENCY_MARKER_TYPE`.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    SimulationStart = 0,
    SimulationEnd = 1,
    SubmitStart = 2,
    SubmitEnd = 3,
    PresentStart = 4,
    PresentEnd = 5,
}

/// Calls `IAmdExtAntiLagApi::UpdateAntiLagState(this, data)` (vtable slot 3).
///
/// # Safety
/// `api` must be a live `IAmdExtAntiLagApi*` returned by `AmdExtD3DCreateInterface`.
unsafe fn antilag2_call(api: *mut c_void, data: *mut c_void) -> i32 {
    let vtbl = unsafe { *(api as *const *const *const c_void) };
    let f: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 = unsafe { std::mem::transmute(*vtbl.add(3)) };
    unsafe { f(api, data) }
}

/// Calls `IUnknown::Release(this)` (vtable slot 2).
unsafe fn com_release(obj: *mut c_void) -> u32 {
    let vtbl = unsafe { *(obj as *const *const *const c_void) };
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = unsafe { std::mem::transmute(*vtbl.add(2)) };
    unsafe { f(obj) }
}

/// Pinned heap pointer to `AMD::AntiLag2DX12::Context` (lives as long as the host D3D12 device).
struct AntiLag2Handle {
    ctx: *mut AntiLag2Context,
}

// SAFETY: `ctx.api` is immutable after initialization; `UpdateAntiLagState` is
// documented by AMD's Anti-Lag 2 SDK to be invoked concurrently from game
// update (`Update`) and render/present (`MarkEndOfFrameRendering`,
// `SetFrameGenFrameType`) threads; mode updates are serialized by `GIVING`.
unsafe impl Send for AntiLag2Handle {}
unsafe impl Sync for AntiLag2Handle {}

enum Backend {
    /// Through Streamline (`crate::slfg`, whose frame generation needs its Reflex).
    Streamline,
    /// Direct NVIDIA NVAPI (`nvapi64.dll`).
    NvApi {
        device: usize,
        set_sleep_mode: unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32,
        sleep: unsafe extern "C" fn(*mut c_void) -> i32,
        marker: unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32,
    },
    /// AMD Radeon Anti-Lag 2.0 DX12 (`amdxc64.dll` -> `IAmdExtAntiLagApi`).
    AntiLag2(AntiLag2Handle),
}

struct Api {
    backend: Backend,
}

/// What the driver's low latency mode is asked to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    On = 1,
    /// On, and the card held at its highest clock.
    Boost = 2,
}

/// NVAPI's calls, or why there are none; looked for when the mode is first
/// asked to be on.
static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// The mode asked for, the one last given to the driver (`NONE` before the
/// first), and whether the driver has the mode on.
static WANTED: AtomicU8 = AtomicU8::new(Mode::On as u8);
static GIVEN: AtomicU8 = AtomicU8::new(NONE);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const NONE: u8 = u8::MAX;

/// Asks for `mode`, from any thread at any time.
pub fn set(mode: Mode) {
    WANTED.store(mode as u8, Relaxed);
}

/// For the settings menu: how the mode stands now.
pub fn status() -> String {
    let wanted = wanted_now();
    if GIVEN.load(Relaxed) != wanted {
        return larp_core::i18n::text("status.reflex_next_frame").to_owned();
    }
    match API.get() {
        Some(Err(why)) if wanted != Mode::Off as u8 => larp_core::i18n::format("status.not_there", &[why]),
        _ if wanted != Mode::Off as u8 && !ACTIVE.load(Relaxed) => {
            larp_core::i18n::text("status.reflex_refused").to_owned()
        }
        Some(Ok(Api { backend: Backend::AntiLag2(_), .. })) if ACTIVE.load(Relaxed) => {
            "AMD Anti-Lag 2 (Alt+Shift+L)".to_owned()
        }
        _ => String::new(),
    }
}

/// The calls while the mode is on. A change of what is asked for is given
/// to the driver first.
/// The mode asked for; at least on while Streamline generates frames,
/// which needs Reflex.
fn wanted_now() -> u8 {
    let wanted = WANTED.load(Relaxed);
    if wanted == Mode::Off as u8 && crate::slfg::live() && crate::dlssfg::asked_count() != 0 { Mode::On as u8 } else { wanted }
}

fn api() -> Option<&'static Api> {
    let wanted = wanted_now();
    if GIVEN.load(Relaxed) != wanted {
        give(wanted);
    }
    if ACTIVE.load(Relaxed) { API.get()?.as_ref().ok() } else { None }
}

/// Gives the mode asked for to the driver: one thread at a time.
#[cold]
fn give(wanted: u8) {
    static GIVING: Mutex<()> = Mutex::new(());
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    if GIVEN.load(Relaxed) == wanted {
        return;
    }
    let on = wanted != Mode::Off as u8;
    // Off with NVAPI never loaded: nothing to tell the driver.
    let api = if on { Some(API.get_or_init(load)) } else { API.get() };
    let active = match api {
        None => false,
        Some(Err(why)) => {
            if on {
                tracing::info!("Reflex: not available: {why}");
            }
            false
        }
        Some(Ok(api)) => match &api.backend {
            Backend::Streamline => {
                let boost = wanted == Mode::Boost as u8;
                let status = crate::slfg::reflex_set(u32::from(on) + u32::from(boost));
                if status != 0 {
                    tracing::warn!(status, "Reflex: Streamline refused the low latency mode");
                    false
                } else if on {
                    tracing::info!(
                        boost,
                        "Reflex: low latency mode on (Streamline); the update thread sleeps before each game tick"
                    );
                    true
                } else {
                    tracing::info!("Reflex: low latency mode off (Streamline)");
                    false
                }
            }
            Backend::NvApi { device, set_sleep_mode, .. } => {
                let boost = wanted == Mode::Boost as u8;
                let mut mode = SleepMode {
                    version: version::<SleepMode>(),
                    low_latency: u8::from(on),
                    boost: u8::from(boost),
                    minimum_interval_us: 0,
                    use_markers: 1,
                    use_min_queue_time: 0,
                    reserved: [0; 30],
                };
                // SAFETY: the host device and a structure of the version it
                // names. The mode is the device's: a swap chain made later
                // takes it.
                let status = unsafe { set_sleep_mode(*device as *mut c_void, &mut mode) };
                if status != 0 {
                    tracing::warn!(status, "Reflex: NvAPI_D3D_SetSleepMode refused the low latency mode (status -3: the driver has none)");
                    false
                } else if on {
                    tracing::info!(
                        boost,
                        "Reflex: low latency mode on; the update thread sleeps before each game tick for as long as the driver says"
                    );
                    true
                } else {
                    tracing::info!("Reflex: low latency mode off");
                    false
                }
            }
            Backend::AntiLag2(al2) => {
                let max_fps = antilag2_max_fps();
                let mut data = AntiLag2DataV1 {
                    size: size_of::<AntiLag2DataV1>() as u32,
                    version: 1,
                    mode: if on { 1 } else { 2 },
                    control_str: std::ptr::null(),
                    control_str_len: 0,
                    max_fps,
                };
                // SAFETY: serialized by `GIVING`; `al2.ctx` is a valid pinned
                // `AMD::AntiLag2DX12::Context` whose `api` is live.
                let hr = unsafe {
                    (*al2.ctx).enabled = on;
                    (*al2.ctx).max_fps = max_fps;
                    antilag2_call((*al2.ctx).api, (&raw mut data).cast())
                };
                if hr < 0 {
                    tracing::warn!(hr = format_args!("{hr:#x}"), "AMD Anti-Lag 2: UpdateAntiLagState(v1) refused");
                    false
                } else if on {
                    tracing::info!(
                        max_fps,
                        "AMD Anti-Lag 2: low latency mode on; the update thread sleeps before each game tick (Alt+Shift+L for AMD latency overlay, Right Ctrl to compare)"
                    );
                    true
                } else {
                    tracing::info!("AMD Anti-Lag 2: low latency mode off");
                    false
                }
            }
        },
    };
    ACTIVE.store(active, Relaxed);
    GIVEN.store(wanted, Relaxed);
}

fn antilag2_disabled() -> bool {
    std::env::var("LARP_ANTILAG2")
        .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn antilag2_max_fps() -> u32 {
    std::env::var("LARP_ANTILAG2_MAX_FPS")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

fn load_antilag2(host: &crate::host::Host) -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    if antilag2_disabled() {
        return Err("disabled by LARP_ANTILAG2=0".into());
    }
    let name: Vec<u16> = "amdxc64.dll\0".encode_utf16().collect();
    // SAFETY: terminated UTF-16 module name; `amdxc64.dll` is already loaded by D3D12 on AMD GPUs.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return Err("amdxc64.dll not loaded (not an AMD DX12 driver)".into());
    }
    // SAFETY: live module handle and terminated export name.
    let create_fn = unsafe { GetProcAddress(module, c"AmdExtD3DCreateInterface".as_ptr().cast()) }
        .ok_or("amdxc64.dll has no AmdExtD3DCreateInterface")?;
    type CreateInterface = unsafe extern "C" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    let create: CreateInterface = unsafe { std::mem::transmute(create_fn) };
    let mut raw_api: *mut c_void = std::ptr::null_mut();
    // SAFETY: live host ID3D12Device* and valid IID / out-pointer.
    let hr = unsafe { create(host.device.as_raw(), &IID_IAMD_EXT_ANTILAG_API, &mut raw_api) };
    if hr != 0 || raw_api.is_null() {
        return Err(format!("AmdExtD3DCreateInterface(IAmdExtAntiLagApi) failed ({hr:#x})"));
    }
    // Match `AMD::AntiLag2DX12::Initialize`: initialize with mode=2 (disabled) first.
    let mut init_data = AntiLag2DataV1 {
        size: size_of::<AntiLag2DataV1>() as u32,
        version: 1,
        mode: 2,
        control_str: std::ptr::null(),
        control_str_len: 0,
        max_fps: 0,
    };
    let hr = unsafe { antilag2_call(raw_api, (&raw mut init_data).cast()) };
    if hr != 0 {
        unsafe { com_release(raw_api) };
        return Err(format!("AMD Anti-Lag 2 init failed ({hr:#x})"));
    }
    let ctx = Box::into_raw(Box::new(AntiLag2Context { api: raw_api, enabled: false, max_fps: 0 }));
    tracing::info!("AMD Anti-Lag 2: initialized via amdxc64.dll (IAmdExtAntiLagApi)");
    Ok(Api { backend: Backend::AntiLag2(AntiLag2Handle { ctx }) })
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    let host = crate::host::host().ok_or("no host device")?;
    if crate::slfg::reflex_ready() {
        tracing::info!("Reflex: through Streamline (its frame generation needs Streamline's Reflex and PCL markers)");
        return Ok(Api { backend: Backend::Streamline });
    }
    let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
    // SAFETY: a terminated name.
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    if module.is_null() {
        return match load_antilag2(host) {
            Ok(api) => Ok(api),
            Err(al2_why) => Err(format!("no nvapi64.dll; AMD Anti-Lag 2 unavailable ({al2_why})")),
        };
    }
    // SAFETY: a loaded module and a terminated name.
    let query = unsafe { GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast()) }
        .ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
    // SAFETY: NVAPI's one export, which takes a function's number and
    // returns the function or null.
    let query: unsafe extern "C" fn(u32) -> *mut c_void = unsafe { std::mem::transmute(query) };
    let find = |id: u32, name: &str| {
        // SAFETY: as above.
        let f = unsafe { query(id) };
        if f.is_null() { Err(format!("NVAPI has no {name}")) } else { Ok(f) }
    };
    // SAFETY: each is NVAPI's function of that number, with its signature
    // from NVAPI's header.
    let (initialize, set_sleep_mode, sleep, marker) = unsafe {
        (
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(find(INITIALIZE, "NvAPI_Initialize")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32>(find(
                SET_SLEEP_MODE,
                "NvAPI_D3D_SetSleepMode",
            )?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(find(SLEEP, "NvAPI_D3D_Sleep")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32>(find(
                SET_LATENCY_MARKER,
                "NvAPI_D3D_SetLatencyMarker",
            )?),
        )
    };
    // SAFETY: NVAPI's initialisation, which takes nothing.
    let status = unsafe { initialize() };
    if status != 0 {
        return match load_antilag2(host) {
            Ok(api) => Ok(api),
            Err(_) => Err(format!("NvAPI_Initialize: status {status}")),
        };
    }
    Ok(Api {
        backend: Backend::NvApi {
            device: host.device.as_raw() as usize,
            set_sleep_mode,
            sleep,
            marker,
        },
    })
}

/// The counter the frames' numbers come from (the first is 1).
static LAST: AtomicU64 = AtomicU64::new(0);

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// The frame of the tick being run (only the update thread ticks), and the
/// last one whose heaps flipped.
static TICK: AtomicU64 = AtomicU64::new(0);
static FLIPPED: AtomicU64 = AtomicU64::new(0);

/// The frame the update thread has built and the render thread has not
/// begun, 0 for none.
static BUILT: AtomicU64 = AtomicU64::new(0);

/// A frame's number, and whether a tick gave it.
type Frame = (u64, bool);

/// Frames whose token item the render thread has posted and the submit
/// thread has not run, oldest first, and the frame the submit thread is in.
#[derive(Default)]
struct Submitting {
    posted: VecDeque<Frame>,
    current: Option<Frame>,
}

/// The render thread ends a frame only when the submit thread has made the
/// present before last (one present is in flight), so more posted frames
/// than this are of items that did not come to the origin event.
const POSTED: usize = 4;

fn submitting() -> std::sync::MutexGuard<'static, Submitting> {
    static SUBMITTING: OnceLock<Mutex<Submitting>> = OnceLock::new();
    SUBMITTING.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Since the last line: sleeps, their microseconds and the longest; presents
/// that carried a tick's number and those that carried their own; built
/// frames the render thread did not begin and posted ones the submit thread
/// did not; calls NVAPI refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static OF_A_TICK: AtomicU64 = AtomicU64::new(0);
static OF_THEIR_OWN: AtomicU64 = AtomicU64::new(0);
static NOT_BEGUN: AtomicU64 = AtomicU64::new(0);
static NOT_RUN: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn mark(api: &Api, frame: u64, kind: Kind) {
    match &api.backend {
        Backend::Streamline => {
            if crate::slfg::pcl_marker(frame, kind as u32) != 0 {
                REFUSED.fetch_add(1, Relaxed);
            }
        }
        Backend::NvApi { device, marker, .. } => {
            let mut m = Marker { version: version::<Marker>(), frame, kind: kind as u32, reserved0: 0, reserved: [0; 56] };
            // SAFETY: the host device and a structure of the version it names.
            if unsafe { marker(*device as *mut c_void, &mut m) } != 0 {
                REFUSED.fetch_add(1, Relaxed);
            }
        }
        Backend::AntiLag2(al2) => {
            // Anti-Lag 2 needs `MarkEndOfFrameRendering` once the main rendering
            // workload has been submitted, right before Present (required with FG,
            // harmless without).
            if matches!(kind, Kind::SubmitEnd) {
                let mut v2 = AntiLag2DataV2 {
                    size: size_of::<AntiLag2DataV2>() as u32,
                    version: 2,
                    flags: ANTILAG2_FLAG_SIGNAL_END_OF_FRAME,
                    frame_idx: 0,
                    reserved: [0; 19],
                };
                // SAFETY: live pinned AntiLag2Context.
                let hr = unsafe { antilag2_call((*al2.ctx).api, (&raw mut v2).cast()) };
                if hr < 0 {
                    REFUSED.fetch_add(1, Relaxed);
                }
            }
        }
    }
}

/// Pokes `IID_IFfxAntiLag2Data` into `swap_chain`'s private data so AMD's
/// FidelityFX 3.1.1+ swap-chain proxy (`LARP_FSR_PROXY=1`) automatically calls
/// `SetFrameGenFrameType` for each real and interpolated frame.
pub(crate) fn sync_fsr_swap_chain(swap_chain: &IDXGISwapChain3) {
    let Some(Ok(Api { backend: Backend::AntiLag2(al2), .. })) = API.get() else {
        return;
    };
    let data = FfxAntiLag2Data {
        context: al2.ctx,
        enabled: ACTIVE.load(Relaxed),
        _pad: [0; 7],
    };
    // SAFETY: live swap chain and valid 16-byte `FfxAntiLag2Data` struct whose
    // `context` pointer lives for the process lifetime.
    if let Err(e) = unsafe {
        swap_chain.SetPrivateData(
            &IID_IFFX_ANTILAG2_DATA,
            size_of::<FfxAntiLag2Data>() as u32,
            (&raw const data).cast(),
        )
    } {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(error = %e, "AMD Anti-Lag 2: SetPrivateData(IID_IFfxAntiLag2Data) failed");
        }
    }
}

/// Informs Anti-Lag 2 whether the frame about to be presented is interpolated
/// (used when frame generation runs *without* the FidelityFX swap-chain proxy,
/// e.g. MVFG or non-proxy FSR).
pub(crate) fn set_fg_frame_type(interpolated: bool) {
    let Some(api) = api() else { return };
    let Backend::AntiLag2(al2) = &api.backend else { return };
    let mut flags = ANTILAG2_FLAG_SIGNAL_FG_FRAME_TYPE;
    if interpolated {
        flags |= ANTILAG2_FLAG_IS_INTERPOLATED;
    }
    let mut v2 = AntiLag2DataV2 {
        size: size_of::<AntiLag2DataV2>() as u32,
        version: 2,
        flags,
        frame_idx: 0,
        reserved: [0; 19],
    };
    // SAFETY: live pinned AntiLag2Context.
    let hr = unsafe { antilag2_call((*al2.ctx).api, (&raw mut v2).cast()) };
    if hr < 0 {
        REFUSED.fetch_add(1, Relaxed);
    }
}

/// The title's update thread is about to run a game tick: the driver's
/// sleep, then the simulation of a new frame begins.
pub fn tick_begin() {
    let Some(api) = api() else { return };
    let frame = number();
    {
        let _zone = larp_tracy::zone!("Reflex: the driver's sleep before the game tick");
        let before = Instant::now();
        let refused = match &api.backend {
            Backend::Streamline => crate::slfg::reflex_sleep(frame) != 0,
            Backend::NvApi { device, sleep, .. } => {
                // SAFETY: the host device.
                unsafe { sleep(*device as *mut c_void) != 0 }
            }
            Backend::AntiLag2(al2) => {
                // Calling `UpdateAntiLagState(nullptr)` inserts the driver's
                // latency-reducing delay (`S_OK` = 0 and `S_FALSE` = 1 both succeed).
                let hr = unsafe { antilag2_call((*al2.ctx).api, std::ptr::null_mut()) };
                hr != 0 && hr != 1
            }
        };
        if refused {
            REFUSED.fetch_add(1, Relaxed);
        }
        let slept = before.elapsed().as_micros() as u64;
        SLEEPS.fetch_add(1, Relaxed);
        SLEPT_US.fetch_add(slept, Relaxed);
        LONGEST_US.fetch_max(slept, Relaxed);
    }
    TICK.store(frame, Relaxed);
    mark(api, frame, Kind::SimulationStart);
}

/// The game tick [`tick_begin`] opened has returned.
pub fn tick_end() {
    let frame = TICK.swap(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::SimulationEnd);
    }
}

/// The update thread flips the frame heaps: the tick it is in has a frame
/// for the render thread. Outside a tick (the title's start and end) and at
/// a tick's second flip, nothing.
pub fn frame_built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 && FLIPPED.swap(frame, Relaxed) != frame && BUILT.swap(frame, Relaxed) != 0 {
        NOT_BEGUN.fetch_add(1, Relaxed);
    }
}

/// The render thread posts a frame's token item, with the token the frame's
/// record has: 0 for a new frame, whose item the submit thread runs as the
/// origin event. A record that has its token is shown again with no origin
/// event; its present takes a number of its own.
pub fn frame_posted(token: u64) {
    let built = BUILT.swap(0, Relaxed);
    if token != 0 {
        NOT_BEGUN.fetch_add(u64::from(built != 0), Relaxed);
        return;
    }
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let frame = if built != 0 { (built, true) } else { (number(), false) };
    let mut submitting = submitting();
    submitting.posted.push_back(frame);
    while submitting.posted.len() > POSTED {
        submitting.posted.pop_front();
        NOT_RUN.fetch_add(1, Relaxed);
    }
}

/// The title's submit thread begins a frame at the origin event: the oldest
/// posted one, or with none posted one of its own.
pub(crate) fn submit_begin() {
    let Some(api) = api() else { return };
    let frame = {
        let mut submitting = submitting();
        let frame = submitting.posted.pop_front().unwrap_or_else(|| (number(), false));
        submitting.current = Some(frame);
        frame.0
    };
    mark(api, frame, Kind::SubmitStart);
}

/// The title presents: the frame its submission ends and its present
/// begins with, for [`present_end`]; 0 without the mode.
pub(crate) fn present_begin() -> u64 {
    let Some(api) = api() else { return 0 };
    let (frame, ticked) = submitting().current.take().unwrap_or_else(|| (number(), false));
    if ticked { &OF_A_TICK } else { &OF_THEIR_OWN }.fetch_add(1, Relaxed);
    mark(api, frame, Kind::SubmitEnd);
    mark(api, frame, Kind::PresentStart);
    PRESENTING.store(frame, Relaxed);
    frame
}

/// The number of the frame being presented (0: none, Reflex inactive), for
/// Streamline's tags of it (`crate::slfg`).
static PRESENTING: AtomicU64 = AtomicU64::new(0);

pub(crate) fn presenting() -> u64 {
    if ACTIVE.load(Relaxed) { PRESENTING.load(Relaxed) } else { 0 }
}

/// The present [`present_begin`] opened has been made.
pub(crate) fn present_end(frame: u64) {
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::PresentEnd);
    }
}

/// The log's line of what was counted since the last, while the mode is on.
pub(crate) fn line() {
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let sleeps = SLEEPS.swap(0, Relaxed);
    let slept = SLEPT_US.swap(0, Relaxed);
    tracing::debug!(
        "Reflex since the last line: {} sleeps before a game tick, {:.1} ms on average, the longest {:.1} ms; presents with a tick's frame number {} and with one of their own {}; built frames the render thread did not begin {} and posted ones the submit thread did not {}; calls refused {}",
        sleeps,
        slept as f64 / 1e3 / sleeps.max(1) as f64,
        LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
        OF_A_TICK.swap(0, Relaxed),
        OF_THEIR_OWN.swap(0, Relaxed),
        NOT_BEGUN.swap(0, Relaxed),
        NOT_RUN.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
    );
}
