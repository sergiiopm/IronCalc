//! Dates stored as ISO 8601 text, in cells with `t="d"`.
//!
//! ```xml
//! <c r="A2" s="6" t="d"><v>2027-01-01T00:00:00.000Z</v></c>
//! ```
//!
//! They are the same dates as the serial numbers of the other cells, written in
//! another way. The time is the one of the workbook: Excel takes a final `Z` and
//! ignores it, so nothing here depends on a time zone.

use ironcalc_base::{formatter::dates::ymd_to_serial, types::DateSystem};

const SECONDS_IN_A_DAY: f64 = 86_400.0;

/// The serial number of a date, a date with a time, or a time on its own.
///
/// Takes the forms that Excel takes: `2027-01-01` or `20270101`, then the time
/// after a `T` with the minutes and the seconds optional, `24:00:00` being the
/// next day. `None` if it is something else, for which Excel does not open the
/// file (a day that does not exist, a time zone such as `+02:00`), or if the date
/// is before the first one of the date system, which is #VALUE! in Excel.
pub(super) fn iso_date_to_serial(text: &str, date_system: DateSystem) -> Option<f64> {
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
    let text = text.strip_suffix('Z').unwrap_or(text);
    let (date, time) = match text.split_once('T') {
        Some((date, time)) => (date, time),
        None if text.contains(':') => return time_to_fraction(text),
        None => (text, ""),
    };
    let day = date_to_day(date, date_system)?;
    let fraction = if time.is_empty() {
        0.0
    } else {
        time_to_fraction(time)?
    };
    Some(day as f64 + fraction)
}

/// `YYYY-MM-DD` or `YYYYMMDD`
fn date_to_day(date: &str, date_system: DateSystem) -> Option<i64> {
    let (year, month, day) = if date.contains('-') {
        let mut parts = date.split('-');
        let parts_of_date = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        parts_of_date
    } else {
        (date.get(..4)?, date.get(4..6)?, date.get(6..)?)
    };
    let year = digits(year, 4)? as i32;
    let serial = ymd_to_serial(digits(day, 2)?, digits(month, 2)?, year, date_system).ok()?;
    // Excel has a "0 January 1900", but it is not a date that can be written like this
    if date_system == DateSystem::Excel1900 && serial < 1 {
        return None;
    }
    Some(serial)
}

/// `hh`, `hh:mm`, `hh:mm:ss` or `hhmmss`, the seconds with decimals or without
/// them, as part of a day
fn time_to_fraction(time: &str) -> Option<f64> {
    let (hours, minutes, seconds) = if time.contains(':') {
        let mut parts = time.split(':');
        let parts_of_time = (parts.next()?, parts.next()?, parts.next().unwrap_or("00"));
        if parts.next().is_some() {
            return None;
        }
        parts_of_time
    } else {
        match time.len() {
            2 => (time, "00", "00"),
            4 => (time.get(..2)?, time.get(2..)?, "00"),
            _ => (time.get(..2)?, time.get(2..4)?, time.get(4..)?),
        }
    };
    let (whole_seconds, decimals) = match seconds.split_once(['.', ',']) {
        Some((whole_seconds, decimals)) => {
            if decimals.is_empty() || !decimals.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            (whole_seconds, format!("0.{decimals}").parse::<f64>().ok()?)
        }
        None => (seconds, 0.0),
    };
    let hours = digits(hours, 2)?;
    let minutes = digits(minutes, 2)?;
    let whole_seconds = digits(whole_seconds, 2)?;
    if minutes > 59 || whole_seconds > 59 {
        return None;
    }
    let seconds = f64::from(hours * 3600 + minutes * 60 + whole_seconds) + decimals;
    (seconds <= SECONDS_IN_A_DAY).then_some(seconds / SECONDS_IN_A_DAY)
}

/// A number written with exactly `length` digits
fn digits(text: &str, length: usize) -> Option<u32> {
    if text.len() != length || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::iso_date_to_serial;
    use ironcalc_base::types::DateSystem::{self, Excel1900, Excel1904, IronCalc};

    fn check(system: DateSystem, cases: &[(&str, Option<f64>)]) {
        for (text, expected) in cases {
            let serial = iso_date_to_serial(text, system);
            let is_right = match (serial, expected) {
                (Some(serial), Some(expected)) => (serial - expected).abs() < 1e-9,
                (None, None) => true,
                _ => false,
            };
            assert!(is_right, "{text}: {serial:?}, and not {expected:?}");
        }
    }

    // All the results are the ones of Excel 16

    #[test]
    fn dates_and_times() {
        check(
            Excel1900,
            &[
                ("2027-01-01", Some(46388.0)),
                ("2027-01-01T00:00:00.000Z", Some(46388.0)),
                ("2027-01-01Z", Some(46388.0)),
                ("2027-01-01T", Some(46388.0)),
                ("  2027-01-01  ", Some(46388.0)),
                ("20270101", Some(46388.0)),
                ("20270101T120000", Some(46388.5)),
                ("2027-01-01T12", Some(46388.5)),
                ("2027-01-01T18:00", Some(46388.75)),
                ("2027-01-01T18:00Z", Some(46388.75)),
                ("2027-01-01T18:00:00", Some(46388.75)),
                ("2027-01-01T06:30:15.250Z", Some(46388.27100983796)),
                ("2027-01-01T06:30:15.123456789Z", Some(46388.27100837333)),
                ("2027-01-01T12:00:00,5", Some(46388.500005787035)),
                ("2026-12-31T23:30:00Z", Some(46387.979166666664)),
                ("2027-01-01T24:00:00", Some(46389.0)),
                ("2028-02-29", Some(46812.0)),
                ("9999-12-31T23:59:59.999Z", Some(2958465.9999999884)),
                ("12:30:00", Some(0.5208333333333334)),
            ],
        );
    }

    #[test]
    fn the_first_dates_of_each_system() {
        check(
            Excel1900,
            &[
                ("1899-12-30", None),
                ("1899-12-31", None),
                ("1899-12-31T12:00:00", None),
                ("1900-01-01", Some(1.0)),
                ("1900-02-28", Some(59.0)),
                ("1900-02-29", Some(60.0)),
                ("1900-03-01", Some(61.0)),
                ("1904-01-01", Some(1462.0)),
            ],
        );
        check(
            Excel1904,
            &[
                ("1900-03-01", None),
                ("1903-12-31", None),
                ("1904-01-01", Some(0.0)),
                ("1904-01-02", Some(1.0)),
                ("2027-01-01", Some(44926.0)),
                ("2027-01-01T18:00:00", Some(44926.75)),
                ("9999-12-31T23:59:59.999Z", Some(2957003.9999999884)),
            ],
        );
        // The system of LibreOffice goes back before 1900 and has no 29 February 1900
        check(
            IronCalc,
            &[
                ("1899-12-29", Some(-1.0)),
                ("1899-12-30", Some(0.0)),
                ("1900-01-01", Some(2.0)),
                ("1900-02-29", None),
                ("2027-01-01", Some(46388.0)),
            ],
        );
    }

    #[test]
    fn what_is_not_a_date() {
        for text in [
            "",
            "hola",
            "46388",
            "46388.5",
            "2027",
            "2027-01",
            "2027-001",
            "2027-W01-1",
            "2027-1-1",
            "2027-02-30",
            "2027-13-01",
            "2027-00-01",
            "2027-01-01-01",
            "1/1/2027",
            "10000-01-01",
            "-2027-01-01",
            "+2027-01-01",
            "2027-01-01 18:00:00",
            "2027-01-01T25:00:00",
            "2027-01-01T24:00:01",
            "2027-01-01T12:60:00",
            "2027-01-01T23:59:60",
            "2027-01-01T12:00:00.",
            "2027-01-01T12:00:00:00",
            "2027-01-01T01:00:00+02:00",
            "2027-01-01T01:00:00-05:00",
            "2027-01-01T01:00:00+02",
            "2027-01-01t12:00:00z",
            "T12:30:00",
            "２０２７-01-01",
            "ñandúes",
            "2027-01-01Tñañ",
        ] {
            for system in [Excel1900, Excel1904, IronCalc] {
                assert_eq!(iso_date_to_serial(text, system), None, "{text}");
            }
        }
    }
}
