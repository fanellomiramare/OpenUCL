//! Dates as numbers of days, those of an Excel sheet: 1 January 2026 is 46023.

/// Excel's number of 1 January 1970.
const UNIX: i64 = 25_569;

/// "2026-01-31" or "2026/01/31"; None for anything else, such as 01/02/2026, which is January or
/// February depending on the country.
pub fn parse(text: &str) -> Option<f64> {
    let text = text.trim();
    let separator = if text.contains('/') { '/' } else { '-' };
    let parts: Vec<&str> = text.split(separator).collect();
    let [year, month, day] = parts[..] else { return None };
    let digits = |part: &str, most: usize| {
        let fits = (1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        fits.then(|| part.parse::<i64>().ok()).flatten()
    };
    let date = (digits(year, 4).filter(|_| year.len() == 4)?, digits(month, 2)?, digits(day, 2)?);
    let days = days(date);
    // The way back finds the days that do not exist, such as 30 February.
    (civil(days) == date).then_some((days + UNIX) as f64)
}

/// "2026-01-31"
pub fn text(serial: f64) -> String {
    let (year, month, day) = of(serial);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Year, month and day of a number of days.
pub fn of(serial: f64) -> (i64, i64, i64) {
    civil(serial.floor() as i64 - UNIX)
}

/// The number of the first day of a month.
pub fn month_start(year: i64, month: i64) -> f64 {
    (days((year, month, 1)) + UNIX) as f64
}

/// Year, month and day from the days since 1970, counting years from 1 March (H. Hinnant).
pub fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, day_of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (era * 400 + year_of_era + i64::from(month <= 2), month, day)
}

fn days((year, month, day): (i64, i64, i64)) -> i64 {
    let year = year - i64::from(month <= 2);
    let (era, year_of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_excel_numbers_and_come_back() {
        for (date, number) in [("2004-06-28", 38_166.0), ("2024/02/29", 45_351.0), ("1970-1-1", 25_569.0)] {
            assert_eq!(parse(date), Some(number), "{date}");
        }
        assert_eq!(text(38_166.0), "2004-06-28");
        assert_eq!(month_start(2026, 1), 46_023.0);
        for wrong in ["2023-02-29", "2023-13-01", "2023-00-10", "28/06/2004", "2004-06", "4-6-28", "", "-1-2"]
        {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
        for day in (-200_000..200_000).step_by(97) {
            assert_eq!(days(civil(day)), day);
        }
    }
}
