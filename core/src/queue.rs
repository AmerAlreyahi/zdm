//! When a queue may run.
use zdm_protocol::Queue;

const DAY: u32 = 24 * 60;

/// A moment on the clock of this place: the day of the week, 0 for Monday, and the minute of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub weekday: u8,
    pub minute: u16,
}

pub(crate) fn here_and_now() -> Moment {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    Moment {
        weekday: now.weekday().num_days_from_monday() as u8,
        minute: (now.hour() * 60 + now.minute()) as u16,
    }
}

fn on(queue: &Queue, weekday: u32) -> bool {
    queue.days & (1 << (weekday % 7)) != 0
}

/// How long it is open, in minutes. The same time twice means the whole day.
fn length(queue: &Queue) -> u32 {
    let (from, until) = (u32::from(queue.from) % DAY, u32::from(queue.until) % DAY);
    if until > from { until - from } else { until + DAY - from }
}

pub(crate) fn is_open(queue: &Queue, now: Moment) -> bool {
    let (weekday, minute, from) =
        (u32::from(now.weekday), u32::from(now.minute), u32::from(queue.from) % DAY);
    // A night belongs to the day it began on.
    let today = on(queue, weekday) && minute >= from && minute < from + length(queue);
    let yesterday = on(queue, weekday + 6) && minute + DAY < from + length(queue);
    today || yesterday
}

/// Minutes until it opens next. None for a queue without days.
pub(crate) fn opens_in(queue: &Queue, now: Moment) -> Option<u32> {
    let from = u32::from(queue.from) % DAY;
    let ahead = |day: u32| (day * DAY + from).checked_sub(u32::from(now.minute));
    (0..=7).filter(|day| on(queue, u32::from(now.weekday) + day)).find_map(ahead)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(from: u16, until: u16, days: u8) -> Queue {
        Queue { id: 1, name: "Q".into(), from, until, days, at_once: 2 }
    }

    fn at(weekday: u8, hour: u16, minute: u16) -> Moment {
        Moment { weekday, minute: hour * 60 + minute }
    }

    #[test]
    fn z15_hours_days_and_midnight() {
        const ALL: u8 = 0b111_1111;
        let early = queue(2 * 60, 7 * 60, ALL);
        assert!(!is_open(&early, at(0, 1, 59)) && is_open(&early, at(0, 2, 0)));
        assert!(is_open(&early, at(0, 6, 59)) && !is_open(&early, at(0, 7, 0)));
        // From Friday 23:00 to Saturday 06:00, and at no other time.
        let friday = queue(23 * 60, 6 * 60, 1 << 4);
        assert!(is_open(&friday, at(4, 23, 0)) && is_open(&friday, at(5, 5, 59)));
        assert!(
            !is_open(&friday, at(4, 5, 0))
                && !is_open(&friday, at(5, 6, 0))
                && !is_open(&friday, at(5, 23, 0))
        );
        // Sunday night reaches into Monday.
        assert!(is_open(&queue(23 * 60, 6 * 60, 1 << 6), at(0, 1, 0)));
        let whole = queue(0, 0, ALL);
        assert!(is_open(&whole, at(3, 0, 0)) && is_open(&whole, at(3, 23, 59)));
        assert!(!is_open(&queue(0, 0, 0), at(3, 12, 0)));
    }

    #[test]
    fn z15_the_next_opening() {
        let friday = queue(23 * 60, 6 * 60, 1 << 4);
        assert_eq!(opens_in(&friday, at(4, 22, 0)), Some(60));
        assert_eq!(opens_in(&friday, at(3, 23, 0)), Some(DAY));
        assert_eq!(opens_in(&friday, at(4, 23, 30)), Some(7 * DAY - 30));
        assert_eq!(opens_in(&queue(0, 0, 0), at(4, 0, 0)), None);
    }
}
