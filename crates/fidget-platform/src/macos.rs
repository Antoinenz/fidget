//! macOS: IOKit power assertions and sleep messages, Core Graphics events,
//! NSWorkspace and distributed notifications for display and lock state.

use std::ffi::c_void;
use std::ptr;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::runloop::{
    CFRunLoop, CFRunLoopSource, CFRunLoopSourceRef, kCFRunLoopDefaultMode,
};
use core_foundation::string::{CFString, CFStringRef};

use crate::{Battery, Event, Permission, Platform, Point, Rect, SystemEvent, send_and_wait};

// ------------------------------------------------------------------ FFI

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;
type IOPMAssertionID = u32;
type IOReturn = i32;
type IoObject = u32;
type IONotificationPortRef = *mut c_void;
type IOServiceInterestCallback = extern "C" fn(
    refcon: *mut c_void,
    service: IoObject,
    message_type: u32,
    message_argument: *mut c_void,
);

const K_CG_EVENT_SOURCE_STATE_HID_SYSTEM: i32 = 1;
const K_CG_ANY_INPUT_EVENT_TYPE: u32 = !0;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_MOUSE_EVENT_DELTA_X: u32 = 4;
const K_CG_MOUSE_EVENT_DELTA_Y: u32 = 5;
const K_IOPM_ASSERTION_LEVEL_ON: u32 = 255;
const K_IOPM_USER_ACTIVE_LOCAL: u32 = 0;

const K_IO_MESSAGE_CAN_SYSTEM_SLEEP: u32 = 0xe000_0270;
const K_IO_MESSAGE_SYSTEM_WILL_SLEEP: u32 = 0xe000_0280;
const K_IO_MESSAGE_SYSTEM_HAS_POWERED_ON: u32 = 0xe000_0300;
const K_IOPM_MESSAGE_CLAMSHELL_STATE_CHANGE: u32 = 0xe003_4100;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventSourceCreate(state: i32) -> CGEventSourceRef;
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        kind: u32,
        location: CGPoint,
        button: u32,
    ) -> CGEventRef;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64;
    fn CGWarpMouseCursorPosition(p: CGPoint) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: u8) -> i32;
    fn CGGetDisplaysWithPoint(p: CGPoint, max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        kind: CFStringRef,
        level: u32,
        name: CFStringRef,
        id: *mut IOPMAssertionID,
    ) -> IOReturn;
    fn IOPMAssertionRelease(id: IOPMAssertionID) -> IOReturn;
    fn IOPMAssertionDeclareUserActivity(
        name: CFStringRef,
        kind: u32,
        id: *mut IOPMAssertionID,
    ) -> IOReturn;
    fn IORegisterForSystemPower(
        refcon: *mut c_void,
        port: *mut IONotificationPortRef,
        callback: IOServiceInterestCallback,
        notifier: *mut IoObject,
    ) -> IoObject;
    fn IOAllowPowerChange(kernel_port: IoObject, notification_id: isize) -> IOReturn;
    fn IONotificationPortGetRunLoopSource(port: IONotificationPortRef) -> CFRunLoopSourceRef;
    fn IONotificationPortCreate(main_port: u32) -> IONotificationPortRef;
    fn IOServiceMatching(name: *const i8) -> CFDictionaryRef;
    fn IOServiceGetMatchingService(main_port: u32, matching: CFDictionaryRef) -> IoObject;
    fn IOServiceAddInterestNotification(
        port: IONotificationPortRef,
        service: IoObject,
        interest: *const i8,
        callback: IOServiceInterestCallback,
        refcon: *mut c_void,
        notification: *mut IoObject,
    ) -> IOReturn;
    fn IORegistryEntryCreateCFProperty(
        entry: IoObject,
        key: CFStringRef,
        allocator: *const c_void,
        options: u32,
    ) -> CFTypeRef;
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSCopyPowerSourcesList(blob: CFTypeRef) -> CFArrayRef;
    fn IOPSGetPowerSourceDescription(blob: CFTypeRef, ps: CFTypeRef) -> CFDictionaryRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

// ------------------------------------------------------------- platform

pub struct MacPlatform {
    assertions: Vec<IOPMAssertionID>,
    activity: IOPMAssertionID,
    source: usize,
}

// The raw pointers are Core Foundation objects that are safe to use from any thread.
unsafe impl Send for MacPlatform {}

pub fn native() -> Box<dyn Platform> {
    let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_HID_SYSTEM) } as usize;
    Box::new(MacPlatform {
        assertions: Vec::new(),
        activity: 0,
        source,
    })
}

fn assert(kind: &str, name: &str) -> Result<IOPMAssertionID, String> {
    let kind = CFString::new(kind);
    let name = CFString::new(name);
    let mut id = 0;
    let r = unsafe {
        IOPMAssertionCreateWithName(
            kind.as_concrete_TypeRef(),
            K_IOPM_ASSERTION_LEVEL_ON,
            name.as_concrete_TypeRef(),
            &mut id,
        )
    };
    if r == 0 {
        Ok(id)
    } else {
        Err(format!("IOPMAssertionCreateWithName failed: {r:#x}"))
    }
}

fn cursor() -> CGPoint {
    unsafe {
        let ev = CGEventCreate(ptr::null_mut());
        if ev.is_null() {
            return CGPoint::default();
        }
        let p = CGEventGetLocation(ev);
        CFRelease(ev as CFTypeRef);
        p
    }
}

fn to_rect(r: CGRect) -> Rect {
    Rect {
        x: r.origin.x,
        y: r.origin.y,
        w: r.size.width,
        h: r.size.height,
    }
}

/// The union of all displays, to keep moves on screen.
fn desktop_bounds() -> Option<Rect> {
    let mut ids = [0u32; 16];
    let mut n = 0u32;
    if unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 || n == 0 {
        return None;
    }
    let rects: Vec<Rect> = ids[..n as usize]
        .iter()
        .map(|id| to_rect(unsafe { CGDisplayBounds(*id) }))
        .collect();
    let x0 = rects.iter().map(|r| r.x).fold(f64::MAX, f64::min);
    let y0 = rects.iter().map(|r| r.y).fold(f64::MAX, f64::min);
    let x1 = rects.iter().map(|r| r.x + r.w).fold(f64::MIN, f64::max);
    let y1 = rects.iter().map(|r| r.y + r.h).fold(f64::MIN, f64::max);
    Some(Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

impl MacPlatform {
    fn post_move(&mut self, to: CGPoint, dx: i32, dy: i32) -> Result<(), String> {
        unsafe {
            let ev = CGEventCreateMouseEvent(
                self.source as CGEventSourceRef,
                K_CG_EVENT_MOUSE_MOVED,
                to,
                0,
            );
            if ev.is_null() {
                return Err("CGEventCreateMouseEvent failed".into());
            }
            CGEventSetIntegerValueField(ev, K_CG_MOUSE_EVENT_DELTA_X, dx.into());
            CGEventSetIntegerValueField(ev, K_CG_MOUSE_EVENT_DELTA_Y, dy.into());
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev as CFTypeRef);
        }
        Ok(())
    }
}

impl Platform for MacPlatform {
    fn hold_awake(&mut self, display: bool) -> Result<(), String> {
        self.release_awake();
        self.assertions.push(assert(
            "PreventUserIdleSystemSleep",
            "Fidget is keeping the computer awake",
        )?);
        if display {
            self.assertions.push(assert(
                "PreventUserIdleDisplaySleep",
                "Fidget is keeping the display on",
            )?);
        }
        Ok(())
    }

    fn release_awake(&mut self) {
        for id in self.assertions.drain(..) {
            unsafe { IOPMAssertionRelease(id) };
        }
    }

    fn declare_activity(&mut self) {
        let name = CFString::new("Fidget");
        let mut id = self.activity;
        let r = unsafe {
            IOPMAssertionDeclareUserActivity(
                name.as_concrete_TypeRef(),
                K_IOPM_USER_ACTIVE_LOCAL,
                &mut id,
            )
        };
        if r == 0 {
            self.activity = id;
        } else {
            log::warn!("IOPMAssertionDeclareUserActivity failed: {r:#x}");
        }
    }

    fn move_by(&mut self, dx: i32, dy: i32) -> Result<(), String> {
        let p = cursor();
        let mut to = CGPoint {
            x: p.x + dx as f64,
            y: p.y + dy as f64,
        };
        if let Some(b) = desktop_bounds() {
            let c = b.clamp(Point::new(to.x, to.y));
            to = CGPoint { x: c.x, y: c.y };
        }
        self.post_move(to, dx, dy)
    }

    fn nudge(&mut self) -> Result<(), String> {
        let p = cursor();
        self.post_move(p, 0, 0)
    }

    fn warp(&mut self, p: Point) -> Result<(), String> {
        unsafe {
            CGWarpMouseCursorPosition(CGPoint { x: p.x, y: p.y });
            CGAssociateMouseAndMouseCursorPosition(1);
        }
        Ok(())
    }

    fn pointer(&self) -> Option<Point> {
        let p = cursor();
        Some(Point::new(p.x, p.y))
    }

    fn screen_at(&self, p: Option<Point>) -> Option<Rect> {
        let p = p.or_else(|| self.pointer())?;
        let mut id = 0u32;
        let mut n = 0u32;
        let ok =
            unsafe { CGGetDisplaysWithPoint(CGPoint { x: p.x, y: p.y }, 1, &mut id, &mut n) } == 0;
        let id = if ok && n > 0 {
            id
        } else {
            unsafe { CGMainDisplayID() }
        };
        Some(to_rect(unsafe { CGDisplayBounds(id) }))
    }

    fn idle_time(&self) -> Option<Duration> {
        let s = unsafe {
            CGEventSourceSecondsSinceLastEventType(
                K_CG_EVENT_SOURCE_STATE_HID_SYSTEM,
                K_CG_ANY_INPUT_EVENT_TYPE,
            )
        };
        (s.is_finite() && s >= 0.0).then(|| Duration::from_secs_f64(s))
    }

    fn move_permission(&self) -> Permission {
        if unsafe { AXIsProcessTrusted() } != 0 {
            Permission::Granted
        } else {
            Permission::Needed("Fidget needs Accessibility access to move the mouse.".into())
        }
    }

    fn request_move_permission(&mut self) {
        if unsafe { AXIsProcessTrusted() } == 0 {
            clear_stale_permission();
        }
        unsafe {
            let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
            let opts = CFDictionary::from_CFType_pairs(&[(
                key.as_CFType(),
                CFBoolean::true_value().as_CFType(),
            )]);
            AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef());
        }
        open_permission_settings();
    }

    fn battery(&self) -> Option<Battery> {
        battery()
    }

    fn supports_nudge(&self) -> bool {
        true
    }
}

impl Drop for MacPlatform {
    fn drop(&mut self) {
        self.release_awake();
        if self.source != 0 {
            unsafe { CFRelease(self.source as CFTypeRef) };
        }
    }
}

/// Opens Privacy & Security > Accessibility.
/// An Accessibility entry made for an earlier build stays switched on in
/// System Settings but no longer matches this one, and switching it off and
/// on again keeps the old match. Removing it lets the prompt that follows
/// make a fresh entry for this build. Only done for the installed app, and
/// only when the permission isn't working anyway.
fn clear_stale_permission() {
    let in_bundle =
        std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"));
    if !in_bundle {
        return;
    }
    match std::process::Command::new("/usr/bin/tccutil")
        .args(["reset", "Accessibility", "com.antoinenz.fidget"])
        .output()
    {
        Ok(out) if out.status.success() => log::info!("cleared the old Accessibility entry"),
        Ok(out) => log::warn!(
            "tccutil reset failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => log::warn!("tccutil reset failed: {e}"),
    }
}

pub fn open_permission_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

fn dict_get(d: &CFDictionary<CFType, CFType>, key: &str) -> Option<CFType> {
    let k = CFString::new(key);
    d.find(k.as_CFType()).map(|v| v.clone())
}

fn battery() -> Option<Battery> {
    unsafe {
        let blob = IOPSCopyPowerSourcesInfo();
        if blob.is_null() {
            return None;
        }
        let blob = CFType::wrap_under_create_rule(blob);
        let list = IOPSCopyPowerSourcesList(blob.as_CFTypeRef());
        if list.is_null() {
            return None;
        }
        let list: CFArray<CFType> = CFArray::wrap_under_create_rule(list);
        for ps in list.iter() {
            let desc = IOPSGetPowerSourceDescription(blob.as_CFTypeRef(), ps.as_CFTypeRef());
            if desc.is_null() {
                continue;
            }
            let desc: CFDictionary<CFType, CFType> = CFDictionary::wrap_under_get_rule(desc);
            let kind = dict_get(&desc, "Type")
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string());
            if kind.as_deref() != Some("InternalBattery") {
                continue;
            }
            let num = |k: &str| {
                dict_get(&desc, k)
                    .and_then(|v| v.downcast::<CFNumber>())
                    .and_then(|n| n.to_i64())
            };
            let state = dict_get(&desc, "Power Source State")
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string());
            let percent = match (num("Current Capacity"), num("Max Capacity")) {
                (Some(c), Some(m)) if m > 0 => Some(((c * 100) / m).clamp(0, 100) as u8),
                _ => None,
            };
            return Some(Battery {
                on_battery: state.as_deref() == Some("Battery Power"),
                percent,
            });
        }
        None
    }
}

// --------------------------------------------------------------- events

struct Watch {
    tx: Sender<Event>,
    root_port: IoObject,
}

static WATCH: OnceLock<Mutex<Watch>> = OnceLock::new();

extern "C" fn power_callback(
    _refcon: *mut c_void,
    _service: IoObject,
    message: u32,
    arg: *mut c_void,
) {
    let Some(w) = WATCH.get() else { return };
    let (tx, port) = {
        let w = w.lock().unwrap();
        (w.tx.clone(), w.root_port)
    };
    match message {
        K_IO_MESSAGE_CAN_SYSTEM_SLEEP => {
            // Idle sleep. While a session is on, the assertion stops it before
            // it gets here; with Fidget off it's none of our business.
            unsafe { IOAllowPowerChange(port, arg as isize) };
        }
        K_IO_MESSAGE_SYSTEM_WILL_SLEEP => {
            // Any sleep that reaches this point is happening. Stop first.
            log::info!("system will sleep");
            send_and_wait(&tx, SystemEvent::WillSleep, Duration::from_secs(2));
            unsafe { IOAllowPowerChange(port, arg as isize) };
        }
        K_IO_MESSAGE_SYSTEM_HAS_POWERED_ON => {
            log::info!("system powered on");
        }
        _ => {}
    }
}

extern "C" fn root_domain_callback(
    _refcon: *mut c_void,
    _service: IoObject,
    message: u32,
    arg: *mut c_void,
) {
    if message != K_IOPM_MESSAGE_CLAMSHELL_STATE_CHANGE {
        return;
    }
    let Some(w) = WATCH.get() else { return };
    let tx = w.lock().unwrap().tx.clone();
    let closed = (arg as usize) & 1 != 0;
    log::info!("lid {}", if closed { "closed" } else { "opened" });
    let e = if closed {
        SystemEvent::LidClosed
    } else {
        SystemEvent::LidOpened
    };
    if closed {
        send_and_wait(&tx, e, Duration::from_secs(1));
    } else {
        let _ = tx.send(Event::new(e));
    }
}

/// Whether the lid is closed right now.
pub fn lid_closed() -> bool {
    unsafe {
        let root = IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
        if root == 0 {
            return false;
        }
        let key = CFString::new("AppleClamshellState");
        let v = IORegistryEntryCreateCFProperty(root, key.as_concrete_TypeRef(), ptr::null(), 0);
        if v.is_null() {
            return false;
        }
        let v = CFType::wrap_under_create_rule(v);
        v.downcast::<CFBoolean>().map(bool::from).unwrap_or(false)
    }
}

/// Starts the IOKit watcher thread (sleep and lid). Call once.
pub fn watch(tx: Sender<Event>) -> Result<(), String> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("power-events".into())
        .spawn(move || unsafe {
            let mut port: IONotificationPortRef = ptr::null_mut();
            let mut notifier: IoObject = 0;
            let root_port =
                IORegisterForSystemPower(ptr::null_mut(), &mut port, power_callback, &mut notifier);
            if root_port == 0 {
                let _ = ready_tx.send(Err("IORegisterForSystemPower failed".to_string()));
                return;
            }
            let _ = WATCH.set(Mutex::new(Watch { tx, root_port }));
            let rl = CFRunLoop::get_current();
            let src =
                CFRunLoopSource::wrap_under_get_rule(IONotificationPortGetRunLoopSource(port));
            rl.add_source(&src, kCFRunLoopDefaultMode);

            // Lid changes come from the root power domain.
            let lid_port = IONotificationPortCreate(0);
            let root =
                IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
            if root != 0 && !lid_port.is_null() {
                let mut n: IoObject = 0;
                IOServiceAddInterestNotification(
                    lid_port,
                    root,
                    c"IOGeneralInterest".as_ptr(),
                    root_domain_callback,
                    ptr::null_mut(),
                    &mut n,
                );
                let src = CFRunLoopSource::wrap_under_get_rule(IONotificationPortGetRunLoopSource(
                    lid_port,
                ));
                rl.add_source(&src, kCFRunLoopDefaultMode);
            }
            let _ = ready_tx.send(Ok(()));
            CFRunLoop::run_current();
        })
        .map_err(|e| e.to_string())?;
    ready_rx.recv().map_err(|e| e.to_string())?
}

/// Display sleep/wake, full wake, and screen lock. These notifications are
/// posted on the main thread, so call this from the main thread once the
/// app's run loop is set up.
pub fn watch_main_thread(tx: Sender<Event>) {
    use block2::RcBlock;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let watch = |name: &str, e: SystemEvent| {
        let tx = tx.clone();
        let name = NSString::from_str(name);
        let block = RcBlock::new(move |_n: std::ptr::NonNull<NSNotification>| {
            log::info!("{e:?}");
            let _ = tx.send(Event::new(e));
        });
        let obs = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
        };
        std::mem::forget(obs);
    };
    watch(
        "NSWorkspaceScreensDidSleepNotification",
        SystemEvent::DisplayOff,
    );
    watch(
        "NSWorkspaceScreensDidWakeNotification",
        SystemEvent::DisplayOn,
    );
    watch("NSWorkspaceDidWakeNotification", SystemEvent::DidWake);

    let dist = NSDistributedNotificationCenter::defaultCenter();
    let watch = |name: &str, e: SystemEvent| {
        let tx = tx.clone();
        let name = NSString::from_str(name);
        let block = RcBlock::new(move |_n: std::ptr::NonNull<NSNotification>| {
            log::info!("{e:?}");
            let _ = tx.send(Event::new(e));
        });
        let obs = unsafe {
            dist.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
        };
        std::mem::forget(obs);
    };
    watch("com.apple.screenIsLocked", SystemEvent::Locked);
    watch("com.apple.screenIsUnlocked", SystemEvent::Unlocked);
}
