#![allow(clippy::unwrap_used)]

//! The formulas that search the same range share what they read of it
//! (`functions/read_area.rs`). What each one gives has to be what it gives alone.

use crate::test::util::new_empty_model;
use crate::Model;

/// A column with values of every kind, some of them twice, and gaps.
const KEYS: [&str; 24] = [
    "7", "north", "North", "'7", "TRUE", "", "0", "ñu", "nu", "co-op", "coop", "7", "=1/0", "''",
    "a*b", "aXb", "Æsir", "aesir", "=\"\"", "=3+4", "1.5", "FALSE", "'1.5", "-2",
];

/// A model with 200 rows of data in A:D.
fn with_data(extra: &[(&str, &str)]) -> Model<'static> {
    let mut model = new_empty_model();
    for row in 1..=200_usize {
        let key = KEYS[(row * 7) % KEYS.len()];
        if !key.is_empty() {
            model._set(&format!("A{row}"), key);
        }
        model._set(&format!("B{row}"), &format!("{}", (row * 37) % 101));
        model._set(&format!("C{row}"), &format!("=B{row}*2+0.1"));
        model._set(&format!("D{row}"), &format!("{row}"));
    }
    // A row to search with HLOOKUP and MATCH
    for (column, key) in "ABCDEFGHIJKLMNOPQRSTUVWX".chars().zip(KEYS) {
        if !key.is_empty() {
            model._set(&format!("{column}301"), key);
        }
        model._set(&format!("{column}302"), &format!("{column}"));
    }
    for (cell, value) in extra {
        model._set(cell, value);
    }
    model
}

fn formulas() -> Vec<String> {
    let mut formulas = Vec::new();
    for target in [
        "7",
        "\"7\"",
        "\"NORTH\"",
        "TRUE",
        "FALSE",
        "0",
        "\"\"",
        "Z900",
        "\"Ñu\"",
        "\"nu\"",
        "\"CO-OP\"",
        "\"coop\"",
        "\"a*b\"",
        "\"a~*b\"",
        "\"aesir\"",
        "\"ÆSIR\"",
        "1.5",
        "-2",
        "99",
        "\"none\"",
    ] {
        for formula in [
            "VLOOKUP(@,A1:D200,4,FALSE)",
            "VLOOKUP(@,A:D,4,FALSE)",
            "VLOOKUP(@,B1:D200,3,TRUE)",
            "HLOOKUP(@,A301:X302,2,FALSE)",
            "MATCH(@,A1:A200,0)",
            "MATCH(@,A:A,0)",
            "MATCH(@,A301:X301,0)",
            "MATCH(@,D1:D200)",
            "XLOOKUP(@,A1:A200,D1:D200)",
            "XLOOKUP(@,A1:A200,D1:D200,\"no\",0,-1)",
            "XLOOKUP(@,A1:A200,D1:D200,\"no\",-1)",
            "XLOOKUP(@,A1:A200,D1:D200,\"no\",2)",
            "XMATCH(@,A1:A200)",
            "XMATCH(@,A1:A200,0,-1)",
            "COUNTIF(A1:A200,@)",
            "COUNTIF(A:A,@)",
            "COUNTIF(A1:D200,@)",
            "COUNTIF(A1:A200,\"=\"&@)",
            "COUNTIF(A1:A200,\"<>\"&@)",
            "COUNTIF(A1:A200,\">\"&@)",
            "SUMIF(A1:A200,@,C1:C200)",
            "SUMIF(A:A,@,C:C)",
            "SUMIF(A1:A200,@)",
            "AVERAGEIF(A1:A200,@,B1:B200)",
            "SUMIFS(C1:C200,A1:A200,@,B1:B200,\">50\")",
            "SUMIFS(C1:C200,B1:B200,\">50\",A1:A200,@)",
            "COUNTIFS(B1:B200,37,A1:A200,@)",
            "MAXIFS(D1:D200,A1:A200,@)",
        ] {
            formulas.push(format!("={}", formula.replace('@', target)));
        }
    }
    formulas
}

/// Every formula twice, so that also the first one that reads a range is compared
/// with one that finds it read.
fn together(extra: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let formulas = formulas();
    let mut model = with_data(extra);
    for (row, formula) in formulas.iter().enumerate() {
        model._set(&format!("AB{}", row + 1), formula);
        model._set(&format!("AC{}", row + 1), formula);
    }
    model.evaluate();
    let read = |column: &str, model: &Model| {
        (1..=formulas.len())
            .map(|row| model._get_text(&format!("{column}{row}")))
            .collect::<Vec<_>>()
    };
    (read("AB", &model), read("AC", &model))
}

fn alone(extra: &[(&str, &str)]) -> Vec<String> {
    let mut model = with_data(extra);
    formulas()
        .iter()
        .map(|formula| {
            model._set("AB1", formula);
            model.evaluate();
            model._get_text("AB1")
        })
        .collect()
}

fn assert_same(extra: &[(&str, &str)]) {
    let expected = alone(extra);
    let (first, second) = together(extra);
    for (index, formula) in formulas().iter().enumerate() {
        assert_eq!(first[index], expected[index], "{formula}");
        assert_eq!(second[index], expected[index], "{formula}, again");
    }
    // Not all of them are errors
    assert!(expected.iter().filter(|v| !v.starts_with('#')).count() > 300);
}

#[test]
fn lookups_of_the_same_range() {
    assert_same(&[]);
}

#[test]
fn lookups_of_the_same_range_with_dynamic_arrays() {
    // The array fills gaps of the column that is searched
    assert_same(&[("Z1", "=SEQUENCE(3)"), ("A205", "=SEQUENCE(4,1,7)")]);
}

#[test]
fn what_was_read_does_not_outlive_the_evaluation() {
    let mut model = with_data(&[]);
    for row in 1..=4 {
        model._set(&format!("F{row}"), "=VLOOKUP(\"new\",A1:D200,4,FALSE)");
        model._set(&format!("G{row}"), "=SUMIF(A1:A200,\"new\",D1:D200)");
    }
    model.evaluate();
    assert_eq!(model._get_text("F4"), "#N/A");
    assert_eq!(model._get_text("G4"), "0");
    model._set("A150", "new");
    model._set("D150", "31");
    model.evaluate();
    for row in 1..=4 {
        assert_eq!(model._get_text(&format!("F{row}")), "31");
        assert_eq!(model._get_text(&format!("G{row}")), "31");
    }
}

#[test]
fn an_array_that_spills_in_the_range_that_was_read() {
    let mut model = new_empty_model();
    for row in 1..=40 {
        model._set(&format!("B{row}"), &format!("{row}"));
    }
    // C1 to C4 go before the array and find the column without it
    for row in 1..=4 {
        model._set(&format!("C{row}"), "=COUNTIFS(B1:B40,\">20\",A1:A40,5)");
        model._set(&format!("D{row}"), "=MATCH(5,A1:A40,0)");
    }
    model._set("A25", "=SEQUENCE(3,1,D50)");
    model._set("D50", "=IF(COUNTIFS(B1:B40,\"<5\",A1:A40,5)=0,4,9)");
    model.evaluate();
    for row in 1..=4 {
        assert_eq!(model._get_text(&format!("C{row}")), "1");
        assert_eq!(model._get_text(&format!("D{row}")), "26");
    }
}

#[test]
fn a_formula_inside_the_range_that_it_searches() {
    // Only the ones that look at themselves are circular
    let mut model = new_empty_model();
    for row in 1..=30 {
        model._set(&format!("A{row}"), "x");
        model._set(&format!("B{row}"), &format!("{row}"));
    }
    model._set("A31", "y");
    for row in 1..=3 {
        model._set(&format!("D{row}"), "=SUMIFS(B1:B31,A1:A31,\"x\")");
    }
    model._set("B31", "=SUMIFS(B1:B31,A1:A31,\"x\")");
    model._set("B30", "=COUNTIF(B1:B31,1)");
    model.evaluate();
    let alone = model._get_text("D1");
    for row in 2..=3 {
        assert_eq!(model._get_text(&format!("D{row}")), alone);
    }
    assert_eq!(model._get_text("B30"), "#CIRC!");
}
