// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

/// Unix time as "2026-12-24 08:05:09", in universal time.
#[must_use]
pub fn date_of(unix: u64) -> String {
    const DAY: u64 = 86_400;
    let (days, seconds) = (unix / DAY, unix % DAY);
    // Years that begin in March end with the leap day, which makes every
    // month start at a regular distance.
    let days = days + 719_468;
    let (era, of_era) = (days / 146_097, days % 146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = year + era * 400 + next;
    let (hour, minute, second) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_the_calendar() {
        for (unix, date) in [
            (0, "1970-01-01 00:00:00"),
            (951_782_400, "2000-02-29 00:00:00"),
            (1_798_113_909, "2026-12-24 12:05:09"),
            (4_107_542_399, "2100-02-28 23:59:59"),
        ] {
            assert_eq!(date_of(unix), date);
        }
    }
}
