#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;

fn check(cases: &[(&str, &str)]) {
    let mut model = new_empty_model();
    model.new_sheet();
    model.add_sheet("My sheet").unwrap();
    for row in 1..=6 {
        model._set(&format!("A{row}"), &row.to_string());
        model._set(&format!("B{row}"), &(10 * row).to_string());
    }
    for (row, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("D{}", row + 1), formula);
    }
    model.evaluate();
    for (row, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("D{}", row + 1)),
            *expected,
            "{formula}"
        );
    }
}

#[test]
fn offset_with_negative_sizes() {
    check(&[
        ("=SUM(OFFSET(A6,0,0,-3,1))", "15"),
        ("=SUM(OFFSET(B6,0,0,-3,-2))", "165"),
        ("=SUM(OFFSET(B1,0,0,3,-2))", "66"),
        ("=SUM(OFFSET(A2,0,0,-2.5,1))", "3"),
        ("=SUM(ROW(OFFSET(A5:A6,0,0,-2)))", "9"),
        ("=ROWS(OFFSET(A5:A6,0,0,-2))", "2"),
        ("=SUM(OFFSET(A2,0,0,-3,1))", "#REF!"),
        ("=SUM(OFFSET(A1,0,0,1,-2))", "#REF!"),
        ("=SUM(OFFSET(A1,0,0,0,1))", "#REF!"),
        ("=SUM(OFFSET(A1,0,0,0.5,1))", "#REF!"),
        ("=SUM(OFFSET(A3,0,0,0.5,1))", "5"),
        ("=SUM(OFFSET(A3,0,0,-0.5,1))", "5"),
    ]);
}

#[test]
fn offset_with_omitted_sizes() {
    check(&[
        ("=SUM(OFFSET(A1:A3,0,0,,1))", "6"),
        ("=COLUMNS(OFFSET(A1:B3,0,0,2,))", "2"),
        ("=SUM(OFFSET(A1:A3,0,1))", "60"),
    ]);
}

#[test]
fn rank() {
    check(&[
        ("=RANK(3,A1:A6)", "4"),
        ("=RANK(3,A1:A6,TRUE)", "3"),
        ("=RANK(3,(A1:A3,B1:B6))", "7"),
        ("=RANK.AVG(3,(A1:A3,A2:A6))", "4.5"),
        ("=RANK(3,A3)", "1"),
        ("=RANK(7,A1:A6)", "#N/A"),
        ("=RANK(7,A3)", "#N/A"),
        ("=RANK(7,Z1)", "#N/A"),
        ("=RANK(7,Z1:Z5)", "#N/A"),
    ]);
}

#[test]
fn sheet_and_cell_of_other_sheets() {
    check(&[
        ("=SHEET(Sheet2!A1)", "2"),
        ("=SHEET(Sheet2!A1:B2)", "2"),
        ("=SHEET((Sheet2!A1,Sheet2!B2))", "2"),
        ("=SHEET(\"Sheet2\")", "2"),
        ("=SHEET(\"nothing\")", "#N/A"),
        ("=SHEETS(Sheet2!A1)", "1"),
        ("=CELL(\"address\",B3)", "$B$3"),
        ("=CELL(\"address\",Sheet2!B3:C5)", "[model.xlsx]Sheet2!$B$3"),
        (
            "=CELL(\"address\",'My sheet'!B3)",
            "'[model.xlsx]My sheet'!$B$3",
        ),
    ]);
}
