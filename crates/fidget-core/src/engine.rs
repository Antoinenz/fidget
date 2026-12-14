//! The session state machine. It takes commands, system events and clock
//! ticks, and returns the actions the platform layer should carry out. It
//! makes no OS calls itself, so every rule in docs/plan/sleep.md is tested here.

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::duration::{SessionLength, format_remaining};
use crate::idle::IdleTracker;
use crate::movement::{self, Point, Rect, Step};
use crate::rng::Rng;
use crate::settings::{AfterWake, Mode, OnLock, Settings};

/// How often Virtual tells macOS the user is active.
const ACTIVITY_EVERY: Duration = Duration::from_secs(30);
/// The first move of a session comes once the user has been idle this long,
/// so turning Fidget on shows it working without a long wait.
const FIRST_MOVE_AFTER: Duration = Duration::from_secs(5);
/// After a wake, how long to wait after the user's first input before moving.
const AFTER_WAKE_GRACE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Turn on, for `length` or the default length.
    TurnOn(Option<SessionLength>),
    TurnOff,
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    /// Sleep is starting, and it isn't idle sleep.
    WillSleep,
    /// Full wake (not a dark wake).
    DidWake,
    DisplayOff,
    DisplayOn,
    LidClosed,
    LidOpened,
    Locked,
    Unlocked,
    Power {
        on_battery: bool,
        percent: Option<u8>,
    },
    /// Whether Fidget may move the pointer (macOS Accessibility, Wayland portal...).
    MovePermission(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Command(Command),
    System(SystemEvent),
    Settings(Box<Settings>),
    Tick,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    HoldAwake {
        display: bool,
    },
    ReleaseAwake,
    DeclareActivity,
    Move(Vec<Step>),
    /// A relative move of 0 px, which resets the idle timer without moving.
    Nudge,
    /// Put the pointer back where the session started.
    Warp(Point),
    /// Fidget turned itself off; say why.
    Notify(StopReason),
}

/// What the world looks like at the moment of an input.
#[derive(Clone, Copy, Debug)]
pub struct Context {
    pub now: Instant,
    pub wall: DateTime<Local>,
    pub system_idle: Option<Duration>,
    pub pointer: Option<Point>,
    pub screen: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    User,
    Timer,
    Battery,
    Slept,
    DisplayOff,
    LidClosed,
    Locked,
}

impl StopReason {
    pub fn sentence(self) -> &'static str {
        match self {
            StopReason::User => "Turned off",
            StopReason::Timer => "Turned off when the time ran out",
            StopReason::Battery => "Turned off because the battery is low",
            StopReason::Slept => "Turned off when the computer went to sleep",
            StopReason::DisplayOff => "Turned off when the display was turned off",
            StopReason::LidClosed => "Turned off when the lid closed",
            StopReason::Locked => "Turned off when the screen locked",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    Locked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Off,
    On,
    Paused(PauseReason),
    /// Off because of a sleep the user asked for; "turn back on after wake" may revive it.
    Suspended(StopReason),
}

/// What the menu, the tray icon and `fidget status` show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// "off", "on" or "paused".
    pub state: String,
    pub mode: Mode,
    pub ends_at: Option<DateTime<Local>>,
    pub reason: Option<StopReason>,
    /// The mode moves the pointer but Fidget isn't allowed to.
    pub needs_permission: bool,
    pub headline: String,
    pub detail: String,
}

impl Status {
    pub fn is_on(&self) -> bool {
        self.state != "off"
    }
}

pub struct Engine {
    settings: Settings,
    phase: Phase,
    ends_at: Option<DateTime<Local>>,
    last_stop: Option<StopReason>,
    holding: Option<bool>,
    next_move: Option<Instant>,
    /// The next move is the first of the session.
    first_move: bool,
    next_activity: Option<Instant>,
    idle: IdleTracker,
    rng: Rng,
    home: Option<Point>,
    moves: u32,
    display_off: bool,
    locked: bool,
    on_battery: bool,
    battery: Option<u8>,
    can_move: bool,
    woke_at: Option<Instant>,
    resume_at: Option<Instant>,
    no_input_until: Option<Instant>,
}

impl Engine {
    pub fn new(settings: Settings, rng: Rng) -> Self {
        Engine {
            settings,
            phase: Phase::Off,
            ends_at: None,
            last_stop: None,
            holding: None,
            next_move: None,
            first_move: false,
            next_activity: None,
            idle: IdleTracker::default(),
            rng,
            home: None,
            moves: 0,
            display_off: false,
            locked: false,
            on_battery: false,
            battery: None,
            can_move: true,
            woke_at: None,
            resume_at: None,
            no_input_until: None,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn is_on(&self) -> bool {
        matches!(self.phase, Phase::On | Phase::Paused(_))
    }

    pub fn handle(&mut self, input: Input, ctx: &Context) -> Vec<Action> {
        if let Some(idle) = ctx.system_idle {
            self.idle.observe(ctx.now, idle);
        }
        let mut out = Vec::new();
        match input {
            Input::Command(c) => self.command(c, ctx, &mut out),
            Input::System(e) => self.system(e, ctx, &mut out),
            Input::Settings(s) => self.apply_settings(*s, ctx, &mut out),
            Input::Tick => {}
        }
        self.tick(ctx, &mut out);
        out
    }

    /// When the engine next needs a `Tick`.
    pub fn next_wakeup(&self, ctx: &Context) -> Option<Instant> {
        let mut t: Option<Instant> = None;
        let mut take = |x: Option<Instant>| {
            if let Some(x) = x {
                t = Some(t.map_or(x, |t| t.min(x)));
            }
        };
        if self.phase == Phase::On {
            take(self.next_move);
            take(self.next_activity);
        }
        if self.is_on()
            && let Some(end) = self.ends_at
        {
            let left = (end - ctx.wall).to_std().unwrap_or(Duration::ZERO);
            take(Some(ctx.now + left));
        }
        take(self.resume_at);
        if self.waiting_for_user_after_wake() {
            // Check for the user's return once a second.
            take(Some(ctx.now + Duration::from_secs(1)));
        }
        t
    }

    // ------------------------------------------------------------ commands

    fn command(&mut self, c: Command, ctx: &Context, out: &mut Vec<Action>) {
        match c {
            Command::TurnOn(len) => {
                let len = len.unwrap_or(self.settings.default_duration);
                if self.is_on() {
                    self.ends_at = len.end_from(ctx.wall);
                } else {
                    self.start(len.end_from(ctx.wall), ctx, out);
                }
            }
            Command::TurnOff => self.stop(StopReason::User, ctx, out),
            Command::Toggle => {
                if self.is_on() {
                    self.stop(StopReason::User, ctx, out);
                } else {
                    let end = self.settings.default_duration.end_from(ctx.wall);
                    self.start(end, ctx, out);
                }
            }
        }
    }

    fn start(&mut self, ends_at: Option<DateTime<Local>>, ctx: &Context, out: &mut Vec<Action>) {
        self.phase = Phase::On;
        self.ends_at = ends_at;
        self.last_stop = None;
        self.home = ctx.pointer;
        self.moves = 0;
        self.woke_at = None;
        self.resume_at = None;
        self.schedule_first(ctx);
        self.hold(out);
    }

    fn stop(&mut self, reason: StopReason, ctx: &Context, out: &mut Vec<Action>) {
        if !self.is_on() {
            if reason == StopReason::User {
                // Cancels a pending "turn back on after wake".
                self.phase = Phase::Off;
                self.woke_at = None;
                self.resume_at = None;
            }
            return;
        }
        let was_moving = self.moving_mode();
        self.phase = match reason {
            StopReason::Slept | StopReason::DisplayOff | StopReason::LidClosed => {
                Phase::Suspended(reason)
            }
            _ => Phase::Off,
        };
        self.last_stop = Some(reason);
        self.next_move = None;
        self.next_activity = None;
        if self.holding.take().is_some() {
            out.push(Action::ReleaseAwake);
        }
        let sleeping = matches!(self.phase, Phase::Suspended(_));
        if reason == StopReason::User || reason == StopReason::Timer {
            self.warp_home(was_moving, ctx, out);
        }
        if !sleeping {
            self.ends_at = None;
        }
        if reason != StopReason::User {
            out.push(Action::Notify(reason));
        }
    }

    /// Puts the pointer back if Personified moved it and the user hasn't touched it since.
    fn warp_home(&mut self, was_moving: bool, _ctx: &Context, out: &mut Vec<Action>) {
        let p = &self.settings.personified;
        if was_moving
            && self.settings.mode == Mode::Personified
            && p.return_home
            && self.moves > 0
            && !self.idle.user_moved_since_injection()
            && let Some(home) = self.home
        {
            out.push(Action::Warp(home));
        }
    }

    // ------------------------------------------------------- system events

    fn system(&mut self, e: SystemEvent, ctx: &Context, out: &mut Vec<Action>) {
        match e {
            SystemEvent::WillSleep => {
                self.display_off = true;
                self.stop(StopReason::Slept, ctx, out);
            }
            SystemEvent::DidWake => {
                self.display_off = false;
                self.woke_at = Some(ctx.now);
                self.no_input_until = Some(ctx.now + AFTER_WAKE_GRACE);
            }
            SystemEvent::DisplayOff => {
                self.display_off = true;
                // Only a request if Fidget was asking for the display to stay on.
                if self.phase == Phase::On && self.holding == Some(true) {
                    self.stop(StopReason::DisplayOff, ctx, out);
                }
            }
            SystemEvent::DisplayOn => {
                self.display_off = false;
                if self.woke_at.is_none() && matches!(self.phase, Phase::Suspended(_)) {
                    self.woke_at = Some(ctx.now);
                }
            }
            SystemEvent::LidClosed => {
                if !self.settings.power.lid_closed_awake {
                    self.stop(StopReason::LidClosed, ctx, out);
                }
            }
            SystemEvent::LidOpened => {}
            SystemEvent::Locked => {
                self.locked = true;
                if !self.is_on() {
                    return;
                }
                match self.settings.power.on_lock {
                    OnLock::TurnOff => self.stop(StopReason::Locked, ctx, out),
                    OnLock::KeepGoing if !self.moving_mode() => {}
                    _ => {
                        self.phase = Phase::Paused(PauseReason::Locked);
                        self.next_move = None;
                        // Keep the system awake, let the locked display sleep.
                        self.set_hold(Some(false), out);
                    }
                }
            }
            SystemEvent::Unlocked => {
                self.locked = false;
                self.display_off = false;
                if self.phase == Phase::Paused(PauseReason::Locked) {
                    self.phase = Phase::On;
                    self.schedule_first(ctx);
                    self.hold(out);
                }
            }
            SystemEvent::Power {
                on_battery,
                percent,
            } => {
                self.on_battery = on_battery;
                self.battery = percent;
                self.check_battery(ctx, out);
            }
            SystemEvent::MovePermission(ok) => {
                if self.can_move != ok {
                    self.can_move = ok;
                    if self.phase == Phase::On {
                        self.schedule_first(ctx);
                        self.hold(out);
                    }
                }
            }
        }
    }

    fn check_battery(&mut self, ctx: &Context, out: &mut Vec<Action>) {
        let floor = self.settings.power.battery_floor;
        if floor > 0 && self.on_battery && self.battery.is_some_and(|p| p <= floor) {
            self.stop(StopReason::Battery, ctx, out);
        }
    }

    fn apply_settings(&mut self, s: Settings, ctx: &Context, out: &mut Vec<Action>) {
        let mode_changed = s.mode != self.settings.mode
            || s.classic != self.settings.classic
            || s.personified != self.settings.personified;
        self.settings = s.normalized();
        if self.phase == Phase::On {
            if mode_changed {
                self.moves = 0;
                self.schedule_first(ctx);
            }
            self.hold(out);
        }
        self.check_battery(ctx, out);
    }

    // ---------------------------------------------------------------- ticks

    fn tick(&mut self, ctx: &Context, out: &mut Vec<Action>) {
        // Session end.
        if self.is_on() && self.ends_at.is_some_and(|end| ctx.wall >= end) {
            self.stop(StopReason::Timer, ctx, out);
            return;
        }
        // Coming back after a wake, if the user asked for that.
        if let Phase::Suspended(_) = self.phase {
            if self.settings.power.after_wake == AfterWake::TurnBackOn {
                if let (Some(woke), Some(user)) = (self.woke_at, self.idle.user_last_active())
                    && user > woke
                    && self.resume_at.is_none()
                {
                    self.resume_at = Some(user + AFTER_WAKE_GRACE);
                }
                if self.resume_at.is_some_and(|t| ctx.now >= t) {
                    let end = self.ends_at.filter(|e| *e > ctx.wall);
                    let indefinite = self.ends_at.is_none();
                    self.resume_at = None;
                    if end.is_some() || indefinite {
                        self.start(end, ctx, out);
                    } else {
                        self.phase = Phase::Off;
                    }
                }
            }
            return;
        }
        if self.phase != Phase::On {
            return;
        }
        if self.next_activity.is_some_and(|t| ctx.now >= t) {
            out.push(Action::DeclareActivity);
            self.next_activity = Some(ctx.now + ACTIVITY_EVERY);
        }
        if self.next_move.is_some_and(|t| ctx.now >= t) {
            self.try_move(ctx, out);
        }
    }

    fn try_move(&mut self, ctx: &Context, out: &mut Vec<Action>) {
        let gap = if self.first_move {
            FIRST_MOVE_AFTER
        } else {
            self.gap()
        };
        // Never under the user's hand, never with the display off or right after a wake.
        let user_idle = self.idle.user_idle(ctx.now);
        let blocked_until = self.no_input_until.filter(|t| *t > ctx.now);
        if self.display_off || self.locked {
            self.next_move = Some(ctx.now + gap);
            return;
        }
        if let Some(t) = blocked_until {
            self.next_move = Some(t);
            return;
        }
        if user_idle < gap {
            let since = self.idle.user_last_active().unwrap_or(ctx.now);
            self.next_move = Some((since + gap).max(ctx.now + Duration::from_millis(500)));
            return;
        }
        let steps = match self.settings.mode {
            Mode::Classic if self.settings.classic.hide_movement => {
                out.push(Action::Nudge);
                Vec::new()
            }
            Mode::Classic => {
                let c = &self.settings.classic;
                movement::classic(c.distance, c.direction, self.moves)
            }
            Mode::Personified => {
                let (Some(pos), Some(screen)) = (ctx.pointer, ctx.screen) else {
                    // No pointer position (Wayland): fall back to a small classic move.
                    out.push(Action::Move(movement::classic(
                        3,
                        Default::default(),
                        self.moves,
                    )));
                    self.after_move(ctx.now, Duration::from_millis(20));
                    return;
                };
                let p = &self.settings.personified;
                let home = self.home.unwrap_or(pos);
                movement::personified(
                    pos,
                    home,
                    screen,
                    p.area,
                    p.return_home,
                    self.moves,
                    &mut self.rng,
                )
            }
            Mode::Virtual => return,
        };
        let took = movement::total_duration(&steps);
        if !steps.is_empty() {
            out.push(Action::Move(steps));
        }
        self.after_move(ctx.now, took);
    }

    fn after_move(&mut self, now: Instant, took: Duration) {
        self.moves += 1;
        self.first_move = false;
        self.idle.injected(now + took);
        self.next_move = Some(now + took + self.gap());
    }

    fn gap(&mut self) -> Duration {
        match self.settings.mode {
            Mode::Classic => movement::classic_gap(self.settings.classic.interval, &mut self.rng),
            Mode::Personified => movement::personified_gap(
                self.settings.personified.activity,
                Duration::from_secs(120),
                &mut self.rng,
            ),
            Mode::Virtual => ACTIVITY_EVERY,
        }
    }

    fn moving_mode(&self) -> bool {
        self.settings.mode.moves_pointer() && self.can_move
    }

    fn schedule_first(&mut self, ctx: &Context) {
        if self.moving_mode() {
            self.first_move = true;
            self.next_move = Some(ctx.now + FIRST_MOVE_AFTER);
            self.next_activity = None;
        } else {
            self.next_move = None;
            self.next_activity = Some(ctx.now);
        }
    }

    fn hold(&mut self, out: &mut Vec<Action>) {
        // Without permission to move, a moving mode works like Virtual.
        let display = self.settings.keeps_display_on();
        self.set_hold(Some(display), out);
    }

    fn set_hold(&mut self, want: Option<bool>, out: &mut Vec<Action>) {
        if self.holding == want {
            return;
        }
        match want {
            Some(display) => out.push(Action::HoldAwake { display }),
            None => out.push(Action::ReleaseAwake),
        }
        self.holding = want;
    }

    fn waiting_for_user_after_wake(&self) -> bool {
        matches!(self.phase, Phase::Suspended(_))
            && self.settings.power.after_wake == AfterWake::TurnBackOn
            && self.woke_at.is_some()
            && self.resume_at.is_none()
    }

    // --------------------------------------------------------------- status

    pub fn status(&self, wall: DateTime<Local>) -> Status {
        let mode = self.settings.mode;
        let needs_permission = mode.moves_pointer() && !self.can_move;
        let (state, headline) = match self.phase {
            Phase::On => ("on", format!("On: {}", mode.name())),
            Phase::Paused(PauseReason::Locked) => {
                ("paused", "Paused while the screen is locked".into())
            }
            Phase::Off | Phase::Suspended(_) => ("off", "Off".into()),
        };
        let detail = if self.is_on() {
            if needs_permission {
                format!("{} needs permission to move the pointer", mode.name())
            } else {
                match self.ends_at {
                    None => "Until you turn it off".into(),
                    Some(end) => {
                        let left = (end - wall).to_std().unwrap_or(Duration::ZERO);
                        format!(
                            "Turns off at {}, in {}",
                            end.format("%H:%M"),
                            format_remaining(left)
                        )
                    }
                }
            }
        } else {
            match self.last_stop {
                Some(r) if r != StopReason::User => r.sentence().into(),
                _ => String::new(),
            }
        };
        Status {
            state: state.into(),
            mode,
            ends_at: if self.is_on() { self.ends_at } else { None },
            reason: if self.is_on() { None } else { self.last_stop },
            needs_permission,
            headline,
            detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Mode;
    use chrono::TimeZone;

    struct Rig {
        e: Engine,
        t0: Instant,
        w0: DateTime<Local>,
        at: Duration,
        idle: Duration,
    }

    impl Rig {
        fn new(mode: Mode) -> Rig {
            let s = Settings {
                mode,
                ..Settings::default()
            };
            Rig {
                e: Engine::new(s, Rng::new(1)),
                t0: Instant::now(),
                w0: Local.with_ymd_and_hms(2026, 12, 14, 9, 0, 0).unwrap(),
                at: Duration::ZERO,
                idle: Duration::from_secs(600),
            }
        }
        fn ctx(&self) -> Context {
            Context {
                now: self.t0 + self.at,
                wall: self.w0 + chrono::Duration::from_std(self.at).unwrap(),
                system_idle: Some(self.idle),
                pointer: Some(Point::new(500.0, 400.0)),
                screen: Some(Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1440.0,
                    h: 900.0,
                }),
            }
        }
        fn send(&mut self, i: Input) -> Vec<Action> {
            let c = self.ctx();
            self.e.handle(i, &c)
        }
        fn cmd(&mut self, c: Command) -> Vec<Action> {
            self.send(Input::Command(c))
        }
        fn sys(&mut self, e: SystemEvent) -> Vec<Action> {
            self.send(Input::System(e))
        }
        /// Advances time; the user stays idle unless `user_input` is set.
        fn wait(&mut self, d: Duration) -> Vec<Action> {
            self.at += d;
            self.idle += d;
            self.send(Input::Tick)
        }
        fn user_input(&mut self) {
            self.idle = Duration::ZERO;
        }
        fn state(&self) -> String {
            let c = self.ctx();
            self.e.status(c.wall).state
        }
        /// Runs ticks for `d`, collecting actions; Fidget's own moves reset the idle time.
        fn run(&mut self, d: Duration) -> Vec<Action> {
            let mut all = Vec::new();
            let end = self.at + d;
            while self.at < end {
                let a = self.wait(Duration::from_secs(1));
                for x in &a {
                    if matches!(x, Action::Move(_) | Action::Nudge) {
                        self.idle = Duration::ZERO;
                    }
                }
                all.extend(a);
            }
            all
        }
    }

    fn moves(a: &[Action]) -> usize {
        a.iter()
            .filter(|x| matches!(x, Action::Move(_) | Action::Nudge))
            .count()
    }

    #[test]
    fn turn_on_holds_and_off_releases() {
        let mut r = Rig::new(Mode::Classic);
        let a = r.cmd(Command::TurnOn(None));
        assert!(a.contains(&Action::HoldAwake { display: true }));
        assert_eq!(r.state(), "on");
        let a = r.cmd(Command::TurnOff);
        assert!(a.contains(&Action::ReleaseAwake));
        assert!(!a.iter().any(|x| matches!(x, Action::Notify(_))));
        assert_eq!(r.state(), "off");
    }

    #[test]
    fn classic_moves_about_once_per_interval() {
        let mut r = Rig::new(Mode::Classic);
        r.cmd(Command::TurnOn(None));
        let a = r.run(Duration::from_secs(600));
        let n = moves(&a);
        assert!((8..=11).contains(&n), "{n} moves in 10 min");
    }

    #[test]
    fn never_moves_while_the_user_is_active() {
        let mut r = Rig::new(Mode::Classic);
        r.cmd(Command::TurnOn(None));
        let mut all = Vec::new();
        for _ in 0..300 {
            r.user_input();
            all.extend(r.wait(Duration::from_secs(1)));
        }
        assert_eq!(moves(&all), 0);
        // Once the user stops, moves come back.
        let a = r.run(Duration::from_secs(150));
        assert!(moves(&a) >= 1);
    }

    #[test]
    fn virtual_declares_activity_and_never_moves() {
        let mut r = Rig::new(Mode::Virtual);
        let a = r.cmd(Command::TurnOn(None));
        assert!(a.contains(&Action::HoldAwake { display: true }));
        assert!(a.contains(&Action::DeclareActivity));
        let a = r.run(Duration::from_secs(300));
        assert_eq!(moves(&a), 0);
        let n = a.iter().filter(|x| **x == Action::DeclareActivity).count();
        assert!((9..=11).contains(&n), "{n}");
    }

    #[test]
    fn virtual_can_let_the_display_sleep() {
        let mut r = Rig::new(Mode::Virtual);
        let mut s = r.e.settings().clone();
        s.virtual_mode.display_sleep = true;
        r.send(Input::Settings(Box::new(s)));
        let a = r.cmd(Command::TurnOn(None));
        assert!(a.contains(&Action::HoldAwake { display: false }));
        // The display going off is expected then, and not a reason to stop.
        r.sys(SystemEvent::DisplayOff);
        assert_eq!(r.state(), "on");
        // But a real sleep still is.
        let a = r.sys(SystemEvent::WillSleep);
        assert!(a.contains(&Action::ReleaseAwake));
        assert_eq!(r.state(), "off");
    }

    #[test]
    fn intentional_sleep_turns_off_and_stays_off() {
        let mut r = Rig::new(Mode::Classic);
        r.cmd(Command::TurnOn(None));
        let a = r.sys(SystemEvent::WillSleep);
        assert!(a.contains(&Action::ReleaseAwake));
        assert!(a.contains(&Action::Notify(StopReason::Slept)));
        r.sys(SystemEvent::DidWake);
        r.user_input();
        let a = r.run(Duration::from_secs(600));
        assert_eq!(moves(&a), 0);
        assert!(!a.iter().any(|x| matches!(x, Action::HoldAwake { .. })));
        assert_eq!(r.state(), "off");
        let c = r.ctx();
        assert_eq!(
            r.e.status(c.wall).detail,
            "Turned off when the computer went to sleep"
        );
    }

    #[test]
    fn display_off_by_hand_turns_off() {
        let mut r = Rig::new(Mode::Personified);
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::DisplayOff);
        assert_eq!(r.state(), "off");
        let a = r.run(Duration::from_secs(300));
        assert_eq!(moves(&a), 0);
    }

    #[test]
    fn lid_closed_turns_off_unless_allowed() {
        let mut r = Rig::new(Mode::Virtual);
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::LidClosed);
        assert_eq!(r.state(), "off");

        let mut r = Rig::new(Mode::Virtual);
        let mut s = r.e.settings().clone();
        s.power.lid_closed_awake = true;
        r.send(Input::Settings(Box::new(s)));
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::LidClosed);
        assert_eq!(r.state(), "on");
    }

    #[test]
    fn turn_back_on_waits_for_the_user() {
        let mut r = Rig::new(Mode::Classic);
        let mut s = r.e.settings().clone();
        s.power.after_wake = AfterWake::TurnBackOn;
        r.send(Input::Settings(Box::new(s)));
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::WillSleep);
        r.sys(SystemEvent::DidWake);
        // A dark wake with nobody there: stays off.
        r.run(Duration::from_secs(120));
        assert_eq!(r.state(), "off");
        // The user comes back; ten seconds later it's on again.
        r.user_input();
        r.wait(Duration::from_secs(1));
        assert_eq!(r.state(), "off");
        r.run(Duration::from_secs(12));
        assert_eq!(r.state(), "on");
    }

    #[test]
    fn user_turning_off_cancels_turn_back_on() {
        let mut r = Rig::new(Mode::Classic);
        let mut s = r.e.settings().clone();
        s.power.after_wake = AfterWake::TurnBackOn;
        r.send(Input::Settings(Box::new(s)));
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::WillSleep);
        r.cmd(Command::TurnOff);
        r.sys(SystemEvent::DidWake);
        r.user_input();
        r.run(Duration::from_secs(30));
        assert_eq!(r.state(), "off");
    }

    #[test]
    fn lock_pauses_and_unlock_resumes() {
        let mut r = Rig::new(Mode::Classic);
        r.cmd(Command::TurnOn(None));
        let a = r.sys(SystemEvent::Locked);
        assert!(a.contains(&Action::HoldAwake { display: false }));
        assert_eq!(r.state(), "paused");
        let a = r.run(Duration::from_secs(300));
        assert_eq!(moves(&a), 0);
        let a = r.sys(SystemEvent::Unlocked);
        assert!(a.contains(&Action::HoldAwake { display: true }));
        assert_eq!(r.state(), "on");
    }

    #[test]
    fn lock_can_turn_off() {
        let mut r = Rig::new(Mode::Classic);
        let mut s = r.e.settings().clone();
        s.power.on_lock = OnLock::TurnOff;
        r.send(Input::Settings(Box::new(s)));
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::Locked);
        assert_eq!(r.state(), "off");
    }

    #[test]
    fn low_battery_turns_off() {
        let mut r = Rig::new(Mode::Virtual);
        r.cmd(Command::TurnOn(None));
        r.sys(SystemEvent::Power {
            on_battery: false,
            percent: Some(10),
        });
        assert_eq!(r.state(), "on");
        r.sys(SystemEvent::Power {
            on_battery: true,
            percent: Some(30),
        });
        assert_eq!(r.state(), "on");
        let a = r.sys(SystemEvent::Power {
            on_battery: true,
            percent: Some(20),
        });
        assert!(a.contains(&Action::Notify(StopReason::Battery)));
        assert_eq!(r.state(), "off");
    }

    #[test]
    fn timer_ends_the_session() {
        let mut r = Rig::new(Mode::Virtual);
        r.cmd(Command::TurnOn(Some(SessionLength::For(
            Duration::from_secs(15 * 60),
        ))));
        let c = r.ctx();
        assert_eq!(r.e.status(c.wall).detail, "Turns off at 09:15, in 15 min");
        let next = r.e.next_wakeup(&r.ctx()).unwrap();
        assert!(next <= r.ctx().now + Duration::from_secs(15 * 60));
        let a = r.run(Duration::from_secs(15 * 60 + 1));
        assert!(a.contains(&Action::Notify(StopReason::Timer)));
        assert_eq!(r.state(), "off");
    }

    #[test]
    fn picking_a_length_while_on_changes_the_end() {
        let mut r = Rig::new(Mode::Virtual);
        r.cmd(Command::TurnOn(None));
        r.cmd(Command::TurnOn(Some(SessionLength::Until {
            hour: 17,
            minute: 30,
        })));
        let c = r.ctx();
        let st = r.e.status(c.wall);
        assert_eq!(st.state, "on");
        assert!(st.detail.starts_with("Turns off at 17:30"), "{}", st.detail);
    }

    #[test]
    fn no_permission_works_like_virtual() {
        let mut r = Rig::new(Mode::Classic);
        r.sys(SystemEvent::MovePermission(false));
        let a = r.cmd(Command::TurnOn(None));
        assert!(a.contains(&Action::DeclareActivity));
        let a = r.run(Duration::from_secs(300));
        assert_eq!(moves(&a), 0);
        let c = r.ctx();
        assert!(r.e.status(c.wall).needs_permission);
        // Permission granted: moves start.
        r.sys(SystemEvent::MovePermission(true));
        let a = r.run(Duration::from_secs(120));
        assert!(moves(&a) >= 1);
    }

    #[test]
    fn first_move_comes_soon_after_turning_on() {
        let mut r = Rig::new(Mode::Personified);
        r.cmd(Command::TurnOn(None));
        r.user_input();
        // The user clicked the menu just now, so nothing for the first few seconds.
        assert_eq!(moves(&r.run(Duration::from_secs(4))), 0);
        assert_eq!(moves(&r.run(Duration::from_secs(3))), 1);
        // After that, the usual gap (about 40 s on Medium) applies.
        assert_eq!(moves(&r.run(Duration::from_secs(2))), 0);
    }

    #[test]
    fn personified_returns_home_on_turn_off() {
        let mut r = Rig::new(Mode::Personified);
        r.cmd(Command::TurnOn(None));
        r.run(Duration::from_secs(400));
        let a = r.cmd(Command::TurnOff);
        assert!(a.contains(&Action::Warp(Point::new(500.0, 400.0))), "{a:?}");
    }

    #[test]
    fn hidden_movement_nudges() {
        let mut r = Rig::new(Mode::Classic);
        let mut s = r.e.settings().clone();
        s.classic.hide_movement = true;
        r.send(Input::Settings(Box::new(s)));
        r.cmd(Command::TurnOn(None));
        let a = r.run(Duration::from_secs(130));
        assert!(a.contains(&Action::Nudge));
        assert!(!a.iter().any(|x| matches!(x, Action::Move(_))));
    }
}
