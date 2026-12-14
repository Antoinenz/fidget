//! Session lengths ("2h", "until 17:30", "indefinite") and short duration text.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, Local, NaiveTime, TimeZone};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How long a session lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionLength {
    Indefinite,
    For(Duration),
    Until { hour: u8, minute: u8 },
}

impl SessionLength {
    /// The end of a session started at `now`, or `None` for no end.
    pub fn end_from(&self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        match *self {
            SessionLength::Indefinite => None,
            SessionLength::For(d) => Some(now + chrono::Duration::from_std(d).ok()?),
            SessionLength::Until { hour, minute } => {
                let t = NaiveTime::from_hms_opt(hour.into(), minute.into(), 0)?;
                let mut day = now.date_naive();
                loop {
                    let at = Local.from_local_datetime(&day.and_time(t)).earliest();
                    if let Some(at) = at.filter(|at| *at > now) {
                        return Some(at);
                    }
                    day = day.succ_opt()?;
                    if day > now.date_naive() + chrono::Days::new(2) {
                        return None;
                    }
                }
            }
        }
    }

    /// The choices offered in the "Keep on for" menu.
    pub fn menu_choices() -> [SessionLength; 6] {
        [15, 30, 60, 120, 240, 480].map(|m| SessionLength::For(Duration::from_secs(m * 60)))
    }

    /// Menu text: "15 minutes", "2 hours", "Until 17:30", "Until I turn it off".
    pub fn label(&self) -> String {
        match *self {
            SessionLength::Indefinite => "Until I turn it off".into(),
            SessionLength::Until { hour, minute } => format!("Until {hour:02}:{minute:02}"),
            SessionLength::For(d) => {
                let m = d.as_secs() / 60;
                match m {
                    0 => format!("{} seconds", d.as_secs()),
                    1 => "1 minute".into(),
                    m if m % 60 == 0 && m == 60 => "1 hour".into(),
                    m if m % 60 == 0 => format!("{} hours", m / 60),
                    m if m < 60 => format!("{m} minutes"),
                    m => format!("{} h {} min", m / 60, m % 60),
                }
            }
        }
    }
}

impl fmt::Display for SessionLength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionLength::Indefinite => f.write_str("indefinite"),
            SessionLength::Until { hour, minute } => write!(f, "until {hour:02}:{minute:02}"),
            SessionLength::For(d) => f.write_str(&format_compact(*d)),
        }
    }
}

impl FromStr for SessionLength {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim().to_ascii_lowercase();
        match s.as_str() {
            "" | "indefinite" | "forever" | "always" | "until off" => {
                return Ok(SessionLength::Indefinite);
            }
            _ => {}
        }
        let time = s.strip_prefix("until").map(str::trim).unwrap_or(&s);
        if let Some((h, m)) = time.split_once(':') {
            let hour: u8 = h.trim().parse().map_err(|_| format!("bad time: {s}"))?;
            let minute: u8 = m.trim().parse().map_err(|_| format!("bad time: {s}"))?;
            if hour > 23 || minute > 59 {
                return Err(format!("bad time: {s}"));
            }
            return Ok(SessionLength::Until { hour, minute });
        }
        parse_duration(&s).map(SessionLength::For)
    }
}

impl Serialize for SessionLength {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for SessionLength {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Parses "90s", "15m", "15min", "2h", "1h30m", "1.5h". A bare number is minutes.
pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let s = s.trim().to_ascii_lowercase();
    if s.is_empty() {
        return Err("empty duration".into());
    }
    if let Ok(n) = s.parse::<f64>() {
        return secs(n * 60.0, &s);
    }
    let mut total = 0.0;
    let mut num = String::new();
    let mut unit = String::new();
    let mut flush = |num: &mut String, unit: &mut String| -> Result<(), String> {
        if num.is_empty() {
            return Err(format!("bad duration: {s}"));
        }
        let n: f64 = num.parse().map_err(|_| format!("bad duration: {s}"))?;
        let mult = match unit.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
            _ => return Err(format!("bad duration unit in {s}")),
        };
        total += n * mult;
        num.clear();
        unit.clear();
        Ok(())
    };
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        if c.is_ascii_digit() || c == '.' {
            if !unit.is_empty() {
                flush(&mut num, &mut unit)?;
            }
            num.push(c);
        } else {
            unit.push(c);
        }
    }
    flush(&mut num, &mut unit)?;
    secs(total, &s)
}

fn secs(n: f64, s: &str) -> Result<Duration, String> {
    if !n.is_finite() || n <= 0.0 || n > 7.0 * 24.0 * 3600.0 {
        return Err(format!("duration out of range: {s}"));
    }
    Ok(Duration::from_secs_f64(n.round()))
}

/// "90s" -> "1m30s", for settings files and the command line.
pub fn format_compact(d: Duration) -> String {
    let t = d.as_secs();
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    let mut out = String::new();
    if h > 0 {
        out += &format!("{h}h");
    }
    if m > 0 {
        out += &format!("{m}m");
    }
    if s > 0 || out.is_empty() {
        out += &format!("{s}s");
    }
    out
}

/// "4 h 14 min", "15 min", "45 s", for people.
pub fn format_remaining(d: Duration) -> String {
    let t = d.as_secs();
    if t < 60 {
        return format!("{t} s");
    }
    let mins = t.div_ceil(60);
    let (h, m) = (mins / 60, mins % 60);
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Serde helper for durations written as "60s" or "10m".
pub mod serde_duration {
    use super::*;

    pub fn serialize<S: Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format_compact(*d))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
        let s = String::deserialize(d)?;
        let s = s.trim();
        // A bare number here means seconds, unlike on the command line.
        if let Ok(n) = s.parse::<u64>() {
            return Ok(Duration::from_secs(n));
        }
        parse_duration(s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lengths() {
        let p = |s: &str| s.parse::<SessionLength>().unwrap();
        assert_eq!(p("indefinite"), SessionLength::Indefinite);
        assert_eq!(p("2h"), SessionLength::For(Duration::from_secs(7200)));
        assert_eq!(p("1h30m"), SessionLength::For(Duration::from_secs(5400)));
        assert_eq!(p("1.5h"), SessionLength::For(Duration::from_secs(5400)));
        assert_eq!(p("45"), SessionLength::For(Duration::from_secs(2700)));
        assert_eq!(p("90 s"), SessionLength::For(Duration::from_secs(90)));
        assert_eq!(
            p("until 17:30"),
            SessionLength::Until {
                hour: 17,
                minute: 30
            }
        );
        assert_eq!(p("9:05"), SessionLength::Until { hour: 9, minute: 5 });
        assert!("25:00".parse::<SessionLength>().is_err());
        assert!("2x".parse::<SessionLength>().is_err());
        assert!("-1h".parse::<SessionLength>().is_err());
    }

    #[test]
    fn round_trips() {
        for s in ["indefinite", "2h", "1h30m", "45s", "until 07:00"] {
            assert_eq!(s.parse::<SessionLength>().unwrap().to_string(), s);
        }
    }

    #[test]
    fn until_rolls_to_tomorrow() {
        let now = Local.with_ymd_and_hms(2026, 12, 14, 18, 0, 0).unwrap();
        let end = SessionLength::Until {
            hour: 17,
            minute: 30,
        }
        .end_from(now)
        .unwrap();
        assert_eq!(
            end,
            Local.with_ymd_and_hms(2026, 12, 15, 17, 30, 0).unwrap()
        );
        let end = SessionLength::Until {
            hour: 19,
            minute: 0,
        }
        .end_from(now)
        .unwrap();
        assert_eq!(end, Local.with_ymd_and_hms(2026, 12, 14, 19, 0, 0).unwrap());
    }

    #[test]
    fn labels_and_text() {
        let l = SessionLength::menu_choices().map(|c| c.label());
        assert_eq!(
            l,
            [
                "15 minutes",
                "30 minutes",
                "1 hour",
                "2 hours",
                "4 hours",
                "8 hours"
            ]
        );
        assert_eq!(
            format_remaining(Duration::from_secs(4 * 3600 + 14 * 60)),
            "4 h 14 min"
        );
        assert_eq!(format_remaining(Duration::from_secs(3600)), "1 h");
        assert_eq!(format_remaining(Duration::from_secs(61)), "2 min");
        assert_eq!(format_remaining(Duration::from_secs(5)), "5 s");
    }
}
