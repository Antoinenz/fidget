//! Tells the user's input apart from Fidget's own.
//!
//! The system idle timer counts every input, including the moves Fidget
//! sends. Fidget notes when it last sent input. If the system idle time is
//! ever shorter than the time since then, something else made input: the user.

use std::time::{Duration, Instant};

/// Input this close to one of Fidget's own moves is taken to be that move.
const SLACK: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, Default)]
pub struct IdleTracker {
    last_injected: Option<Instant>,
    user_last_active: Option<Instant>,
}

impl IdleTracker {
    /// Fidget finished sending input at `at`.
    pub fn injected(&mut self, at: Instant) {
        self.last_injected = Some(at);
    }

    /// Feeds the system's idle time measured at `now`.
    pub fn observe(&mut self, now: Instant, system_idle: Duration) {
        let Some(input_at) = now.checked_sub(system_idle) else {
            return;
        };
        let by_user = match self.last_injected {
            None => true,
            Some(ours) => input_at > ours + SLACK || input_at + SLACK < ours,
        };
        if by_user && self.user_last_active.is_none_or(|prev| input_at > prev) {
            self.user_last_active = Some(input_at);
        }
    }

    /// How long the user has been idle, as far as Fidget can tell.
    pub fn user_idle(&self, now: Instant) -> Duration {
        match self.user_last_active {
            Some(t) => now.saturating_duration_since(t),
            None => Duration::MAX,
        }
    }

    pub fn user_last_active(&self) -> Option<Instant> {
        self.user_last_active
    }

    /// True if the user has touched anything since Fidget's last move.
    pub fn user_moved_since_injection(&self) -> bool {
        match (self.user_last_active, self.last_injected) {
            (Some(u), Some(i)) => u > i,
            (Some(_), None) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_moves_are_not_user_input() {
        let t0 = Instant::now();
        let mut idle = IdleTracker::default();
        idle.observe(t0, Duration::from_secs(100));
        let user_at = t0 - Duration::from_secs(100);
        assert_eq!(idle.user_last_active(), Some(user_at));
        // Fidget moves at t0+60; the system idle timer resets.
        idle.injected(t0 + Duration::from_secs(60));
        idle.observe(t0 + Duration::from_secs(70), Duration::from_secs(10));
        assert_eq!(idle.user_last_active(), Some(user_at));
        assert_eq!(
            idle.user_idle(t0 + Duration::from_secs(70)),
            Duration::from_secs(170)
        );
        assert!(!idle.user_moved_since_injection());
    }

    #[test]
    fn user_input_after_a_move_is_seen() {
        let t0 = Instant::now() + Duration::from_secs(1000);
        let mut idle = IdleTracker::default();
        idle.injected(t0);
        idle.observe(t0 + Duration::from_secs(30), Duration::from_secs(5));
        assert_eq!(
            idle.user_idle(t0 + Duration::from_secs(30)),
            Duration::from_secs(5)
        );
        assert!(idle.user_moved_since_injection());
    }
}
