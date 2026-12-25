#![allow(clippy::unwrap_used)]

//! All the expected values are the ones TEXT gives in Excel.

use crate::{
    formatter::format::{format_number, format_text},
    locale::get_default_locale,
    types::DateSystem,
};

#[track_caller]
fn check(cases: &[(f64, &str, &str)]) {
    for (value, format, expected) in cases {
        let formatted =
            format_number(*value, format, get_default_locale(), DateSystem::Excel1900).text;
        assert_eq!(formatted, *expected, "{value} as {format}");
    }
}

#[test]
fn placeholders() {
    check(&[
        (2.5, "# ?/?", "2 1/2"),
        (0.3333, "# ?/?", " 1/3"),
        (-1.75, "# ?/?", "-1 3/4"),
        (1234.5678, "# ??/??", "1234 46/81"),
        (2.5, "# ??/??", "2  1/2 "),
        (2.5, "00 00/00", "02 01/02"),
        (2.5, "# ?? / ??", "2  1 / 2 "),
        (12345.25, "#,##0 0/0", "12,345 1/4"),
        (12.5, "0\"-\"0/0", "12-1/2"),
        (2.5, "0 0 0/0", "0 2 1/2"),
        (2.5, "$# ?/? \"kg\"", "$2 1/2 kg"),
        (-1.75, "# ?/?;(# ?/?)", "(1 3/4)"),
        (0.025, "# ?/?%", "2 1/2%"),
    ]);
}

#[test]
fn without_integer_part() {
    check(&[
        (2.5, "?/?", "5/2"),
        (-1.75, "0/0", "-7/4"),
        (0.0, "?/?", "0/1"),
        (0.04, "??/??", " 1/25"),
        (123456789.5, "?/?", "246913579/2"),
    ]);
}

#[test]
fn an_integer_leaves_the_place_of_the_fraction() {
    check(&[
        (12.0, "# ?/?", "12    "),
        (0.0, "# ??/??", "0      "),
        (12.0, "# ??/100", "12       "),
        (12.0, "# #/#", "12"),
        (12.0, "# 0/0", "12 0/1"),
        (0.0, "# 0/0", "0/1"),
        (0.5, "# #/#", "1/2"),
        (0.999, "# ?/?", "1    "),
    ]);
}

#[test]
fn fixed_denominator() {
    check(&[
        (2.5, "# ?/8", "2 4/8"),
        (0.3333, "# ??/16", "  5/16"),
        (-1.75, "# ?/2", "-2    "),
        (12.0, "?/4", "48/4"),
        (0.5, "?/123", "62/123"),
    ]);
}

#[test]
fn the_fraction_is_a_convergent() {
    let pi = std::f64::consts::PI;
    check(&[
        (pi, "# ?/?", "3 1/7"),
        // 14/99 is closer
        (pi, "# ??/??", "3  1/7 "),
        (pi, "# ???/???", "3  16/113"),
        (pi, "# ?????/?????", "3 14093/99532"),
        (0.94, "# ?/?", "1    "),
        (0.0051, "# ??/??", "0      "),
        (0.87, "# ??/??", " 67/77"),
        (99.99, "# ??/??", "99 98/99"),
        (0.999, "# ???/???", " 998/999"),
        (0.6789, "# ???/???", "  74/109"),
        (0.142857, "# ?????/?????", "     1/7    "),
    ]);
}

#[test]
fn not_a_fraction() {
    check(&[
        (2.5, "0.0?/?", "#VALUE!"),
        (2.5, "0/0/0", "#VALUE!"),
        (2.5, "0\"/\"0", "0/3"),
    ]);
}

#[test]
fn sections() {
    check(&[
        // An empty section shows nothing
        (-2.5, "0;", ""),
        (0.0, "0;;", ""),
        (2.5, "", ""),
        (-2.5, "", "-"),
        (-2.5, "\"a\"", "-a"),
        // The section for texts is not for numbers
        (2.5, "@", "2.5"),
        (-2.5, "@ \"x\"", "-2.5"),
        (1e15, "@", "1E+15"),
        (-2.5, "0;-0;0;\"t\"@", "-3"),
        (2.5, "General \"x\"", "2.5 x"),
        (-5.0, "\"x\"General", "-x5"),
        // The sign is not shown if the section is only for negative numbers
        (-5.0, "[>100]\"big\";\"small\"", "-small"),
        (-5.0, "[<0]0", "5"),
    ]);
}

#[test]
fn texts() {
    for (value, format, expected) in [
        ("abc", "@@", "abcabc"),
        ("abc", "\"a\"@", "aabc"),
        ("abc", "0;-0;0;\"t:\"@", "t:abc"),
        ("abc", ";;;", ""),
        ("abc", "0;;;", ""),
        ("abc", "0.00", "abc"),
        ("abc", "General \"x\"", "abc"),
        ("abc", "", "abc"),
        ("abc", "[Reed]0", "#VALUE!"),
    ] {
        assert_eq!(
            format_text(value, format).text,
            expected,
            "{value} as {format}"
        );
    }
}

#[test]
fn not_a_date() {
    let last = 2_958_465.0;
    check(&[
        (-0.5, "hh:mm", "#VALUE!"),
        (-0.5, "[h]:mm", "#VALUE!"),
        (last + 1.0, "hh:mm", "#VALUE!"),
        (1e15, "[mm]:ss", "#VALUE!"),
        (last, "yyyy-mm-dd hh:mm", "9999-12-31 00:00"),
        (0.0, "hh:mm", "00:00"),
    ]);
}
