#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;
use crate::types::{ArrayKind, Cell};

/// Whether each formula is stored as a dynamic array formula. A file says so
/// only for these. All the others, Excel reads as formulas from before dynamic
/// arrays and intersects their ranges.
fn check(formulas: &[(&str, bool)]) {
    let mut model = new_empty_model();
    for (index, (formula, _)) in formulas.iter().enumerate() {
        model._set(&format!("Z{}", index * 10 + 1), formula);
    }
    for (index, (formula, expected)) in formulas.iter().enumerate() {
        let cell = model
            .workbook
            .worksheet(0)
            .unwrap()
            .cell(index as i32 * 10 + 1, 26)
            .unwrap();
        let is_dynamic = matches!(
            *cell,
            Cell::ArrayFormula {
                kind: ArrayKind::Dynamic,
                ..
            }
        );
        assert_eq!(is_dynamic, *expected, "{formula}");
    }
}

#[test]
fn formulas_that_legacy_excel_works_out_in_the_same_way() {
    check(&[
        ("=SUM(A1:A3)", false),
        ("=A1+1", false),
        ("=SUM(@A1:A3)", false),
        ("=@A1:A3", false),
        ("=SUMPRODUCT(A1:A3*B1:B3)", false),
        ("=SUMPRODUCT(1/COUNTIF(A1:A3,A1:A3))", false),
        ("=VLOOKUP(A1,B1:C9,2,FALSE)", false),
        ("=SUMIFS(A1:A3,B1:B3,\">\"&C1)", false),
        ("=SUM(LARGE(A1:A9,{1,2,3}))", false),
    ]);
}

#[test]
fn formulas_that_legacy_excel_intersects() {
    check(&[
        ("=SUM(A1:A3*B1:B3)", true),
        ("=SUM(LEN(A1:A3))", true),
        ("=MAX(ABS(A1:A3))", true),
        ("=SUMPRODUCT(IF(A1:A3>1,1,0))", true),
        ("=SUM(COUNTIF(A1:A3,B1:B3))", true),
        ("=MATCH(1,(A1:A3=1)*(B1:B3=2),0)", true),
        ("=TEXTJOIN(\",\",TRUE,IF(A1:A3>1,B1:B3,\"\"))", true),
    ]);
}

#[test]
fn formulas_that_spill() {
    check(&[("=A1:A3", true), ("=UNIQUE(A1:A3)", true)]);
}
