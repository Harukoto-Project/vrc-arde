//! SteamVRのオーバーレイに通知を出す。openvr_api.dll は SteamVR に入っているものを読み込む。
//! 通知を出す間だけ接続し、SteamVR が起動していなければ何もしない(起動させない)。

#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{env, fs, thread};

use cpui::{App, Context, Offscreen, Theme, Ui};
use libloading::Library;

use crate::notice::{self, Kind, Notice};
use crate::theme::theme;

/// EVRApplicationType
const OVERLAY: i32 = 2;
const BACKGROUND: i32 = 3;
/// VRInitError_Init_NoServerForBackgroundApp
const NOT_RUNNING: i32 = 121;

/// openvr_capi.h の VR_IVROverlay_FnTable での位置 (IVROverlay_029)
const INTERFACE: &CStr = c"FnTable:IVROverlay_029";
const CREATE_OVERLAY: usize = 1;
const DESTROY_OVERLAY: usize = 3;
const SET_WIDTH_IN_METERS: usize = 22;
const SET_TRANSFORM_DEVICE_RELATIVE: usize = 35;
const SHOW_OVERLAY: usize = 43;
const SET_OVERLAY_RAW: usize = 63;

type Init = unsafe extern "C" fn(*mut i32, i32) -> isize;
type Shutdown = unsafe extern "C" fn();
type GetInterface = unsafe extern "C" fn(*const c_char, *mut i32) -> isize;
type CreateOverlay = unsafe extern "system" fn(*const c_char, *const c_char, *mut u64) -> i32;
type Handle = unsafe extern "system" fn(u64) -> i32;
type SetWidth = unsafe extern "system" fn(u64, f32) -> i32;
type SetTransform = unsafe extern "system" fn(u64, u32, *const [[f32; 4]; 3]) -> i32;
type SetRaw = unsafe extern "system" fn(u64, *mut c_void, u32, u32, u32) -> i32;

/// SteamVRの場所は openvrpaths.vrpath に書かれている
pub fn library_path() -> Option<PathBuf> {
    let paths = PathBuf::from(env::var_os("LOCALAPPDATA")?).join("openvr/openvrpaths.vrpath");
    let paths: serde_json::Value = serde_json::from_slice(&fs::read(paths).ok()?).ok()?;
    Some(PathBuf::from(paths["runtime"][0].as_str()?).join("bin/win64/openvr_api.dll"))
}

struct Session<'a> {
    library: &'a Library,
    table: *const usize,
    overlay: u64,
}

impl<'a> Session<'a> {
    /// SteamVRが起動していなければ Ok(None)
    fn open(library: &'a Library) -> Result<Option<Session<'a>>, String> {
        // SAFETY: 型は openvr_capi.h の宣言と同じ
        unsafe {
            let init = library.get::<Init>(b"VR_InitInternal\0").map_err(|e| e.to_string())?;
            let shutdown = library.get::<Shutdown>(b"VR_ShutdownInternal\0").map_err(|e| e.to_string())?;
            let interface = library.get::<GetInterface>(b"VR_GetGenericInterface\0").map_err(|e| e.to_string())?;

            // オーバーレイとして初期化すると SteamVR が起動してしまうので、先に起動中か確かめる
            let mut error = 0;
            init(&mut error, BACKGROUND);
            if error == NOT_RUNNING {
                return Ok(None);
            }
            if error != 0 {
                return Err(format!("VR_Init {error}"));
            }
            shutdown();
            init(&mut error, OVERLAY);
            if error != 0 {
                return Err(format!("VR_Init {error}"));
            }
            let table = interface(INTERFACE.as_ptr(), &mut error) as *const usize;
            if error != 0 || table.is_null() {
                shutdown();
                return Err(format!("IVROverlay {error}"));
            }
            let mut session = Session { library, table, overlay: 0 };
            let create: CreateOverlay = session.function(CREATE_OVERLAY);
            let status = create(c"dev.harukoto.arde.notice".as_ptr(), c"ARDE".as_ptr(), &mut session.overlay);
            if status != 0 {
                return Err(format!("CreateOverlay {status}"));
            }
            session.function::<SetWidth>(SET_WIDTH_IN_METERS)(session.overlay, 0.36);
            // 頭の正面 0.9m、少し下
            let transform = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, -0.18], [0.0, 0.0, 1.0, -0.9]];
            session.function::<SetTransform>(SET_TRANSFORM_DEVICE_RELATIVE)(session.overlay, 0, &transform);
            Ok(Some(session))
        }
    }

    /// # Safety
    /// F は index の関数の型であること
    unsafe fn function<F: Copy>(&self, index: usize) -> F {
        // SAFETY: table は関数ポインタが並んだ表で、index は範囲内
        unsafe { std::mem::transmute_copy::<usize, F>(&*self.table.add(index)) }
    }

    fn show(&self, rgba: &mut [u8], width: u32, height: u32) {
        // SAFETY: rgba は width × height × 4 バイト
        unsafe {
            self.function::<SetRaw>(SET_OVERLAY_RAW)(self.overlay, rgba.as_mut_ptr().cast(), width, height, 4);
            self.function::<Handle>(SHOW_OVERLAY)(self.overlay);
        }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // SAFETY: open で初期化したものを閉じる
        unsafe {
            if self.overlay != 0 {
                self.function::<Handle>(DESTROY_OVERLAY)(self.overlay);
            }
            if let Ok(shutdown) = self.library.get::<Shutdown>(b"VR_ShutdownInternal\0") {
                shutdown();
            }
        }
    }
}

struct Painter(Notice);

impl App for Painter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        notice::view(ui, &self.0);
    }
}

/// 通知を画像にする。OpenVRは乗算していないアルファを受け取る
fn render(notice: &Notice) -> Option<(Vec<u8>, u32, u32)> {
    let mut target = Offscreen::new_transparent(notice::WIDTH, notice::HEIGHT, 2.0).ok()?;
    Context::new(theme(Theme::dark())).frame(&mut target, &mut Painter(notice.clone()));
    let snapshot = target.snapshot();
    let mut rgba = Vec::with_capacity(snapshot.pixels.len() * 4);
    for pixel in &snapshot.pixels {
        let [a, r, g, b] = pixel.to_be_bytes();
        let straight = |c: u8| (u32::from(c) * 255).checked_div(u32::from(a)).unwrap_or(0).min(255) as u8;
        rgba.extend([straight(r), straight(g), straight(b), a]);
    }
    Some((rgba, snapshot.width, snapshot.height))
}

/// None を送ると通知を消す
pub fn start(report: impl Fn(String) + Send + 'static) -> Sender<Option<Notice>> {
    let (sender, receiver) = channel();
    thread::spawn(move || run(&receiver, &report));
    sender
}

fn run(receiver: &Receiver<Option<Notice>>, report: &dyn Fn(String)) {
    let Some(path) = library_path() else { return };
    // SAFETY: SteamVR付属のライブラリ
    let Ok(library) = (unsafe { Library::new(path) }) else { return };
    let mut session: Option<Session<'_>> = None;
    let mut current: Option<Notice> = None;
    loop {
        let message = match &current {
            Some(notice) if notice.kind == Kind::Charging => receiver.recv_timeout(Duration::from_millis(100)),
            Some(notice) => receiver.recv_timeout(notice.remaining()),
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(notice) => {
                current = notice;
                if current.is_some() && session.is_none() {
                    match Session::open(&library) {
                        Ok(opened) => session = opened,
                        Err(error) => report(error),
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        current = current.filter(|notice| !notice.remaining().is_zero() && session.is_some());
        match (&current, &session) {
            (Some(notice), Some(session)) => {
                if let Some((mut rgba, width, height)) = render(notice) {
                    session.show(&mut rgba, width, height);
                }
            }
            _ => session = None,
        }
    }
}
