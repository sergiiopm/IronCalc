#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use regex_lite as regex;

use std::cmp::Ordering;

use crate::functions::collation::compare_texts;
use crate::functions::read_area::ReadArea;
use crate::{
    calc_result::CalcResult,
    cast::text_to_number,
    expressions::token::{get_error_by_english_name, Error},
    locale::Locale,
    number_format::compare_with_excel_precision,
    types::DateSystem,
};

/// The characters that make a pattern of a text. `~` takes the meaning off the
/// others.
pub(crate) const WILDCARDS: [char; 3] = ['*', '?', '~'];

fn error_sort_rank(e: &Error) -> u8 {
    match e {
        Error::NULL => 1,
        Error::DIV => 2,
        Error::VALUE => 3,
        Error::REF => 4,
        Error::NAME => 5,
        Error::NUM => 6,
        Error::NA => 7,
        _ => 8,
    }
}

// In Excel there are two ways of comparing cell values.
// The old school comparison valid in formulas like D3 < D4 or HLOOKUP,... cast empty cells into empty strings or 0
// For the new formulas like XLOOKUP or SORT an empty cell is always larger than anything else.

/// The comparison of the new lookup functions (XLOOKUP, XMATCH). An empty
/// cell or an omitted argument is a blank: it equals only another blank, and
/// it is larger than anything else. So `XLOOKUP(A1,…)` with A1 empty finds
/// only empty cells, not 0, FALSE or empty text, and `""` does not find an
/// empty cell. Everything else compares as in [`compare_values`].
pub(crate) fn compare_values_blanks_last(left: &CalcResult, right: &CalcResult) -> i32 {
    let is_blank =
        |value: &CalcResult| matches!(value, CalcResult::EmptyCell | CalcResult::EmptyArg);
    match (is_blank(left), is_blank(right)) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => -1,
        (false, false) => compare_values(left, right),
    }
}

/// The comparison of the operators (`A1=B1`, `A1<B1`), that is also the one of
/// SWITCH: as [`compare_values`], but numbers are compared with 15 digits.
pub(crate) fn compare_operands(left: &CalcResult, right: &CalcResult) -> i32 {
    match (left, right) {
        (CalcResult::Number(left), CalcResult::Number(right)) => {
            compare_with_excel_precision(*left, *right) as i32
        }
        _ => compare_values(left, right),
    }
}

// ..., -2, -1, 0, 1, 2, ..., A-Z, FALSE, TRUE;
pub(crate) fn compare_values(left: &CalcResult, right: &CalcResult) -> i32 {
    match (left, right) {
        (CalcResult::Number(value1), CalcResult::Number(value2)) => {
            if value1 == value2 {
                return 0;
            }
            if value1 < value2 {
                return -1;
            }
            1
        }
        (CalcResult::Number(_value1), CalcResult::String(_value2)) => -1,
        (CalcResult::Number(_value1), CalcResult::Boolean(_value2)) => -1,
        (CalcResult::String(value1), CalcResult::String(value2)) => {
            match compare_texts(value1, value2) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        }
        (CalcResult::String(_value1), CalcResult::Boolean(_value2)) => -1,
        (CalcResult::Boolean(value1), CalcResult::Boolean(value2)) => {
            if value1 == value2 {
                return 0;
            }
            if *value1 {
                return 1;
            }
            -1
        }
        (CalcResult::EmptyCell, CalcResult::String(_value2)) => {
            compare_values(&CalcResult::String("".to_string()), right)
        }
        (CalcResult::String(_value1), CalcResult::EmptyCell) => {
            compare_values(left, &CalcResult::String("".to_string()))
        }
        (CalcResult::EmptyCell, CalcResult::Number(_value2)) => {
            compare_values(&CalcResult::Number(0.0), right)
        }
        (CalcResult::Number(_value1), CalcResult::EmptyCell) => {
            compare_values(left, &CalcResult::Number(0.0))
        }
        (CalcResult::EmptyCell, CalcResult::Boolean(_)) => {
            compare_values(&CalcResult::Boolean(false), right)
        }
        (CalcResult::Boolean(_), CalcResult::EmptyCell) => {
            compare_values(left, &CalcResult::Boolean(false))
        }
        (CalcResult::EmptyCell, CalcResult::EmptyCell) => 0,
        // Errors sort after everything else, ordered by Excel's canonical rank
        (CalcResult::Error { error: e1, .. }, CalcResult::Error { error: e2, .. }) => {
            let r1 = error_sort_rank(e1);
            let r2 = error_sort_rank(e2);
            if r1 < r2 {
                -1
            } else if r1 > r2 {
                1
            } else {
                0
            }
        }
        (CalcResult::Error { .. }, _) => 1,
        (_, CalcResult::Error { .. }) => -1,
        (_, _) => 1,
    }
}

/// We convert an Excel wildcard into a Rust (Perl family) regex
pub(crate) fn from_wildcard_to_regex(
    wildcard: &str,
    exact: bool,
) -> Result<regex::Regex, regex::Error> {
    // 1. Escape all
    let reg = &regex::escape(wildcard);

    // 2. We convert the escaped '?' into '.' (matches a single character)
    let reg = &reg.replace("\\?", ".");
    // 3. We convert the escaped '*' into '.*' (matches anything)
    let reg = &reg.replace("\\*", ".*");

    // 4. We send '\\~\\~' to '??' that is an unescaped regular expression, therefore cannot be in reg
    let reg = &reg.replace("\\~\\~", "??");

    // 5. If the escaped and converted '*' is preceded by '~' then it's a raw '*'
    let reg = &reg.replace("\\~.*", "\\*");
    // 6. If the escaped and converted '.' is preceded by '~' then it's a raw '?'
    let reg = &reg.replace("\\~.", "\\?");
    // '~' is used in Excel to escape any other character.
    //    So ~x goes to x (whatever x is)
    // 7. Remove all the others '\\~d' --> 'd'
    let reg = &reg.replace("\\~", "");
    // 8. Put back the '\\~\\~'  as '\\~'
    let reg = &reg.replace("??", "\\~");

    // And we have a valid Perl regex! (As Kim Kardashian said before me: "I know, right?")
    // The wildcards match line breaks too: that is what (?s) is for
    if exact {
        return regex::Regex::new(&format!("(?s)^{reg}$"));
    }
    regex::Regex::new(&format!("(?s){reg}"))
}

/// Matches a text against the regular expression of a wildcard. The regular
/// expression must come from a pattern in lower case.
pub(crate) fn result_matches_regex(calc_result: &CalcResult, reg: &regex::Regex) -> bool {
    match calc_result {
        CalcResult::String(s) => reg.is_match(&s.to_lowercase()),
        _ => false,
    }
}

/// The comparison that a criterion like ">=5" asks for.
#[derive(Clone, Copy, PartialEq)]
enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Comparison {
    /// Splits a criterion in its operator and the rest. A criterion without an
    /// operator is an equality.
    fn split(criterion: &str) -> (Comparison, &str) {
        // The order matters: "<" is also the beginning of "<=" and "<>"
        let operators = [
            ("<=", Comparison::LessOrEqual),
            (">=", Comparison::GreaterOrEqual),
            ("<>", Comparison::NotEqual),
            ("<", Comparison::Less),
            (">", Comparison::Greater),
            ("=", Comparison::Equal),
        ];
        for (operator, comparison) in operators {
            if let Some(rest) = criterion.strip_prefix(operator) {
                return (comparison, rest);
            }
        }
        (Comparison::Equal, criterion)
    }

    /// Whether the order of a value and the target is the one we want
    fn accepts(self, order: Ordering) -> bool {
        match self {
            Comparison::Equal => order == Ordering::Equal,
            Comparison::NotEqual => order != Ordering::Equal,
            Comparison::Less => order == Ordering::Less,
            Comparison::LessOrEqual => order != Ordering::Greater,
            Comparison::Greater => order == Ordering::Greater,
            Comparison::GreaterOrEqual => order != Ordering::Less,
        }
    }
}

/// The number that a text looks like: "7", " 7", "700%" and "$7" are 7.
fn text_as_number(text: &str, locale: &Locale, date_system: DateSystem) -> Option<f64> {
    // Most texts are not numbers, and this is much cheaper than parsing them
    if !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    text_to_number(text, locale, date_system)
}

/// Compares with a number. Only an equality takes texts that look like numbers:
/// "=7" matches the text "7" but ">5" and "<>7" do not.
fn number_criteria<'a>(
    comparison: Comparison,
    target: f64,
    locale: &'a Locale,
    date_system: DateSystem,
) -> Box<dyn Fn(&CalcResult) -> bool + 'a> {
    Box::new(move |x| match x {
        CalcResult::Number(f) => match comparison {
            Comparison::Equal => (f - target).abs() < f64::EPSILON,
            Comparison::NotEqual => (f - target).abs() >= f64::EPSILON,
            Comparison::Less => *f < target,
            Comparison::LessOrEqual => *f <= target,
            Comparison::Greater => *f > target,
            Comparison::GreaterOrEqual => *f >= target,
        },
        CalcResult::String(s) if comparison == Comparison::Equal => {
            text_as_number(s, locale, date_system)
                .is_some_and(|number| (number - target).abs() < f64::EPSILON)
        }
        _ => comparison == Comparison::NotEqual,
    })
}

/// Booleans only compare with booleans.
fn boolean_criteria(comparison: Comparison, target: bool) -> Box<dyn Fn(&CalcResult) -> bool> {
    Box::new(move |x| match x {
        CalcResult::Boolean(b) => comparison.accepts(b.cmp(&target)),
        _ => comparison == Comparison::NotEqual,
    })
}

/// Errors only compare with errors, in the order #NULL!, #DIV/0!, #VALUE!, ...
fn error_criteria(comparison: Comparison, target: Error) -> Box<dyn Fn(&CalcResult) -> bool> {
    Box::new(move |x| match x {
        CalcResult::Error { error, .. } => match comparison {
            Comparison::Equal => *error == target,
            Comparison::NotEqual => *error != target,
            _ => comparison.accepts(error_sort_rank(error).cmp(&error_sort_rank(&target))),
        },
        _ => comparison == Comparison::NotEqual,
    })
}

/// Texts only compare with texts, without case. The wildcards only count in "="
/// and "<>".
fn text_criteria<'a>(
    comparison: Comparison,
    target: &'a str,
) -> Box<dyn Fn(&CalcResult) -> bool + 'a> {
    let is_equality = matches!(comparison, Comparison::Equal | Comparison::NotEqual);
    if is_equality && target.contains(WILDCARDS) {
        let wanted = comparison == Comparison::Equal;
        return match from_wildcard_to_regex(&target.to_lowercase(), true) {
            Ok(reg) => Box::new(move |x| result_matches_regex(x, &reg) == wanted),
            Err(_) => Box::new(|_| false),
        };
    }
    let lower_case = target.to_lowercase();
    Box::new(move |x| match x {
        CalcResult::String(s) => match comparison {
            Comparison::Equal => s.to_lowercase() == lower_case,
            Comparison::NotEqual => s.to_lowercase() != lower_case,
            _ => comparison.accepts(compare_texts(s, target)),
        },
        _ => comparison == Comparison::NotEqual,
    })
}

/// Where the values that meet a criterion can be in an area, in order, if its
/// index can tell. Every value that meets it is there, but there can be others:
/// `build_criteria` is what decides.
pub(crate) fn criteria_candidates(
    value: &CalcResult,
    area: &ReadArea,
    locale: &Locale,
    date_system: DateSystem,
) -> Option<Vec<usize>> {
    if !area.is_kept() {
        return None;
    }
    let number = match value {
        CalcResult::Number(number) => *number,
        CalcResult::String(s) => {
            let (comparison, target) = Comparison::split(s);
            if comparison != Comparison::Equal || target.is_empty() {
                return None;
            }
            match text_to_number(target, locale, date_system) {
                Some(number) => number,
                None => {
                    let is_other = target.contains(WILDCARDS)
                        || target.to_lowercase().parse::<bool>().is_ok()
                        || get_error_by_english_name(target).is_some();
                    if is_other {
                        return None;
                    }
                    let found = area.texts(&target.to_lowercase());
                    return Some(found.iter().map(|(_, at)| *at as usize).collect());
                }
            }
        }
        _ => return None,
    };
    let (first, last) = (number - f64::EPSILON, number + f64::EPSILON);
    let texts = area.text_numbers_between(first, last, |text| {
        text_as_number(text, locale, date_system)
    });
    let mut found: Vec<usize> = area
        .numbers_between(first, last)
        .iter()
        .chain(texts)
        .map(|(_, at)| *at as usize)
        .collect();
    found.sort_unstable();
    Some(found)
}

/// This returns a function (closure) of signature fn(&CalcResult) -> bool
/// It is Boxed because it returns different closures, so the size cannot be known at compile time
/// The lifetime (a) of value has to be longer or equal to the lifetime of the returned closure
///
/// `locale` is used to recognise numbers and dates written in the criterion
/// (e.g. "<7/31/2023" or "<31/7/2023" depending on the locale's short date
/// format). This is what lets COUNTIF/SUMIF/AVERAGEIF (and the *IFS variants)
/// match date-serial cells with date-string criteria.
pub(crate) fn build_criteria<'a>(
    value: &'a CalcResult,
    locale: &'a Locale,
    date_system: DateSystem,
) -> Box<dyn Fn(&CalcResult) -> bool + 'a> {
    match value {
        CalcResult::String(s) => {
            let (comparison, target) = Comparison::split(s);
            if target.is_empty() {
                // "" matches blank cells and empty texts, "=" only blank cells
                // and "<>" everything but blank cells.
                let with_empty_texts = s.is_empty();
                return match comparison {
                    Comparison::Equal => Box::new(move |x| match x {
                        CalcResult::EmptyCell => true,
                        CalcResult::String(s) => with_empty_texts && s.is_empty(),
                        _ => false,
                    }),
                    Comparison::NotEqual => Box::new(|x| !matches!(x, CalcResult::EmptyCell)),
                    _ => Box::new(|_| false),
                };
            }
            if let Some(number) = text_to_number(target, locale, date_system) {
                number_criteria(comparison, number, locale, date_system)
            } else if let Ok(boolean) = target.to_lowercase().parse::<bool>() {
                boolean_criteria(comparison, boolean)
            } else if let Some(error) = get_error_by_english_name(target) {
                error_criteria(comparison, error)
            } else {
                text_criteria(comparison, target)
            }
        }
        CalcResult::Number(target) => {
            number_criteria(Comparison::Equal, *target, locale, date_system)
        }
        CalcResult::Boolean(b) => boolean_criteria(Comparison::Equal, *b),
        // An error will match an error (never a string that is an error)
        CalcResult::Error { error, .. } => error_criteria(Comparison::Equal, error.clone()),
        CalcResult::Range { .. }
        | CalcResult::Array(_)
        | CalcResult::Lambda(_)
        | CalcResult::Union(_) => Box::new(|_| false),
        // A blank criterion is the number zero, that does not match the text "0"
        CalcResult::EmptyCell | CalcResult::EmptyArg => Box::new(|x| match x {
            CalcResult::Number(f) => f.abs() < f64::EPSILON,
            _ => false,
        }),
    }
}
