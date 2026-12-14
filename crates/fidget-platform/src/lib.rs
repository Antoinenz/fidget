//! The operating system side of Fidget: keep-awake requests, pointer moves,
//! idle time, screens, battery, and the sleep, display, lid and lock events
//! the session state machine needs. See docs/plan/platforms.md and sleep.md.

use std::sync::mpsc::{Sender, SyncSender};
use std::time::Duration;

pub use fidget_core::{Point, Rect, SystemEvent};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;

/// Whether Fidget may move the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Permission {
    Granted,
    /// The user can grant it; the text says how.
    Needed(String),
    /// Not possible here; the text says why.
    Unavailable(String),
}

impl Permission {
    pub fn granted(&self) -> bool {
        matches!(self, Permission::Granted)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub on_battery: bool,
    pub percent: Option<u8>,
}

/// A system event. Sleep events carry `ack`: the watcher waits (briefly) for
/// the engine to confirm it has stopped before letting the system sleep.
#[derive(Debug)]
pub struct Event {
    pub event: SystemEvent,
    pub ack: Option<SyncSender<()>>,
}

impl Event {
    pub fn new(event: SystemEvent) -> Self {
        Event { event, ack: None }
    }
}

/// Sends `event` and waits up to `wait` for the engine to handle it.
pub(crate) fn send_and_wait(tx: &Sender<Event>, event: SystemEvent, wait: Duration) {
    let (ack_tx, ack_rx) = std::sync::mpsc::sync_channel(1);
    if tx
        .send(Event {
            event,
            ack: Some(ack_tx),
        })
        .is_ok()
    {
        let _ = ack_rx.recv_timeout(wait);
    }
}

/// What every platform provides. One instance lives on the engine thread.
pub trait Platform: Send {
    /// Asks the system not to idle-sleep, and to keep the display on if `display`.
    fn hold_awake(&mut self, display: bool) -> Result<(), String>;
    fn release_awake(&mut self);
    /// Tells the system the user is active (macOS only).
    fn declare_activity(&mut self) {}
    /// Moves the pointer by a relative amount, as a real mouse event.
    fn move_by(&mut self, dx: i32, dy: i32) -> Result<(), String>;
    /// A move of 0 px: resets the idle timer without moving the pointer, where supported.
    fn nudge(&mut self) -> Result<(), String>;
    /// Puts the pointer at `p` without generating input.
    fn warp(&mut self, p: Point) -> Result<(), String>;
    /// The pointer position in global screen coordinates, if the system tells us.
    fn pointer(&self) -> Option<Point>;
    /// The screen containing `p` (or the main screen).
    fn screen_at(&self, p: Option<Point>) -> Option<Rect>;
    /// Time since the last input of any kind, Fidget's own included.
    fn idle_time(&self) -> Option<Duration>;
    fn move_permission(&self) -> Permission;
    /// Shows the system prompt or settings page for the move permission.
    fn request_move_permission(&mut self) {}
    fn battery(&self) -> Option<Battery>;
    /// Whether a zero-pixel move resets the idle timer here.
    fn supports_nudge(&self) -> bool {
        true
    }
}

/// Bounds for a screen when the system gives none (tests, odd setups).
pub fn fallback_screen() -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        w: 1280.0,
        h: 800.0,
    }
}
