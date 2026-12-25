//! The texts that Excel takes as numbers besides the plain ones, when a number
//! is expected and in VALUE, DATEVALUE and TIMEVALUE:
//!
//! * Amounts: "(5)", "$(1,200.50)", "- 5", "%5"
//! * Fractions: "1 1/2"
//! * Times: "10:30", "25:00", "10:30 PM", "10 PM"
//! * Dates: "29-Feb-2024", "Feb 29, 2024", "Feb 2024", "2/2024", "1/2", "5 Jan"
//! * A date and a time, in any order: "2/29/2024 10:30"

use chrono::{DateTime, Datelike};

use crate::{
    constants::MAXIMUM_DATE_SERIAL_NUMBER,
    formatter::{dates::ymd_to_serial, format::parse_number},
    locale::Locale,
    model::get_milliseconds_since_epoch,
    number_format::parse_finite_number,
    types::DateSystem,
};

/// Times have less than 10,000 hours
const MAXIMUM_HOUR_DIGITS: usize = 4;

/// An amount, with signs, parentheses for negatives, currency, percentage and
/// fractions.
pub(crate) fn parse_amount(text: &str, currencies: &[&str], locale: &Locale) -> Option<f64> {
    let mut rest = text.trim();
    let mut sign = None;
    let mut has_parenthesis = false;
    let mut has_currency = false;
    let mut has_percentage = false;
    loop {
        rest = rest.trim_start();
        if let Some(s) = rest.strip_prefix(['-', '+']) {
            if sign.is_some() {
                return None;
            }
            sign = Some(if rest.starts_with('-') { -1.0 } else { 1.0 });
            rest = s;
        } else if let Some(s) = rest.strip_prefix('(') {
            // The parentheses are the sign
            if sign.is_some() {
                return None;
            }
            sign = Some(-1.0);
            has_parenthesis = true;
            rest = s;
        } else if let Some(s) = rest.strip_prefix('%') {
            if has_percentage {
                return None;
            }
            has_percentage = true;
            rest = s;
        } else if let Some(s) = currencies.iter().find_map(|c| rest.strip_prefix(c)) {
            if has_currency {
                return None;
            }
            has_currency = true;
            rest = s;
        } else {
            break;
        }
    }
    if let Some(s) = rest.strip_suffix('%') {
        if has_percentage {
            return None;
        }
        has_percentage = true;
        rest = s.trim_end();
    }
    if has_parenthesis {
        rest = rest.strip_suffix(')')?.trim_end();
        if let Some(s) = rest.strip_suffix('%') {
            if has_percentage {
                return None;
            }
            has_percentage = true;
            rest = s.trim_end();
        }
    }
    let number = match rest.split_once(' ') {
        Some((whole, fraction)) => parse_unsigned(whole, locale)? + parse_fraction(fraction)?,
        None => parse_unsigned(rest, locale)?,
    };
    let number = number * sign.unwrap_or(1.0);
    Some(if has_percentage {
        number / 100.0
    } else {
        number
    })
}

fn parse_unsigned(text: &str, locale: &Locale) -> Option<f64> {
    if text.starts_with(['-', '+']) {
        return None;
    }
    let symbols = &locale.numbers.symbols;
    let decimal = symbols.decimal.chars().next().unwrap_or('.');
    let group = symbols.group.chars().next().unwrap_or(',');
    parse_number(text, decimal, group).ok().map(|(f, _)| f)
}

/// "1/2", with up to five digits in each side
fn parse_fraction(text: &str) -> Option<f64> {
    let (numerator, denominator) = text.split_once('/')?;
    let numerator = parse_digits(numerator, 5)?;
    let denominator = parse_digits(denominator, 5)?;
    (denominator != 0).then(|| numerator as f64 / denominator as f64)
}

/// An integer made of 1 to `maximum` digits and nothing else
fn parse_digits(text: &str, maximum: usize) -> Option<u32> {
    if text.is_empty() || text.len() > maximum || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A date, a time or both, as the serial number of the day (0 without a date)
/// and the fraction of the day.
pub(crate) fn parse_date_and_time(
    text: &str,
    locale: &Locale,
    date_system: DateSystem,
) -> Option<(i64, f64)> {
    let text = join_separators(text);
    let words: Vec<&str> = text.split(' ').collect();
    // The words that are the time
    let is_half = |word: Option<&&str>| word.is_some_and(|w| parse_half_day(w).is_some());
    let time_start = words.iter().position(|w| w.contains(':')).or_else(|| {
        (1..words.len())
            .find(|i| is_half(words.get(*i)))
            .map(|i| i - 1)
    });
    let Some(start) = time_start else {
        return Some((parse_date(&words, locale, date_system)?, 0.0));
    };
    let is_afternoon = words.get(start + 1).and_then(|w| parse_half_day(w));
    let end = start + if is_afternoon.is_some() { 2 } else { 1 };
    let seconds = parse_seconds(words[start], is_afternoon, locale)?;
    let day = match (&words[..start], &words[end..]) {
        ([], []) => 0,
        ([], date) | (date, []) => parse_date(date, locale, date_system)?,
        _ => return None,
    };
    // The times of 24 hours or more pass to the next days
    let days = (seconds / 86_400.0).floor();
    let day = day + days as i64;
    if day > MAXIMUM_DATE_SERIAL_NUMBER as i64 {
        return None;
    }
    Some((day, (seconds - days * 86_400.0) / 86_400.0))
}

/// The text without the spaces around "/", "-" and ":", and with one space at
/// most between words.
fn join_separators(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        let separators = ['/', '-', ':'];
        if !result.is_empty() && !result.ends_with(separators) && !word.starts_with(separators) {
            result.push(' ');
        }
        result.push_str(word);
    }
    result
}

/// Whether "AM" or "PM" is the afternoon. None if it is another text.
fn parse_half_day(text: &str) -> Option<bool> {
    if text.eq_ignore_ascii_case("pm") || text.eq_ignore_ascii_case("p") {
        Some(true)
    } else if text.eq_ignore_ascii_case("am") || text.eq_ignore_ascii_case("a") {
        Some(false)
    } else {
        None
    }
}

/// The seconds of "10:30", "10:30:15.5", "30:15.5" (minutes and seconds) or, if
/// it is known to be in the morning or in the afternoon, "10".
fn parse_seconds(text: &str, is_afternoon: Option<bool>, locale: &Locale) -> Option<f64> {
    let decimal = locale.numbers.symbols.decimal.as_str();
    let (text, fraction, has_fraction) = match text.split_once(decimal) {
        Some((text, digits)) if digits.bytes().all(|b| b.is_ascii_digit()) => {
            (text, parse_finite_number(&format!("0.{digits}0"))?, true)
        }
        Some(_) => return None,
        None => (text, 0.0, false),
    };
    let parts: Vec<&str> = text.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [hours] if is_afternoon.is_some() && !has_fraction => (*hours, "0", "0"),
        // "10:" are ten hours
        [hours, ""] if !has_fraction => (*hours, "0", "0"),
        [minutes, seconds] if has_fraction => ("0", *minutes, *seconds),
        [hours, minutes] => (*hours, *minutes, "0"),
        [hours, minutes, seconds] => (*hours, *minutes, *seconds),
        _ => return None,
    };
    let mut hours = parse_digits(hours, MAXIMUM_HOUR_DIGITS)?;
    let minutes = parse_digits(minutes, MAXIMUM_HOUR_DIGITS)?;
    let seconds = parse_digits(seconds, MAXIMUM_HOUR_DIGITS)?;
    if let Some(is_afternoon) = is_afternoon {
        if hours > 12 {
            return None;
        }
        hours = hours % 12 + if is_afternoon { 12 } else { 0 };
    }
    Some((hours * 3600 + minutes * 60 + seconds) as f64 + fraction)
}

fn parse_date(words: &[&str], locale: &Locale, date_system: DateSystem) -> Option<i64> {
    let serial =
        |day: u32, month: u32, year: i32| ymd_to_serial(day, month, year, date_system).ok();
    let month_of = |name: &str| parse_month_name(name, locale);
    let digits = |text: &str| parse_digits(text, 4);
    let day_first = locale.dates.date_formats.short.starts_with('d');

    let parts: Vec<&str> = match words {
        [word] => word.split(['/', '-']).collect(),
        // "Feb 29, 2024"
        [month, day, year] if month_of(month).is_some() => {
            return serial(
                digits(day.strip_suffix(',')?)?,
                month_of(month)?,
                parse_year(year)?,
            );
        }
        // "29 Feb 2024", "29 Feb", "Feb 29" and "Feb 2024"
        [first, second] if month_of(first).is_some() || month_of(second).is_some() => {
            words.to_vec()
        }
        [_, month, _] if month_of(month).is_some() => words.to_vec(),
        _ => return None,
    };
    match parts.as_slice() {
        [year, month, day] if year.len() == 4 => {
            serial(digits(day)?, digits(month)?, parse_year(year)?)
        }
        [first, second, year] => {
            let year = parse_year(year)?;
            if let Some(month) = month_of(first) {
                serial(digits(second)?, month, year)
            } else if let Some(month) = month_of(second) {
                serial(digits(first)?, month, year)
            } else if day_first {
                serial(digits(first)?, digits(second)?, year)
            } else {
                serial(digits(second)?, digits(first)?, year)
            }
        }
        [first, second] => {
            let (day, month) = if let Some(month) = month_of(second) {
                (*first, month)
            } else if let Some(month) = month_of(first) {
                (*second, month)
            } else if day_first && second.len() < 4 {
                (*first, digits(second)?)
            } else {
                (*second, digits(first)?)
            };
            // The first day of a month, "Feb 2024"
            if day.len() == 4 {
                return serial(1, month, parse_year(day)?);
            }
            // A day of this year, "5 Jan"
            if let Some(date) = serial(digits(day)?, month, current_year()?) {
                return Some(date);
            }
            // If there is no such day it is a month and a year, "1/32"
            let month = month_of(first).or_else(|| digits(first))?;
            serial(1, month, parse_year(second)?)
        }
        _ => None,
    }
}

fn parse_month_name(name: &str, locale: &Locale) -> Option<u32> {
    const ENGLISH: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let name = name.trim_end_matches('.').to_lowercase();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let is_name = |month: &String| month.trim_end_matches('.').to_lowercase() == name;
    let dates = &locale.dates;
    let position = dates
        .months_short
        .iter()
        .position(is_name)
        .or_else(|| dates.months.iter().position(is_name))
        .or_else(|| {
            ENGLISH
                .iter()
                .position(|month| *month == name || month[..3] == name)
        })
        .or((name == "sept").then_some(8))?;
    Some(position as u32 + 1)
}

/// The years of one or two digits are from 1930 to 2029
fn parse_year(text: &str) -> Option<i32> {
    let year = parse_digits(text, 4)? as i32;
    match (text.len(), year) {
        (1 | 2, 0..=29) => Some(2000 + year),
        (1 | 2, _) => Some(1900 + year),
        (4, _) => Some(year),
        _ => None,
    }
}

fn current_year() -> Option<i32> {
    DateTime::from_timestamp_millis(get_milliseconds_since_epoch()).map(|now| now.year())
}
