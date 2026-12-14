//! Pointer movement for Classic and Personified, as lists of relative steps.
//! The platform layer only knows how to send one relative move.

use std::time::Duration;

use crate::rng::Rng;
use crate::settings::{Activity, Area, Direction};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }
    pub fn dist(self, o: Point) -> f64 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.w && p.y < self.y + self.h
    }
    pub fn inset(&self, by: f64) -> Rect {
        let by = by.min(self.w / 2.0 - 1.0).min(self.h / 2.0 - 1.0).max(0.0);
        Rect {
            x: self.x + by,
            y: self.y + by,
            w: self.w - 2.0 * by,
            h: self.h - 2.0 * by,
        }
    }
    pub fn clamp(&self, p: Point) -> Point {
        Point::new(
            p.x.clamp(self.x, self.x + self.w - 1.0),
            p.y.clamp(self.y, self.y + self.h - 1.0),
        )
    }
    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// One relative move, sent after waiting `delay` since the previous step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub delay: Duration,
    pub dx: i32,
    pub dy: i32,
}

pub fn total_duration(steps: &[Step]) -> Duration {
    steps.iter().map(|s| s.delay).sum()
}

/// One frame at 60 Hz: the move and the move back land in consecutive frames.
const FRAME: Duration = Duration::from_millis(16);
/// A typical mouse reports at 125 Hz.
const TICK: Duration = Duration::from_millis(8);
/// Personified keeps this far from screen edges...
pub const EDGE_MARGIN: f64 = 80.0;
/// ...and this far from corners (hot corners, activities corner).
pub const CORNER_MARGIN: f64 = 150.0;

/// Classic: out by `distance` pixels and straight back. `beat` alternates
/// the direction for the square pattern.
pub fn classic(distance: u32, direction: Direction, beat: u32) -> Vec<Step> {
    let d = distance.max(1) as i32;
    let (dx, dy) = match direction {
        Direction::Horizontal => (d, 0),
        Direction::Vertical => (0, d),
        Direction::Square => match beat % 4 {
            0 => (d, 0),
            1 => (0, d),
            2 => (-d, 0),
            _ => (0, -d),
        },
    };
    vec![
        Step {
            delay: Duration::ZERO,
            dx,
            dy,
        },
        Step {
            delay: FRAME,
            dx: -dx,
            dy: -dy,
        },
    ]
}

/// Classic with an interval jitter of plus or minus 10%.
pub fn classic_gap(interval: Duration, rng: &mut Rng) -> Duration {
    interval.mul_f64(rng.range(0.9, 1.1))
}

/// Personified: the time to wait before the next move.
pub fn personified_gap(activity: Activity, max: Duration, rng: &mut Rng) -> Duration {
    let median = activity.median_gap().as_secs_f64();
    let secs = rng
        .log_normal(median, 0.6)
        .clamp(3.0, max.as_secs_f64().max(3.0));
    Duration::from_secs_f64(secs)
}

/// Personified: plans one move from `pos` on `screen`. `home` is where the
/// pointer was when the session started; `count` is how many moves came before.
pub fn personified(
    pos: Point,
    home: Point,
    screen: Rect,
    area: Area,
    return_home: bool,
    count: u32,
    rng: &mut Rng,
) -> Vec<Step> {
    let pos = screen.clamp(pos);
    // About one move in five is a fidget: a few tiny shifts of the hand.
    if rng.chance(0.2) {
        return fidget(rng);
    }
    let target = if return_home && count % 4 == 3 {
        Point::new(home.x + rng.range(-5.0, 5.0), home.y + rng.range(-5.0, 5.0))
    } else {
        pick_target(pos, home, screen, area, rng)
    };
    let target = keep_clear(target, screen);
    let mut points = Vec::new();
    if pos.dist(target) > 60.0 && rng.chance(0.15) {
        // Overshoot a little and correct, as a hand does on longer moves.
        let (ux, uy) = unit(pos, target);
        let over = rng.range(3.0, 8.0);
        let past = keep_clear(
            Point::new(target.x + ux * over, target.y + uy * over),
            screen,
        );
        points.extend(wind_mouse(pos, past, rng));
        let last = points.last().copied().unwrap_or(pos);
        points.extend(wind_mouse(last, target, rng));
    } else {
        points.extend(wind_mouse(pos, target, rng));
    }
    let safe = screen.inset(EDGE_MARGIN / 2.0);
    let points: Vec<Point> = points.into_iter().map(|p| safe.clamp(p)).collect();
    to_steps(pos, &points)
}

fn unit(a: Point, b: Point) -> (f64, f64) {
    let d = a.dist(b).max(1e-9);
    ((b.x - a.x) / d, (b.y - a.y) / d)
}

fn fidget(rng: &mut Rng) -> Vec<Step> {
    let n = if rng.chance(0.5) { 2 } else { 3 };
    let mut steps = Vec::new();
    for i in 0..n {
        let len = rng.range(2.0, 10.0);
        let angle = rng.range(0.0, std::f64::consts::TAU);
        let delay = if i == 0 {
            Duration::ZERO
        } else {
            Duration::from_millis(rng.range(60.0, 200.0) as u64)
        };
        // Spread each shift over a few ticks so it isn't a jump.
        let parts = 3;
        let (mut acc_x, mut acc_y) = (0.0, 0.0);
        let (mut sent_x, mut sent_y) = (0, 0);
        for p in 0..parts {
            acc_x += len * angle.cos() / parts as f64;
            acc_y += len * angle.sin() / parts as f64;
            let (dx, dy) = (acc_x.round() as i32 - sent_x, acc_y.round() as i32 - sent_y);
            sent_x += dx;
            sent_y += dy;
            steps.push(Step {
                delay: if p == 0 { delay } else { TICK },
                dx,
                dy,
            });
        }
    }
    steps.retain(|s| s.dx != 0 || s.dy != 0 || !s.delay.is_zero());
    steps
}

fn pick_target(pos: Point, home: Point, screen: Rect, area: Area, rng: &mut Rng) -> Point {
    for _ in 0..20 {
        let t = match area {
            Area::Near => Point::new(
                home.x + rng.range(-100.0, 100.0),
                home.y + rng.range(-100.0, 100.0),
            ),
            Area::Screen => Point::new(
                rng.range(screen.x, screen.x + screen.w),
                rng.range(screen.y, screen.y + screen.h),
            ),
        };
        let t = keep_clear(t, screen);
        if t.dist(pos) >= 30.0 {
            return t;
        }
    }
    // Small screens or a pointer in a corner: head for the middle.
    let c = screen.center();
    Point::new(
        pos.x + (c.x - pos.x).clamp(-60.0, 60.0),
        pos.y + (c.y - pos.y).clamp(-60.0, 60.0),
    )
}

/// Moves a point out of the edge and corner margins.
pub fn keep_clear(p: Point, screen: Rect) -> Point {
    let inner = screen.inset(EDGE_MARGIN);
    let mut p = inner.clamp(p);
    let near_left = p.x < screen.x + CORNER_MARGIN;
    let near_right = p.x > screen.x + screen.w - CORNER_MARGIN;
    let near_top = p.y < screen.y + CORNER_MARGIN;
    let near_bottom = p.y > screen.y + screen.h - CORNER_MARGIN;
    if (near_left || near_right) && (near_top || near_bottom) {
        // Push along the shorter way out of the corner box.
        let dx = if near_left {
            screen.x + CORNER_MARGIN - p.x
        } else {
            screen.x + screen.w - CORNER_MARGIN - p.x
        };
        let dy = if near_top {
            screen.y + CORNER_MARGIN - p.y
        } else {
            screen.y + screen.h - CORNER_MARGIN - p.y
        };
        if dx.abs() < dy.abs() {
            p.x += dx;
        } else {
            p.y += dy;
        }
    }
    inner.clamp(p)
}

/// WindMouse (Benjamin Land): gravity pulls toward the target, a changing
/// "wind" pushes sideways, damped near the end. Returns absolute points.
pub fn wind_mouse(start: Point, dest: Point, rng: &mut Rng) -> Vec<Point> {
    const GRAVITY: f64 = 9.0;
    const WIND: f64 = 3.0;
    const DAMP: f64 = 12.0;
    let sqrt3 = 3f64.sqrt();
    let sqrt5 = 5f64.sqrt();
    let mut max_step = (start.dist(dest) / 20.0).clamp(6.0, 15.0);
    let (mut x, mut y) = (start.x, start.y);
    let (mut vx, mut vy, mut wx, mut wy) = (0.0, 0.0, 0.0, 0.0);
    let mut out = Vec::new();
    for _ in 0..2000 {
        let dist = ((dest.x - x).powi(2) + (dest.y - y).powi(2)).sqrt();
        if dist < 1.0 {
            break;
        }
        let wind = WIND.min(dist);
        if dist >= DAMP {
            wx = wx / sqrt3 + (rng.unit() * 2.0 - 1.0) * wind / sqrt5;
            wy = wy / sqrt3 + (rng.unit() * 2.0 - 1.0) * wind / sqrt5;
        } else {
            wx /= sqrt3;
            wy /= sqrt3;
            if max_step < 3.0 {
                max_step = rng.unit() * 3.0 + 3.0;
            } else {
                max_step /= sqrt5;
            }
        }
        vx += wx + GRAVITY * (dest.x - x) / dist;
        vy += wy + GRAVITY * (dest.y - y) / dist;
        let v = (vx * vx + vy * vy).sqrt();
        if v > max_step {
            let clip = max_step / 2.0 + rng.unit() * max_step / 2.0;
            vx = vx / v * clip;
            vy = vy / v * clip;
        }
        x += vx;
        y += vy;
        out.push(Point::new(x, y));
    }
    out.push(dest);
    out
}

/// Turns absolute points into whole-pixel relative steps at 125 Hz.
fn to_steps(start: Point, points: &[Point]) -> Vec<Step> {
    let (mut sent_x, mut sent_y) = (start.x.round() as i32, start.y.round() as i32);
    let mut steps = Vec::new();
    let mut wait = Duration::ZERO;
    for p in points {
        let (tx, ty) = (p.x.round() as i32, p.y.round() as i32);
        let (dx, dy) = (tx - sent_x, ty - sent_y);
        if steps.is_empty() {
            wait = Duration::ZERO;
        } else {
            wait += TICK;
        }
        if dx == 0 && dy == 0 {
            continue;
        }
        steps.push(Step {
            delay: wait,
            dx,
            dy,
        });
        wait = Duration::ZERO;
        sent_x = tx;
        sent_y = ty;
    }
    if let Some(first) = steps.first_mut() {
        first.delay = Duration::ZERO;
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 900.0,
    };

    fn end_of(start: Point, steps: &[Step]) -> Point {
        let (x, y) = steps.iter().fold(
            (start.x.round() as i32, start.y.round() as i32),
            |(x, y), s| (x + s.dx, y + s.dy),
        );
        Point::new(x as f64, y as f64)
    }

    #[test]
    fn classic_returns_to_start() {
        for dir in [
            Direction::Horizontal,
            Direction::Vertical,
            Direction::Square,
        ] {
            for beat in 0..4 {
                let s = classic(4, dir, beat);
                assert_eq!(s.iter().map(|s| s.dx).sum::<i32>(), 0);
                assert_eq!(s.iter().map(|s| s.dy).sum::<i32>(), 0);
                assert!(total_duration(&s) < Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn wind_mouse_reaches_target() {
        let mut rng = Rng::new(11);
        for _ in 0..200 {
            let a = Point::new(rng.range(100.0, 1300.0), rng.range(100.0, 800.0));
            let b = Point::new(rng.range(100.0, 1300.0), rng.range(100.0, 800.0));
            let path = wind_mouse(a, b, &mut rng);
            assert_eq!(*path.last().unwrap(), b);
            assert!(path.len() < 2000);
        }
    }

    #[test]
    fn personified_stays_clear_of_edges_and_ends_where_it_says() {
        let mut rng = Rng::new(5);
        let home = Point::new(720.0, 450.0);
        let mut pos = home;
        let safe = SCREEN.inset(EDGE_MARGIN / 2.0 - 1.0);
        for count in 0..500 {
            let area = if count % 2 == 0 {
                Area::Near
            } else {
                Area::Screen
            };
            let steps = personified(pos, home, SCREEN, area, true, count, &mut rng);
            let mut p = (pos.x.round() as i32, pos.y.round() as i32);
            for s in &steps {
                p = (p.0 + s.dx, p.1 + s.dy);
                assert!(
                    safe.contains(Point::new(p.0 as f64, p.1 as f64)),
                    "step left the safe area: {p:?}"
                );
                assert!(s.delay < Duration::from_millis(300));
            }
            assert!(total_duration(&steps) < Duration::from_secs(3));
            pos = end_of(pos, &steps);
        }
    }

    #[test]
    fn personified_never_ends_in_a_corner() {
        let mut rng = Rng::new(9);
        let corner = Point::new(5.0, 5.0);
        for count in 0..200 {
            let steps = personified(corner, corner, SCREEN, Area::Screen, false, count, &mut rng);
            let end = end_of(corner, &steps);
            let in_corner = end.x < CORNER_MARGIN && end.y < CORNER_MARGIN;
            // Fidgets start in the corner and stay there; real moves leave it.
            if steps.len() > 9 {
                assert!(!in_corner, "ended at {end:?}");
            }
        }
    }

    #[test]
    fn keep_clear_moves_out_of_corners() {
        for p in [
            Point::new(0.0, 0.0),
            Point::new(1439.0, 899.0),
            Point::new(1439.0, 0.0),
        ] {
            let q = keep_clear(p, SCREEN);
            let in_corner = (q.x < CORNER_MARGIN || q.x > SCREEN.w - CORNER_MARGIN)
                && (q.y < CORNER_MARGIN || q.y > SCREEN.h - CORNER_MARGIN);
            assert!(!in_corner, "{q:?}");
            assert!(SCREEN.inset(EDGE_MARGIN - 0.5).contains(q));
        }
    }

    #[test]
    fn gaps_stay_in_bounds() {
        let mut rng = Rng::new(2);
        for _ in 0..1000 {
            let g = personified_gap(Activity::Busy, Duration::from_secs(60), &mut rng);
            assert!(g >= Duration::from_secs(3) && g <= Duration::from_secs(60));
            let c = classic_gap(Duration::from_secs(60), &mut rng);
            assert!(c >= Duration::from_secs(54) && c <= Duration::from_secs(66));
        }
    }
}
