#![expect(clippy::unwrap_used)] // TODO(emilk): avoid unwraps

mod button;
mod popup;

pub use button::DatePickerButton;
use jiff::civil::{Date, ISOWeekDate, Weekday};

#[derive(Debug)]
struct Week {
    number: u8,
    days: Vec<Date>,
}

fn weekday_short_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mo",
        Weekday::Tuesday => "Tu",
        Weekday::Wednesday => "We",
        Weekday::Thursday => "Th",
        Weekday::Friday => "Fr",
        Weekday::Saturday => "Sa",
        Weekday::Sunday => "Su",
    }
}

fn weekday_headers(first_weekday: Weekday) -> [&'static str; 7] {
    let mut weekday = first_weekday;
    core::array::from_fn(|_| {
        let name = weekday_short_name(weekday);
        weekday = weekday.next();
        name
    })
}

fn month_data(year: i16, month: i8, first_weekday: Weekday) -> Vec<Week> {
    let first = Date::new(year, month, 1).expect("Could not create Date");
    let last_weekday = first_weekday.previous();
    let mut start = first;
    while start.weekday() != first_weekday {
        start = start.yesterday().unwrap();
    }
    let mut weeks = vec![];
    let mut week = vec![];
    while start < first || start.month() == first.month() || start.weekday() != first_weekday {
        week.push(start);

        if start.weekday() == last_weekday {
            let thursday = week
                .iter()
                .copied()
                .find(|d| d.weekday() == Weekday::Thursday)
                .unwrap_or(start);
            weeks.push(Week {
                number: ISOWeekDate::from(thursday).week() as u8,
                days: core::mem::take(&mut week),
            });
        }
        start = start.tomorrow().unwrap();
    }

    weeks
}

#[cfg(test)]
mod tests {
    use super::{month_data, weekday_headers};
    use jiff::civil::{Weekday, date};

    #[test]
    fn month_data_monday_default() {
        assert_eq!(
            weekday_headers(Weekday::Monday),
            ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
            "Monday-first headers should start with Mo and end with Su"
        );

        // December 2026: Dec 1 is Tuesday, Dec 31 is Thursday.
        let weeks = month_data(2026, 12, Weekday::Monday);
        assert_eq!(
            weeks.len(),
            5,
            "December 2026 should span 5 Monday-first rows"
        );
        for week in &weeks {
            assert_eq!(week.days.len(), 7, "Each week row must contain 7 days");
            assert_eq!(
                week.days.first().copied().map(|d| d.weekday()),
                Some(Weekday::Monday),
                "Row must start on Monday"
            );
            assert_eq!(
                week.days.last().copied().map(|d| d.weekday()),
                Some(Weekday::Sunday),
                "Row must end on Sunday"
            );
        }

        assert_eq!(
            weeks[0].days,
            [
                date(2026, 11, 30),
                date(2026, 12, 1),
                date(2026, 12, 2),
                date(2026, 12, 3),
                date(2026, 12, 4),
                date(2026, 12, 5),
                date(2026, 12, 6),
            ],
            "First row should pad back to Monday 2026-11-30"
        );
        assert_eq!(weeks[0].number, 49, "First row should have ISO week 49");

        assert_eq!(
            weeks[4].days,
            [
                date(2026, 12, 28),
                date(2026, 12, 29),
                date(2026, 12, 30),
                date(2026, 12, 31),
                date(2027, 1, 1),
                date(2027, 1, 2),
                date(2027, 1, 3),
            ],
            "Last row should pad forward to Sunday 2027-01-03"
        );
        assert_eq!(weeks[4].number, 53, "Last row should have ISO week 53");
    }

    #[test]
    fn month_data_sunday_first() {
        assert_eq!(
            weekday_headers(Weekday::Sunday),
            ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"],
            "Sunday-first headers should rotate to start with Su and end with Sa"
        );

        // December 2026: Dec 1 is Tuesday, Dec 31 is Thursday.
        let weeks = month_data(2026, 12, Weekday::Sunday);
        assert_eq!(
            weeks.len(),
            5,
            "December 2026 should span 5 Sunday-first rows"
        );
        for week in &weeks {
            assert_eq!(week.days.len(), 7, "Each week row must contain 7 days");
            assert_eq!(
                week.days.first().copied().map(|d| d.weekday()),
                Some(Weekday::Sunday),
                "Row must start on Sunday"
            );
            assert_eq!(
                week.days.last().copied().map(|d| d.weekday()),
                Some(Weekday::Saturday),
                "Row must end on Saturday"
            );
        }

        assert_eq!(
            weeks[0].days,
            [
                date(2026, 11, 29),
                date(2026, 11, 30),
                date(2026, 12, 1),
                date(2026, 12, 2),
                date(2026, 12, 3),
                date(2026, 12, 4),
                date(2026, 12, 5),
            ],
            "First row should pad from Sunday 2026-11-29"
        );
        assert_eq!(
            weeks[0].number, 49,
            "Majority of first row belongs to ISO week 49"
        );

        assert_eq!(
            weeks[4].days,
            [
                date(2026, 12, 27),
                date(2026, 12, 28),
                date(2026, 12, 29),
                date(2026, 12, 30),
                date(2026, 12, 31),
                date(2027, 1, 1),
                date(2027, 1, 2),
            ],
            "Last row should pad through Saturday 2027-01-02"
        );
        assert_eq!(
            weeks[4].number, 53,
            "Majority of last row belongs to ISO week 53"
        );

        // February 2026 starts on Sunday (2026-02-01) and ends on Saturday (2026-02-28): exact 4 rows.
        let feb_weeks = month_data(2026, 2, Weekday::Sunday);
        assert_eq!(
            feb_weeks.len(),
            4,
            "February 2026 should fit in exactly 4 Sunday-first rows without extra padding"
        );
        assert_eq!(
            feb_weeks[0].days.first().copied(),
            Some(date(2026, 2, 1)),
            "First cell should be 2026-02-01"
        );
        assert_eq!(
            feb_weeks[3].days.last().copied(),
            Some(date(2026, 2, 28)),
            "Last cell should be 2026-02-28"
        );

        // August 2026 starts on Saturday (2026-08-01) and ends on Monday (2026-08-31): 6 rows.
        let aug_weeks = month_data(2026, 8, Weekday::Sunday);
        assert_eq!(
            aug_weeks.len(),
            6,
            "August 2026 should span 6 Sunday-first rows"
        );
        assert_eq!(
            aug_weeks[0].days.first().copied(),
            Some(date(2026, 7, 26)),
            "First row should pad back to Sunday 2026-07-26"
        );
        assert_eq!(
            aug_weeks[5].days.last().copied(),
            Some(date(2026, 9, 5)),
            "Sixth row should pad forward to Saturday 2026-09-05"
        );
    }
}
