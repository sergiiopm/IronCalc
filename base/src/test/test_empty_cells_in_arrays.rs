#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;

/// B3 is empty. All the values are the ones of Excel.
#[test]
fn functions_that_choose_give_zero_for_empty_cells() {
    let cases = [
        ("=MIN(IF(A1:A3=\"x\",B1:B3))", "0"),
        ("=AVERAGE(IF(A1:A3=\"x\",B1:B3))", "2"),
        ("=MEDIAN(IF(A1:A3=\"x\",B1:B3))", "2"),
        ("=COUNT(IF(A1:A3<>\"\",B1:B3))", "3"),
        ("=TEXTJOIN(\"|\",FALSE,IFERROR(B1:B3,\"e\"))", "4|6|0"),
        ("=TEXTJOIN(\"|\",FALSE,IFNA(B1:B3,\"e\"))", "4|6|0"),
        (
            "=TEXTJOIN(\"|\",FALSE,CHOOSE({1,2},A1:A3,B1:B3))",
            "x|4|y|6|x|0",
        ),
        (
            "=TEXTJOIN(\"|\",FALSE,SWITCH(A1:A3,\"x\",B1:B3,\"\"))",
            "4||0",
        ),
        (
            "=TEXTJOIN(\"|\",FALSE,IFS(A1:A3=\"x\",B1:B3,TRUE,\"\"))",
            "4||0",
        ),
        // These give the cells themselves
        ("=COUNT(IF(TRUE,B1:B3))", "2"),
        ("=AVERAGE(FILTER(B1:B3,A1:A3=\"x\"))", "4"),
        ("=TEXTJOIN(\"|\",FALSE,CHOOSE(2,A1:A3,B1:B3))", "4|6|"),
        ("=TEXTJOIN(\"|\",FALSE,TRANSPOSE(B1:B3))", "4|6|"),
    ];
    let mut model = new_empty_model();
    model._set("A1", "x");
    model._set("A2", "y");
    model._set("A3", "x");
    model._set("B1", "4");
    model._set("B2", "6");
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
