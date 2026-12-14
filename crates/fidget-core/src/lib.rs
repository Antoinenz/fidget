//! Fidget's logic: settings, session lengths, the session state machine and
//! pointer movement. Nothing in here talks to the operating system.

pub mod duration;
pub mod engine;
pub mod idle;
pub mod movement;
pub mod rng;
pub mod settings;

pub use duration::SessionLength;
pub use engine::{Action, Command, Context, Engine, Input, Status, StopReason, SystemEvent};
pub use movement::{Point, Rect, Step};
pub use rng::Rng;
pub use settings::{Mode, Settings};
