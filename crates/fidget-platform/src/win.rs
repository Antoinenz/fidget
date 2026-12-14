//! Windows: SetThreadExecutionState, SendInput, GetLastInputInfo, and power,
//! display, lid and session events through a hidden window.

use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, GetSystemPowerStatus,
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
    SYSTEM_POWER_STATUS, SetThreadExecutionState,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, INPUT_0, INPUT_MOUSE, LASTINPUTINFO, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    MSG, REGISTER_NOTIFICATION_FLAGS, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetCursorPos, TranslateMessage, WINDOW_EX_STYLE,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{GUID, w};

use crate::{Battery, Event, Permission, Platform, Point, Rect, SystemEvent, send_and_wait};

// Power setting GUIDs (winnt.h).
const GUID_CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
const GUID_LIDSWITCH_STATE_CHANGE: GUID = GUID::from_u128(0xba3e0f4d_b817_4094_a2d1_d56379e6a0f3);

const PBT_APMSUSPEND: u32 = 0x0004;
const PBT_APMRESUMESUSPEND: u32 = 0x0007;
const PBT_APMRESUMEAUTOMATIC: u32 = 0x0012;
const PBT_POWERSETTINGCHANGE: u32 = 0x8013;
const WTS_SESSION_LOCK: u32 = 0x7;
const WTS_SESSION_UNLOCK: u32 = 0x8;
const DEVICE_NOTIFY_WINDOW_HANDLE: REGISTER_NOTIFICATION_FLAGS = REGISTER_NOTIFICATION_FLAGS(0);

pub struct WinPlatform {
    holding: bool,
}

pub fn native() -> Box<dyn Platform> {
    Box::new(WinPlatform { holding: false })
}

fn cursor() -> Option<POINT> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| p)
}

fn virtual_screen() -> RECT {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left: x,
            top: y,
            right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

fn send_mouse(
    dx: i32,
    dy: i32,
    flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
) -> Result<(), String> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        // Blocked by UIPI when an elevated window is in front.
        Err("SendInput was blocked".into())
    }
}

impl Platform for WinPlatform {
    fn hold_awake(&mut self, display: bool) -> Result<(), String> {
        let mut flags = ES_CONTINUOUS | ES_SYSTEM_REQUIRED;
        if display {
            flags |= ES_DISPLAY_REQUIRED;
        }
        // The request belongs to the calling thread, which is the engine thread for the app's life.
        let prev = unsafe { SetThreadExecutionState(flags) };
        if prev.0 == 0 {
            return Err("SetThreadExecutionState failed".into());
        }
        self.holding = true;
        Ok(())
    }

    fn release_awake(&mut self) {
        if self.holding {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            self.holding = false;
        }
    }

    fn move_by(&mut self, dx: i32, dy: i32) -> Result<(), String> {
        // Absolute moves, so pointer acceleration doesn't scale the distance.
        let p = cursor().ok_or("GetCursorPos failed")?;
        let v = virtual_screen();
        let (w, h) = ((v.right - v.left).max(1), (v.bottom - v.top).max(1));
        let x = (p.x + dx).clamp(v.left, v.right - 1);
        let y = (p.y + dy).clamp(v.top, v.bottom - 1);
        let nx = ((x - v.left) as i64 * 65535 / (w - 1).max(1) as i64) as i32;
        let ny = ((y - v.top) as i64 * 65535 / (h - 1).max(1) as i64) as i32;
        send_mouse(
            nx,
            ny,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    }

    fn nudge(&mut self) -> Result<(), String> {
        send_mouse(0, 0, MOUSEEVENTF_MOVE)
    }

    fn warp(&mut self, p: Point) -> Result<(), String> {
        unsafe { SetCursorPos(p.x.round() as i32, p.y.round() as i32) }.map_err(|e| e.to_string())
    }

    fn pointer(&self) -> Option<Point> {
        cursor().map(|p| Point::new(p.x as f64, p.y as f64))
    }

    fn screen_at(&self, p: Option<Point>) -> Option<Rect> {
        let p = p.or_else(|| self.pointer())?;
        unsafe {
            let m = MonitorFromPoint(
                POINT {
                    x: p.x as i32,
                    y: p.y as i32,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(m, &mut info).as_bool() {
                return None;
            }
            let r = info.rcMonitor;
            Some(Rect {
                x: r.left as f64,
                y: r.top as f64,
                w: (r.right - r.left) as f64,
                h: (r.bottom - r.top) as f64,
            })
        }
    }

    fn idle_time(&self) -> Option<Duration> {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return None;
        }
        let now = unsafe { GetTickCount() };
        Some(Duration::from_millis(now.wrapping_sub(info.dwTime) as u64))
    }

    fn move_permission(&self) -> Permission {
        Permission::Granted
    }

    fn battery(&self) -> Option<Battery> {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
        if s.BatteryFlag & 128 != 0 {
            return None; // no battery
        }
        Some(Battery {
            on_battery: s.ACLineStatus == 0,
            percent: (s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent),
        })
    }
}

impl Drop for WinPlatform {
    fn drop(&mut self) {
        self.release_awake();
    }
}

/// Windows needs no permission to move the pointer.
pub fn open_permission_settings() {}

pub fn lid_closed() -> bool {
    false
}

/// Nothing extra to set up on the main thread.
pub fn watch_main_thread(_tx: Sender<Event>) {}

// --------------------------------------------------------------- events

static EVENTS: OnceLock<Mutex<Sender<Event>>> = OnceLock::new();

fn emit(e: SystemEvent) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.lock().unwrap().send(Event::new(e));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_POWERBROADCAST => {
            match wparam.0 as u32 {
                PBT_APMSUSPEND => {
                    log::info!("suspend");
                    if let Some(tx) = EVENTS.get() {
                        let tx = tx.lock().unwrap().clone();
                        send_and_wait(&tx, SystemEvent::WillSleep, Duration::from_secs(2));
                    }
                }
                PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => emit(SystemEvent::DidWake),
                PBT_POWERSETTINGCHANGE => {
                    let s = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                    let value = if s.DataLength >= 4 {
                        unsafe { std::ptr::read_unaligned(s.Data.as_ptr() as *const u32) }
                    } else {
                        u32::MAX
                    };
                    if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                        match value {
                            0 => {
                                // On Modern Standby this is the last thing before standby: stop first.
                                if let Some(tx) = EVENTS.get() {
                                    let tx = tx.lock().unwrap().clone();
                                    send_and_wait(
                                        &tx,
                                        SystemEvent::DisplayOff,
                                        Duration::from_secs(1),
                                    );
                                }
                            }
                            1 => emit(SystemEvent::DisplayOn),
                            _ => {} // dimmed: not a request
                        }
                    } else if s.PowerSetting == GUID_LIDSWITCH_STATE_CHANGE {
                        match value {
                            0 => {
                                if let Some(tx) = EVENTS.get() {
                                    let tx = tx.lock().unwrap().clone();
                                    send_and_wait(
                                        &tx,
                                        SystemEvent::LidClosed,
                                        Duration::from_secs(1),
                                    );
                                }
                            }
                            1 => emit(SystemEvent::LidOpened),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => emit(SystemEvent::Locked),
                WTS_SESSION_UNLOCK => emit(SystemEvent::Unlocked),
                _ => {}
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Starts a thread with a hidden window that receives power and session messages.
pub fn watch(tx: Sender<Event>) -> Result<(), String> {
    let _ = EVENTS.set(Mutex::new(tx));
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("power-events".into())
        .spawn(move || unsafe {
            let instance = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };
            let class = w!("FidgetPowerEvents");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&wc);
            // A real (never shown) top-level window: message-only windows miss broadcasts.
            let hwnd = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Fidget"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };
            let recipient = HANDLE(hwnd.0);
            let _ = RegisterPowerSettingNotification(
                recipient,
                &GUID_CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            let _ = RegisterPowerSettingNotification(
                recipient,
                &GUID_LIDSWITCH_STATE_CHANGE,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            let _ = RegisterSuspendResumeNotification(recipient, DEVICE_NOTIFY_WINDOW_HANDLE);
            let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
            let _ = ready_tx.send(Ok(()));
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .map_err(|e| e.to_string())?;
    ready_rx.recv().map_err(|e| e.to_string())?
}
