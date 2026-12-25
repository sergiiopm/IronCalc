#![allow(clippy::unwrap_used)]

use crate::mock_time;
use crate::test::util::new_empty_model;
use crate::Model;

/// 25 June 2026
const TODAY: i64 = 1_782_345_600_000;

fn check(cases: &[(&str, &str)]) {
    mock_time::set_mock_time(TODAY);
    let mut model = new_empty_model();
    for (row, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("A{}", row + 1), formula);
    }
    model.evaluate();
    for (row, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", row + 1)),
            *expected,
            "{formula}"
        );
    }
}

#[test]
fn amounts() {
    check(&[
        (r#"=VALUE("(5)")"#, "-5"),
        (r#"=VALUE("(1,234.5)")"#, "-1234.5"),
        (r#"=VALUE("($5)")"#, "-5"),
        (r#"=VALUE("$(5)")"#, "-5"),
        (r#"=VALUE("- 5")"#, "-5"),
        (r#"=VALUE("+ 5")"#, "5"),
        (r#"=VALUE("%5")"#, "0.05"),
        (r#"=VALUE("(5%)")"#, "-0.05"),
        (r#"=VALUE("(5)%")"#, "-0.05"),
        (r#"="(5)"+1"#, "-4"),
        (r#"=VALUE("(-5)")"#, "#VALUE!"),
        (r#"=VALUE("--5")"#, "#VALUE!"),
        (r#"=VALUE("5-")"#, "#VALUE!"),
        (r#"=VALUE("(5")"#, "#VALUE!"),
        (r#"=VALUE("5 6")"#, "#VALUE!"),
        (r#"=VALUE("12,34,567")"#, "#VALUE!"),
        (r#"=VALUE("")"#, "#VALUE!"),
    ]);
}

#[test]
fn fractions() {
    check(&[
        (r#"=VALUE("1 1/2")"#, "1.5"),
        (r#"=VALUE("-1 1/2")"#, "-1.5"),
        (r#"=VALUE("(1 1/2)")"#, "-1.5"),
        (r#"=VALUE("1 1/2%")"#, "0.015"),
        (r#"=VALUE("2 5/2")"#, "4.5"),
        (r#"=VALUE("1,234 1/2")"#, "1234.5"),
        (r#"=VALUE("1 1/0")"#, "#VALUE!"),
        (r#"=VALUE("1  1/2")"#, "#VALUE!"),
        (r#"=VALUE("1 123456/7")"#, "#VALUE!"),
    ]);
}

#[test]
fn times() {
    check(&[
        (r#"=VALUE("12:00")"#, "0.5"),
        (r#"=VALUE("6:00 PM")"#, "0.75"),
        (r#"=VALUE("6 PM")"#, "0.75"),
        (r#"=VALUE("36:00")"#, "1.5"),
        (r#"=VALUE("10:120")"#, "0.5"),
        (r#"=VALUE("12:")"#, "0.5"),
        (r#"=VALUE("0:00 PM")"#, "0.5"),
        (r#"=ROUND(VALUE("10:30.5")*86400,3)"#, "630.5"),
        (r#"=DATEVALUE("36:00")"#, "1"),
        (r#"=TIMEVALUE("36:00")"#, "0.5"),
        (r#"=VALUE("13:00 PM")"#, "#VALUE!"),
        (r#"=VALUE("6PM")"#, "#VALUE!"),
        (r#"=VALUE("10000:00")"#, "#VALUE!"),
        (r#"=VALUE("-10:30")"#, "#VALUE!"),
    ]);
}

#[test]
fn dates() {
    check(&[
        (r#"=VALUE("29-Feb-2024")"#, "45351"),
        (r#"=VALUE("29 february 2024")"#, "45351"),
        (r#"=VALUE("Feb 29, 2024")"#, "45351"),
        (r#"=VALUE("Sept 5, 2024")"#, "45540"),
        (r#"=VALUE("Feb 2024")"#, "45323"),
        (r#"=VALUE("2/2024")"#, "45323"),
        (r#"=VALUE("1/2/3")"#, "37623"),
        (r#"=VALUE("1-2/2024")"#, "45293"),
        (r#"=VALUE("2/29/2024 12:00")"#, "45351.5"),
        (r#"=VALUE("12:00 2024-02-29")"#, "45351.5"),
        (r#"=VALUE("2/29/2024 36:00")"#, "45352.5"),
        (r#"=DATEVALUE("29 Feb 2024 12:00")"#, "45351"),
        (r#"=TIMEVALUE("29 Feb 2024 12:00")"#, "0.5"),
        (r#"=TIMEVALUE("2/29/2024")"#, "0"),
        (r#"=MONTH("29 Feb 2024 12:00")"#, "2"),
        (r#"=VALUE(" 29 Feb 2024 ")"#, "45351"),
        (r#"=DATEVALUE(" 2/29/2024 ")"#, "45351"),
        (r#"=MONTH(" 2/29/2024 ")"#, "#VALUE!"),
        (r#"=" 12:00 "+0"#, "#VALUE!"),
        (r#"=VALUE("Feb 29 2024")"#, "#VALUE!"),
        (r#"=VALUE("Mar 5 24")"#, "#VALUE!"),
        (r#"=VALUE("13/2024")"#, "#VALUE!"),
        (r#"=VALUE("2024/02")"#, "#VALUE!"),
        (r#"=VALUE("Room 5")"#, "#VALUE!"),
    ]);
}

#[test]
fn dates_without_a_year_are_of_this_year() {
    check(&[
        (r#"=VALUE("1/2")"#, "46024"),
        (r#"=VALUE("5 Jan")"#, "46027"),
        (r#"=VALUE("Jan-05")"#, "46027"),
        (r#"=VALUE("2-Feb 12:00")"#, "46055.5"),
        // 2026 has no 29 February: February of 2029
        (r#"=VALUE("2/29")"#, "47150"),
        (r#"=VALUE("Feb-29")"#, "47150"),
        (r#"=VALUE("1/32")"#, "11689"),
        (r#"=VALUE("29-Feb")"#, "#VALUE!"),
        (r#"=VALUE("29/2")"#, "#VALUE!"),
    ]);
}

#[test]
fn texts_in_the_locale() {
    mock_time::set_mock_time(TODAY);
    let mut model = Model::new_empty("model", "es", "UTC", "en").unwrap();
    model._set("A1", r#"=VALUE("1.234,5")"#);
    model._set("A2", r#"=VALUE("1.234")"#);
    model._set("A3", r#"=VALUE("2/1")"#);
    model._set("A4", r#"=VALUE("5 enero 2024")"#);
    model._set("A5", r#"=VALUE("5 ene 2024")"#);
    model._set("A6", r#"=VALUE("(1,5)")"#);
    model.evaluate();
    assert_eq!(model._get_text("A1"), "1234,5");
    assert_eq!(model._get_text("A2"), "1234");
    assert_eq!(model._get_text("A3"), "46024");
    assert_eq!(model._get_text("A4"), "45296");
    assert_eq!(model._get_text("A5"), "45296");
    assert_eq!(model._get_text("A6"), "-1,5");
}
