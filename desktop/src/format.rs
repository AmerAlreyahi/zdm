//! Sizes, speeds, times and dates as people read them. Always steps of 1000.
use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};

use crate::words;

/// How long something still takes, as people say it.
pub enum Left {
    Seconds(u64),
    Minutes(u64),
    /// And minutes.
    Hours(u64, u64),
    Days(u64),
}

fn size_unit(n: usize) -> &'static str {
    [words::KB, words::KB, words::MB, words::GB, words::TB][n]()
}

const UNITS: usize = 5;

/// Sizes and speeds together. A nonsense size from a site must not overflow.
pub fn total(all: impl IntoIterator<Item = u64>) -> u64 {
    all.into_iter().fold(0, u64::saturating_add)
}

/// Which unit fits, and the number in it.
fn scaled(bytes: u64) -> (f64, usize) {
    let mut value = bytes as f64;
    let mut unit = 0;
    // 999.6 would be written as 1000, so it belongs to the next unit.
    while (value >= 999.5 || unit == 0) && unit < UNITS - 1 {
        value /= 1000.0;
        unit += 1;
    }
    (value, unit)
}

/// GB with one digit behind the point, smaller units only when the number is small.
fn number(value: f64, unit: usize) -> String {
    let fine = unit > 2 || (unit == 2 && value < 9.95);
    if fine { format!("{value:.1}") } else { format!("{value:.0}") }
}

/// "5.9 GB"
pub fn size(bytes: u64) -> String {
    let (value, unit) = scaled(bytes);
    // Something is never nothing.
    let least = if bytes > 0 && unit == 1 { value.max(1.0) } else { value };
    format!("{} {}", number(least, unit), size_unit(unit))
}

/// "4.0 of 5.9 GB"
pub fn size_of(done: u64, all: u64) -> String {
    if done == all {
        return size(all);
    }
    let (_, unit) = scaled(all);
    let part = done as f64 / 1000_f64.powi(unit as i32);
    words::of(&number(part, unit), &size(all))
}

/// "2.2", in the unit that fits `all`
pub fn in_unit_of(bytes: u64, all: u64) -> String {
    let (_, unit) = scaled(all);
    if bytes == 0 { "0".into() } else { number(bytes as f64 / 1000_f64.powi(unit as i32), unit) }
}

/// "3.0 GB", in the unit that fits `all`
pub fn part_of(bytes: u64, all: u64) -> String {
    format!("{} {}", in_unit_of(bytes, all), size_unit(scaled(all).1))
}

/// "31.4", "MB/s"
pub fn speed(bytes: u64) -> (String, &'static str) {
    if bytes == 0 {
        return ("0".into(), words::MB_S());
    }
    let (value, unit) = scaled(bytes);
    let unit_name = [words::KB_S(), words::KB_S(), words::MB_S(), words::GB_S(), words::GB_S()][unit];
    (if unit >= 2 { format!("{value:.1}") } else { format!("{value:.0}") }, unit_name)
}

pub fn speed_line(bytes: u64) -> String {
    let (value, unit) = speed(bytes);
    format!("{value} {unit}")
}

/// Whole per cent. 100 only when everything is here.
pub fn percent(done: u64, all: Option<u64>) -> Option<u8> {
    let all = all?;
    Some(if done >= all { 100 } else { ((done as f64 / all as f64 * 100.0).round() as u8).min(99) })
}

/// "1", "min"
pub fn left(seconds: u64) -> Left {
    match seconds {
        0..60 => Left::Seconds(seconds.max(1)),
        60..3570 => Left::Minutes((seconds + 30) / 60),
        3570..86_400 => Left::Hours((seconds + 30) / 3600, (seconds + 30) / 60 % 60),
        _ => Left::Days((seconds + 43_200) / 86_400),
    }
}

/// "4", "min"
pub fn left_short(seconds: u64) -> (String, &'static str) {
    match left(seconds) {
        Left::Seconds(n) => (n.to_string(), words::SECONDS()),
        Left::Minutes(n) => (n.to_string(), words::MINUTES()),
        Left::Hours(n, 0) => (n.to_string(), words::HOURS()),
        Left::Hours(n, minutes) => (format!("{n} {} {minutes}", words::HOURS()), words::MINUTES()),
        Left::Days(n) => (n.to_string(), words::DAYS()),
    }
}

pub fn left_line(seconds: u64) -> String {
    let (value, unit) = left_short(seconds);
    format!("{value} {unit}")
}

fn local(at: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(at, 0).single()
}

/// "15:21"
pub fn clock(at: i64) -> String {
    local(at).map_or(String::new(), |t| format!("{:02}:{:02}", t.hour(), t.minute()))
}

/// "25 December 2026, 15:17"
pub fn date_and_time(at: i64) -> String {
    local(at).map_or(String::new(), |t| {
        words::both(&format!("{} {} {}", t.day(), words::month(t.month0()), t.year()), &clock(at))
    })
}

/// "Today, 14:02", or "18 December"
pub fn day(at: i64, now: i64) -> String {
    let (Some(t), Some(today)) = (local(at), local(now)) else { return String::new() };
    match (today.date_naive() - t.date_naive()).num_days() {
        0 => words::both(words::TODAY(), &clock(at)),
        1 => words::YESTERDAY().into(),
        _ if t.year() == today.year() => format!("{} {}", t.day(), words::month(t.month0())),
        _ => format!("{} {} {}", t.day(), words::month(t.month0()), t.year()),
    }
}

/// When something that takes this long is ready: "Ready at 15:21", with the day when it isn't today.
pub fn ready(seconds: u64, now: i64) -> String {
    let at = now.saturating_add(i64::try_from(seconds).unwrap_or(i64::MAX));
    let (Some(then), Some(today)) = (local(at), local(now)) else { return String::new() };
    match (then.date_naive() - today.date_naive()).num_days() {
        ..=0 => words::ready_at(&clock(at)),
        1 => words::ready_tomorrow(&clock(at)),
        _ => words::ready_on(&day(at, now), &clock(at)),
    }
}

/// `02:00` for 120.
pub fn hour_and_minute(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// 120 for `02:00`, `2:00` or `2`.
pub fn minutes(words: &str) -> Option<u16> {
    let (hour, minute) = words.trim().split_once([':', '.']).unwrap_or((words.trim(), "0"));
    let number = |s: &str| {
        ((1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u16>().ok())
            .flatten()
    };
    let (hour, minute) = (number(hour)?, number(minute)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let wanted = [
            (0, "0 KB"),
            (12, "1 KB"),
            (4_000, "4 KB"),
            (999_400, "999 KB"),
            (999_600, "1.0 MB"),
            (6_700_000, "6.7 MB"),
            (18_000_000, "18 MB"),
            (412_000_000, "412 MB"),
            (999_700_000, "1.0 GB"),
            (5_900_000_000, "5.9 GB"),
            (61_400_000_000, "61.4 GB"),
            (2_000_000_000_000, "2.0 TB"),
        ];
        for (bytes, words) in wanted {
            assert_eq!(size(bytes), words);
        }
        assert_eq!(size_of(4_012_000_000, 5_900_000_000), "4.0 of 5.9 GB");
        assert_eq!(size_of(6_660_000, 18_000_000), "6.7 of 18 MB");
        assert_eq!(size_of(6, 6), "1 KB", "whole is whole, however small");
    }

    #[test]
    fn speeds_and_per_cent() {
        assert_eq!(speed(31_400_000), ("31.4".into(), "MB/s"));
        assert_eq!(speed_line(640_000), "640 KB/s");
        assert_eq!(speed(0), ("0".into(), "MB/s"));
        assert_eq!(percent(68, Some(100)), Some(68));
        assert_eq!(percent(9_999, Some(10_000)), Some(99), "not done yet");
        assert_eq!(percent(0, Some(0)), Some(100), "an empty file is complete");
        assert_eq!(percent(5, None), None);
    }

    #[test]
    fn times() {
        let wanted = [
            (0, "1 s"),
            (20, "20 s"),
            (60, "1 min"),
            (93, "2 min"),
            (3_569, "59 min"),
            (3_570, "1 h"),
            (7_500, "2 h 5 min"),
            (200_000, "2 days"),
        ];
        for (seconds, words) in wanted {
            assert_eq!(left_line(seconds), words, "{seconds}");
        }
    }

    #[test]
    fn dates() {
        let at = |d, h, m| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp();
        let now = at(25, 15, 20);
        assert_eq!(date_and_time(at(25, 15, 17)), "25 December 2026, 15:17");
        assert_eq!(day(at(25, 14, 2), now), "Today, 14:02");
        assert_eq!(day(at(24, 23, 59), now), "Yesterday");
        assert_eq!(day(at(18, 9, 0), now), "18 December");
        assert_eq!(ready(60, now), "Ready at 15:21");
        assert_eq!(ready(11 * 3_600, now), "Ready tomorrow, 02:20");
        assert_eq!(ready(3 * 86_400, now), "Ready 28 December, 15:20");
        assert_eq!(ready(u64::MAX, now), "");
        assert_eq!(total([u64::MAX, 5]), u64::MAX);
        for (words, is) in [
            ("02:00", Some(120)),
            (" 2 ", Some(120)),
            ("23.59", Some(1439)),
            ("24:00", None),
            ("1:60", None),
            ("", None),
            ("+1", None),
            ("a:b", None),
        ] {
            assert_eq!(minutes(words), is, "{words}");
        }
        assert_eq!(hour_and_minute(125), "02:05");
    }
}
