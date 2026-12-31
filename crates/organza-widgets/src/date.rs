//! Days of the calendar that the world shares.

use std::fmt;

/// A day: a year, a month and a day of it, in the calendar that the world shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

/// The days in `month` of `year`.
fn days_in(year: i32, month: u8) -> u8 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    /// The first day that a `Date` can be.
    pub const MIN: Date = Date { year: 1, month: 1, day: 1 };
    /// The last day that a `Date` can be.
    pub const MAX: Date = Date { year: 9999, month: 12, day: 31 };

    /// The day `day` of `month`, both from 1, in `year`, from 1 to 9999. None when there is no such day.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Date> {
        let real = (1..=9999).contains(&year) && (1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day);
        real.then_some(Date { year, month, day })
    }

    /// The day that holds the second `seconds` since the start of 1970. Give it
    /// the seconds of the user's clock, as `organza_files::local_time` does, for the day the user has.
    pub fn from_seconds(seconds: i64) -> Date {
        Date::from_days(seconds.div_euclid(86_400))
    }

    /// The year.
    pub fn year(self) -> i32 {
        self.year
    }

    /// The month, from 1 to 12.
    pub fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        self.day
    }

    /// The day of the week: 0 for Monday, 6 for Sunday.
    pub fn weekday(self) -> u8 {
        (self.days() + 3).rem_euclid(7) as u8
    }

    /// The day `days` later, or earlier for a negative number. It stops at the first and the last day there is.
    pub fn plus_days(self, days: i64) -> Date {
        Date::from_days(self.days().saturating_add(days))
    }

    /// The same day `months` later, or earlier for a negative number, or the last day of a month that is shorter.
    pub fn plus_months(self, months: i32) -> Date {
        let all = i64::from(self.year) * 12 + i64::from(self.month) - 1 + i64::from(months);
        let (year, month) = (all.div_euclid(12), all.rem_euclid(12) as u8 + 1);
        match i32::try_from(year) {
            Ok(year @ 1..=9999) => Date { year, month, day: self.day.min(days_in(year, month)) },
            _ if months < 0 => Date::MIN,
            _ => Date::MAX,
        }
    }

    /// The first day of the month.
    pub(crate) fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    /// The days from the start of 1970. A year counts from March here, so that the leap day is its last.
    pub(crate) fn days(self) -> i64 {
        let (month, day) = (i64::from(self.month), i64::from(self.day));
        let year = i64::from(self.year) - i64::from(month <= 2);
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year - 719_468
    }

    fn from_days(days: i64) -> Date {
        let days = days.clamp(Date::MIN.days(), Date::MAX.days()) + 719_468;
        // 400 years have 146,097 days, whichever they are.
        let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
        let of_years = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * of_years + of_years / 4 - of_years / 100);
        let from_march = (5 * of_year + 2) / 153;
        let month = (from_march + 2) % 12 + 1;
        let year = era * 400 + of_years + i64::from(month <= 2);
        let day = of_year - (153 * from_march + 2) / 5 + 1;
        Date { year: year as i32, month: month as u8, day: day as u8 }
    }
}

/// As `2026-12-29`.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::Date;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn every_day_comes_after_the_one_before_it() {
        let mut day = Date::MIN;
        assert_eq!(day.weekday(), 0, "the first of January of the year 1 was a Monday");
        while day < Date::MAX {
            let next = day.plus_days(1);
            let same_month = (next.year, next.month) == (day.year, day.month) && next.day == day.day + 1;
            let new_month = next.day == 1 && Date::new(day.year, day.month, day.day + 1).is_none();
            assert!(same_month || new_month, "{day} {next}");
            assert_eq!(next.weekday(), (day.weekday() + 1) % 7, "{next}");
            day = next;
        }
    }

    #[test]
    fn known_days_have_their_day_of_the_week_and_their_seconds() {
        assert_eq!((date(1970, 1, 1).weekday(), date(2026, 12, 29).weekday(), date(2000, 2, 29).weekday()), (3, 1, 1));
        assert_eq!(
            [0, -1, 951_782_400].map(Date::from_seconds),
            [date(1970, 1, 1), date(1969, 12, 31), date(2000, 2, 29)]
        );
        assert_eq!([i64::MIN, i64::MAX].map(Date::from_seconds), [Date::MIN, Date::MAX]);
        assert_eq!(date(2026, 3, 5).to_string(), "2026-03-05");
    }

    #[test]
    fn a_day_that_is_not_there_is_none() {
        for (year, month, day) in
            [(2026, 2, 29), (1900, 2, 29), (2026, 13, 1), (2026, 0, 1), (2026, 4, 31), (0, 1, 1), (10_000, 1, 1)]
        {
            assert_eq!(Date::new(year, month, day), None);
        }
    }

    #[test]
    fn months_keep_the_day_or_the_last_there_is() {
        assert_eq!(date(2026, 12, 31).plus_months(2), date(2027, 2, 28));
        assert_eq!(date(2028, 3, 30).plus_months(-1), date(2028, 2, 29));
        assert_eq!(date(2026, 1, 15).plus_months(-13), date(2024, 12, 15));
        assert_eq!((Date::MAX.plus_months(1), Date::MIN.plus_months(-1)), (Date::MAX, Date::MIN));
        assert_eq!((Date::MAX.plus_days(1), Date::MIN.plus_days(i64::MIN)), (Date::MAX, Date::MIN));
    }
}
