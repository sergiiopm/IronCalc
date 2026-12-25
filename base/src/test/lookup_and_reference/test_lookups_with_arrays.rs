#![allow(clippy::unwrap_used)]

//! Lookups in arrays that a formula works out, and lookups that give more than
//! one value. All the expected values are the ones Excel gives.

use crate::test::util::new_empty_model;
use crate::Model;

/// | Area  | Units | Price |
/// | North | 10    | 2     |
/// | South | 4     | 3.5   |
/// | East  | 15    | 1     |
fn new_model_with_table<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    for (row, values) in [
        ["Area", "Units", "Price"],
        ["North", "10", "2"],
        ["South", "4", "3.5"],
        ["East", "15", "1"],
    ]
    .iter()
    .enumerate()
    {
        for (column, value) in ["A", "B", "C"].iter().zip(values) {
            model._set(&format!("{column}{}", row + 1), value);
        }
    }
    model
}

#[track_caller]
fn check(formulas: &[(&str, &str)]) {
    let mut model = new_model_with_table();
    for (index, (formula, _)) in formulas.iter().enumerate() {
        model._set(&format!("H{}", 10 * index + 1), &format!("={formula}"));
    }
    model.evaluate();
    for (index, (formula, expected)) in formulas.iter().enumerate() {
        let value = model._get_text(&format!("H{}", 10 * index + 1));
        assert_eq!(value, *expected, "{formula}");
    }
}

#[test]
fn xlookup_in_arrays() {
    check(&[
        // Several conditions
        (r#"XLOOKUP(1,(A2:A4="South")*(B2:B4<5),C2:C4)"#, "3.5"),
        (
            r#"XLOOKUP(1,(A2:A4="South")*(B2:B4>5),C2:C4,"none")"#,
            "none",
        ),
        ("XLOOKUP(TRUE,B1:B4<5,A1:A4)", "South"),
        (r#"XLOOKUP("East",A2:A4,B2:B4*C2:C4)"#, "15"),
        (r#"XLOOKUP(3,{1,2,3},{"a","b","c"})"#, "c"),
        (r#"XLOOKUP(6,{1,3,5,7},{"a","b","c","d"},,-1,2)"#, "c"),
        (r#"XLOOKUP(6,{7,5,3,1},{"a","b","c","d"},,1,-2)"#, "a"),
        (r#"XLOOKUP("a","a",7)"#, "7"),
        ("XLOOKUP(4,B:B,A:A)", "South"),
    ]);
}

#[test]
fn xlookup_gives_a_whole_row_or_column() {
    check(&[
        (r#"ARRAYTOTEXT(XLOOKUP("South",A1:A4,B1:C4))"#, "4, 3.5"),
        (r#"ARRAYTOTEXT(XLOOKUP("Units",A1:C1,A2:C4))"#, "10, 4, 15"),
        (r#"SUM(XLOOKUP("South",A1:A4,B1:C4))"#, "7.5"),
        (r#"COLUMNS(XLOOKUP("South",A1:A4,B1:C4))"#, "2"),
        // In both directions
        (
            r#"XLOOKUP("South",A1:A4,XLOOKUP("Price",A1:C1,A1:C4))"#,
            "3.5",
        ),
        (
            r#"ARRAYTOTEXT(XLOOKUP("Area",A1,A1:C1))"#,
            "Area, Units, Price",
        ),
        // Only the first value for each one if several are looked up
        (
            r#"ARRAYTOTEXT(XLOOKUP({"South","North"},A1:A4,B1:C4))"#,
            "4, 10",
        ),
        // What is given if nothing is found can be a range
        (r#"SUM(XLOOKUP("West",A1:A4,B1:B4,B2:B3))"#, "14"),
    ]);
}

#[test]
fn xlookup_spills() {
    let mut model = new_model_with_table();
    model._set("E1", r#"=XLOOKUP("South",A1:A4,B1:C4)"#);
    model.evaluate();
    assert_eq!(model._get_text("E1"), "4");
    assert_eq!(model._get_text("F1"), "3.5");
}

#[test]
fn xlookup_gives_a_reference() {
    check(&[
        (r#"ISREF(XLOOKUP("South",A1:A4,B1:B4))"#, "TRUE"),
        (r#"ROW(XLOOKUP("South",A1:A4,B1:B4))"#, "3"),
        (r#"OFFSET(XLOOKUP("South",A1:A4,B1:B4),1,0)"#, "15"),
        (
            r#"SUM(XLOOKUP("North",A1:A4,B1:B4):XLOOKUP("East",A1:A4,B1:B4))"#,
            "29",
        ),
        // Not if it gives a value of an array
        (r#"ISREF(XLOOKUP("South",A1:A4,B1:B4&""))"#, "FALSE"),
    ]);
}

#[test]
fn xlookup_with_wrong_arguments() {
    check(&[
        ("XLOOKUP(4,B1:B4,A1:A3)", "#VALUE!"),
        ("XLOOKUP(4,B1:B4,A1:D1)", "#VALUE!"),
        ("XLOOKUP(4,A1:B4,A1:A4)", "#VALUE!"),
        ("XLOOKUP(4,B1:B4,A1:A4,,0,3)", "#VALUE!"),
        ("XLOOKUP(4,B1:B4,A1:A4,,2,2)", "#VALUE!"),
        ("XLOOKUP(4,B1:B4,NA())", "#N/A"),
    ]);
}

#[test]
fn choose_puts_columns_together() {
    check(&[
        (r#"VLOOKUP(4,CHOOSE({1,2},B1:B4,A1:A4),2,FALSE)"#, "South"),
        (r#"VLOOKUP(4,CHOOSE({1,2},B:B,A:A),2,FALSE)"#, "South"),
        ("SUM(CHOOSE({1,2},B2:B4,C2:C4))", "35.5"),
        (
            "ARRAYTOTEXT(CHOOSE({1,2},B2:B3,A2:A4))",
            "10, North, 4, South, #N/A, East",
        ),
        ("ARRAYTOTEXT(CHOOSE({1,2},5,B2:B3))", "5, 10, 5, 4"),
        ("ARRAYTOTEXT(CHOOSE({1;2},{1,2},{3,4}))", "1, 2, 3, 4"),
        (
            "ARRAYTOTEXT(CHOOSE({1,3},B2:B3,B2:B3))",
            "10, #VALUE!, 4, #VALUE!",
        ),
        // The shape is the one of all the arguments, also those not chosen
        ("ROWS(CHOOSE({1,2},B2,B3,B1:B4))", "4"),
        ("ISREF(CHOOSE(1,B2:B3,5))", "TRUE"),
    ]);
}

#[test]
fn match_in_descending_order() {
    check(&[
        ("MATCH(4,{9,7,5,3},-1)", "3"),
        ("MATCH(5,{9,7,5,3},-1)", "3"),
        ("MATCH(10,{9,7,5,3},-1)", "#N/A"),
        // It stops at the first smaller value
        ("MATCH(2,{5,3,1,4,2},-1)", "2"),
        ("MATCH(3,{1,3,5},-1)", "#N/A"),
        ("MATCH(1,{1,3,5},-1)", "1"),
        // Values of another type do not count
        (r#"MATCH(3,{5,4,"a",3},-1)"#, "4"),
        // There are no wildcards
        (r#"MATCH("b?",{"bc","ba"},-1)"#, "2"),
        // Any negative number is -1
        ("MATCH(5,{1,3,5},-2)", "#N/A"),
        ("MATCH(4,A1:B4,0)", "#N/A"),
    ]);
}

#[test]
fn index_with_one_number() {
    check(&[
        ("INDEX(B1:B4,3)", "4"),
        ("INDEX(A1:C1,3)", "Price"),
        // It is not enough for a reference with several rows and columns...
        ("INDEX(B1:C4,3)", "#REF!"),
        ("SUM(INDEX(B1:C4,3,0))", "7.5"),
        // ...although it is for an array
        ("ARRAYTOTEXT(INDEX({1,2;3,4},2))", "3, 4"),
    ]);
}
