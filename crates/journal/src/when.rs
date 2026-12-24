//! Moments and lengths of time.
//!
//! The log knows only the clock on the wall. So every moment here is what such a clock shows, as the number of seconds
//! since it has shown the first one of 1970, wherever that was.

const DAY: i64 = 86_400;

/// The number of the day this moment is in.
pub fn day(at: i64) -> i64 {
    at.div_euclid(DAY)
}

/// The day of the month and the month.
pub fn date(at: i64) -> (u32, &'static str) {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // The year begins with March, so that the day a leap year adds is the last one.
    let of_era = (day(at) + 719_468).rem_euclid(146_097);
    let of_years = of_era - (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365 * 365;
    let years = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_years - (years / 4 - years / 100);
    let month = (5 * of_year + 2) / 153;
    ((of_year - (153 * month + 2) / 5 + 1) as u32, MONTHS[(month as usize + 2) % 12])
}

pub fn weekday(at: i64) -> &'static str {
    ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"][day(at).rem_euclid(7) as usize]
}

/// `17:30`
pub fn time(at: i64) -> String {
    let of_day = at.rem_euclid(DAY);
    format!("{:02}:{:02}", of_day / 3600, of_day / 60 % 60)
}

/// How a clock shows this many seconds: `3:42`, or `1:03:42`.
pub fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

/// About how long it was: `44 min`, `1 h 49 min`, or only `21 h` when the minutes do not matter any more.
pub fn span(seconds: u32) -> String {
    let minutes = (seconds + 30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours @ 1..10, minutes) => format!("{hours} h {minutes} min"),
        (hours, minutes) => format!("{} h", hours + minutes / 30),
    }
}

/// `2026/12/24 19:42:54`, as every line of the log begins.
pub(crate) fn read(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let is_right = bytes.len() == 19
        && bytes.iter().zip(b"0000/00/00 00:00:00").all(|(byte, form)| match form {
            b'0' => byte.is_ascii_digit(),
            _ => byte == form,
        });
    if !is_right {
        return None;
    }
    let number = |from: usize, to: usize| bytes[from..to].iter().fold(0, |sum, byte| sum * 10 + (byte - b'0') as i64);
    let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1 - 719_468;
    Some(days * DAY + number(11, 13) * 3600 + number(14, 16) * 60 + number(17, 19))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_of_the_log_is_the_same_again_in_words() {
        assert_eq!(read("1970/01/01 00:00:01"), Some(1));
        assert_eq!(read("2026/12/24 19:42:54"), Some(1_798_141_374));
        let words = |text: &str| {
            let at = read(text).unwrap();
            let (day, month) = date(at);
            format!("{} {day} {month} {}", weekday(at), time(at))
        };
        assert_eq!(words("2026/12/24 19:42:54"), "Thursday 24 Dec 19:42");
        assert_eq!(words("2028/02/29 00:00:00"), "Tuesday 29 Feb 00:00");
        assert_eq!(words("2028/03/01 23:59:59"), "Wednesday 1 Mar 23:59");
        assert_eq!(words("2027/01/01 07:05:00"), "Friday 1 Jan 07:05");
        // Every day follows the one before it.
        let first = read("2024/01/01 12:00:00").unwrap();
        let mut last = date(first);
        for number in 1..1500 {
            let next = date(first + number * DAY);
            assert!(next.0 == last.0 + 1 && next.1 == last.1 || next.0 == 1 && next.1 != last.1 && last.0 >= 28, "{last:?} {next:?}");
            last = next;
        }
        assert_eq!(day(first + DAY) - day(first), 1);
    }

    #[test]
    fn what_is_not_a_moment_is_not_read_as_one() {
        for text in ["", "2026/12/24", "2026-12-24 19:42:54", "2026/13/24 19:42:54", "2026/12/24 19:42:5x", "2026/12/24 19:42:54 "] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn a_length_of_time_is_as_exact_as_it_is_useful() {
        assert_eq!([0, 59, 222, 3822].map(clock), ["0:00", "0:59", "3:42", "1:03:42"]);
        assert_eq!([0, 200, 2688, 3600, 6540, 36_000, 75_700].map(span), ["0 min", "3 min", "45 min", "1 h", "1 h 49 min", "10 h", "21 h"]);
    }
}
