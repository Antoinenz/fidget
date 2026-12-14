//! The engine thread: owns the session state machine and the platform, turns
//! the engine's actions into OS calls, and moves the pointer on a helper thread.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use fidget_core::{
    Action, Command, Context, Engine, Input, Rng, Settings, Status, Step, StopReason, SystemEvent,
};
use fidget_platform::{Event, Permission, Platform};

/// Messages to the engine thread.
pub enum Msg {
    Platform(Event),
    Command(Command),
    Settings(Box<Settings>),
    Status(Sender<Status>),
    Permission(Sender<Permission>),
    AskPermission,
}

type Shared = Arc<Mutex<Box<dyn Platform>>>;

pub struct Callbacks {
    pub status: Box<dyn Fn(Status) + Send>,
    pub notify: Box<dyn Fn(StopReason) + Send>,
}

/// Starts the engine thread and the platform watchers. Returns the sender for
/// messages and the sender for platform events (for main-thread watchers).
pub fn start(settings: Settings, cb: Callbacks) -> (Sender<Msg>, Sender<Event>) {
    let (tx, rx) = mpsc::channel::<Msg>();
    let (ev_tx, ev_rx) = mpsc::channel::<Event>();
    {
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("events".into())
            .spawn(move || {
                for e in ev_rx {
                    if tx.send(Msg::Platform(e)).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn event forwarder");
    }
    if let Err(e) = fidget_platform::watch(ev_tx.clone()) {
        log::error!("power events unavailable: {e}");
    }
    std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || run(settings, rx, cb))
        .expect("spawn engine");
    (tx, ev_tx)
}

fn context(p: &Shared) -> Context {
    let p = p.lock().unwrap();
    let pointer = p.pointer();
    Context {
        now: Instant::now(),
        wall: Local::now(),
        system_idle: p.idle_time(),
        pointer,
        screen: p.screen_at(pointer),
    }
}

fn run(settings: Settings, rx: Receiver<Msg>, cb: Callbacks) {
    let platform: Shared = Arc::new(Mutex::new(fidget_platform::native()));
    let generation = Arc::new(AtomicU64::new(0));
    let mover = start_mover(platform.clone(), generation.clone());
    let mut engine = Engine::new(settings, Rng::from_entropy());
    let mut last_status: Option<Status> = None;
    let mut next_battery = Instant::now();
    let mut next_permission = Instant::now();
    let mut can_move: Option<bool> = None;

    let feed = |engine: &mut Engine, input: Input| {
        let ctx = context(&platform);
        let actions = engine.handle(input, &ctx);
        perform(&platform, &mover, &generation, actions, &cb);
    };

    loop {
        // Battery and permission checks are cheap polls.
        let now = Instant::now();
        if now >= next_battery {
            next_battery = now + Duration::from_secs(60);
            let b = platform.lock().unwrap().battery();
            if let Some(b) = b {
                feed(
                    &mut engine,
                    Input::System(SystemEvent::Power {
                        on_battery: b.on_battery,
                        percent: b.percent,
                    }),
                );
            }
        }
        if now >= next_permission {
            let wants = engine.settings().mode.moves_pointer();
            let ok = platform.lock().unwrap().move_permission().granted();
            if can_move != Some(ok) {
                can_move = Some(ok);
                feed(&mut engine, Input::System(SystemEvent::MovePermission(ok)));
            }
            // Poll often only while waiting for the user to grant it.
            next_permission = now
                + if wants && !ok {
                    Duration::from_secs(2)
                } else {
                    Duration::from_secs(30)
                };
        }

        let ctx = context(&platform);
        let mut wake = engine
            .next_wakeup(&ctx)
            .unwrap_or(ctx.now + Duration::from_secs(60));
        let cap = if engine.is_on() { 20 } else { 60 };
        wake = wake
            .min(ctx.now + Duration::from_secs(cap))
            .min(next_battery)
            .min(next_permission);
        let timeout = wake.saturating_duration_since(Instant::now());

        match rx.recv_timeout(timeout) {
            Ok(Msg::Platform(ev)) => {
                if matches!(
                    ev.event,
                    SystemEvent::WillSleep | SystemEvent::DisplayOff | SystemEvent::LidClosed
                ) {
                    // Stop any move in flight before anything else.
                    generation.fetch_add(1, Ordering::SeqCst);
                }
                feed(&mut engine, Input::System(ev.event));
                if let Some(ack) = ev.ack {
                    let _ = ack.send(());
                }
            }
            Ok(Msg::Command(c)) => feed(&mut engine, Input::Command(c)),
            Ok(Msg::Settings(s)) => {
                next_permission = Instant::now();
                feed(&mut engine, Input::Settings(s));
            }
            Ok(Msg::Status(reply)) => {
                let _ = reply.send(engine.status(Local::now()));
            }
            Ok(Msg::Permission(reply)) => {
                let _ = reply.send(platform.lock().unwrap().move_permission());
            }
            Ok(Msg::AskPermission) => {
                platform.lock().unwrap().request_move_permission();
                next_permission = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => feed(&mut engine, Input::Tick),
            Err(RecvTimeoutError::Disconnected) => break,
        }

        let status = engine.status(Local::now());
        if last_status.as_ref() != Some(&status) {
            (cb.status)(status.clone());
            last_status = Some(status);
        }
    }
    platform.lock().unwrap().release_awake();
}

fn perform(
    p: &Shared,
    mover: &Sender<Vec<Step>>,
    generation: &AtomicU64,
    actions: Vec<Action>,
    cb: &Callbacks,
) {
    for a in actions {
        log::debug!("{a:?}");
        match a {
            Action::HoldAwake { display } => {
                if let Err(e) = p.lock().unwrap().hold_awake(display) {
                    log::error!("keep-awake request failed: {e}");
                }
            }
            Action::ReleaseAwake => {
                generation.fetch_add(1, Ordering::SeqCst);
                p.lock().unwrap().release_awake();
            }
            Action::DeclareActivity => p.lock().unwrap().declare_activity(),
            Action::Move(steps) => {
                let _ = mover.send(steps);
            }
            Action::Nudge => {
                let mut p = p.lock().unwrap();
                let r = if p.supports_nudge() {
                    p.nudge()
                } else {
                    drop(p);
                    let _ = mover.send(fidget_core::movement::classic(1, Default::default(), 0));
                    Ok(())
                };
                if let Err(e) = r {
                    log::warn!("nudge failed: {e}");
                }
            }
            Action::Warp(to) => {
                if let Err(e) = p.lock().unwrap().warp(to) {
                    log::warn!("couldn't put the pointer back: {e}");
                }
            }
            Action::Notify(reason) => {
                log::info!("{}", reason.sentence());
                (cb.notify)(reason);
            }
        }
    }
}

/// Plays movement steps with their delays. A move stops early if the session
/// stops (the generation changes) or if the pointer isn't where Fidget left
/// it, which means the user took the mouse.
fn start_mover(p: Shared, generation: Arc<AtomicU64>) -> Sender<Vec<Step>> {
    let (tx, rx) = mpsc::channel::<Vec<Step>>();
    std::thread::Builder::new()
        .name("mover".into())
        .spawn(move || {
            for steps in rx {
                let gen_at_start = generation.load(Ordering::SeqCst);
                let mut expected = p.lock().unwrap().pointer();
                // Where the pointer was before the last step. Some systems
                // report the position a step late, so that counts as ours too.
                let mut before = expected;
                for s in steps {
                    if !s.delay.is_zero() {
                        std::thread::sleep(s.delay);
                    }
                    if generation.load(Ordering::SeqCst) != gen_at_start {
                        break;
                    }
                    let mut pl = p.lock().unwrap();
                    let now = pl.pointer();
                    let base = match (expected, now) {
                        (Some(e), Some(n)) if e.dist(n) <= 3.0 => Some(n),
                        (Some(e), Some(n)) if before.is_some_and(|b| b.dist(n) <= 3.0) => Some(e),
                        (Some(e), Some(n)) => {
                            log::info!(
                                "stopped a move: pointer at ({:.0}, {:.0}), expected ({:.0}, {:.0})",
                                n.x, n.y, e.x, e.y
                            );
                            break;
                        }
                        (_, n) => n,
                    };
                    if let Err(e) = pl.move_by(s.dx, s.dy) {
                        log::warn!("move failed: {e}");
                        break;
                    }
                    before = base;
                    expected =
                        base.map(|b| fidget_core::Point::new(b.x + s.dx as f64, b.y + s.dy as f64));
                }
            }
        })
        .expect("spawn mover");
    tx
}
