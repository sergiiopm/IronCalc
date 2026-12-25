#![allow(clippy::panic)]

use std::collections::HashMap;

use crate::expressions::{
    parser::{
        static_analysis::add_implicit_intersection,
        stringify::to_excel_string,
        tests::utils::{new_parser, to_english_localized_string},
    },
    types::CellReferenceRC,
};

/// What Excel makes of the formula when it is not an array formula: this is
/// its `Range.Formula2` after setting `Range.Formula`. And writing it back
/// gives the formula of the file.
fn check(cases: &[(&str, &str)]) {
    let mut parser = new_parser(vec!["Sheet1".to_string()], vec![], HashMap::new());
    let cell = CellReferenceRC {
        sheet: "Sheet1".to_string(),
        row: 20,
        column: 30,
    };
    for (formula, expected) in cases {
        let mut node = parser.parse(formula, &cell);
        add_implicit_intersection(&mut node, true);
        assert_eq!(&to_english_localized_string(&node, &cell), expected);
        assert_eq!(&to_excel_string(&node, &cell), formula);
    }
}

/// Formulas without any `@`
fn check_same(cases: &[&str]) {
    let cases: Vec<(&str, &str)> = cases.iter().map(|formula| (*formula, *formula)).collect();
    check(&cases);
}

#[test]
fn arguments_that_take_arrays() {
    check_same(&[
        "SUMPRODUCT(1/COUNTIF(A1:A6,A1:A6))",
        r#"SUMPRODUCT((A1:A6<>"")/COUNTIF(A1:A6,A1:A6&""))"#,
        "SUMPRODUCT((MONTH(A1:A6)=1)*B1:B6)",
        r#"SUMPRODUCT(--ISNUMBER(SEARCH("s",A1:A6)))"#,
        r#"SUMPRODUCT(SUBTOTAL(3,OFFSET(A2,ROW(A2:A6)-ROW(A2),0))*(A2:A6="Norte"))"#,
        "SUMPRODUCT(SMALL(A1:A6,B1:B2))",
        "SUMPRODUCT(MATCH(A1:A6,A1:A6,0))",
        "SUMPRODUCT(SUMIFS(B1:B6,A1:A6,A2:A3))",
        "SUMPRODUCT(LOOKUP(A1:A3,A1:A6))",
        "LOOKUP(2,1/(LEN(A1:A6)=5),B1:B6)",
        "MAX(INDEX(ABS(A1:A3),0))",
        r#"MATCH(1,INDEX((A2:A6="Sur")*(B2:B6=4),0),0)"#,
        "CORREL(ABS(A1:A6),B1:B6)",
        "FORECAST(1,ABS(A1:A6),B1:B6)",
        "SUMX2MY2(ABS(A1:A3),B1:B3)",
        "ROWS(ABS(A1:A6))",
    ]);
    check(&[(
        "_xlfn.AGGREGATE(14,6,B2:B6/(LEN(A2:A6)=5),1)",
        "AGGREGATE(14,6,B2:B6/(LEN(A2:A6)=5),1)",
    )]);
}

#[test]
fn arguments_that_take_ranges() {
    check(&[
        ("SUM(A1:A3)", "SUM(A1:A3)"),
        ("SUM(A1:A3*B1:B3)", "SUM(@A1:A3*@B1:B3)"),
        ("SUM(-A1:A3)", "SUM(-@A1:A3)"),
        ("SUM(A1:A3*{1,2})", "SUM(@A1:A3*{1,2})"),
        ("AND(A1:A3>0)", "AND(@A1:A3>0)"),
        ("MEDIAN(ABS(A1:A6))", "MEDIAN(ABS(@A1:A6))"),
        ("PERCENTILE(ABS(A1:A6),0.5)", "PERCENTILE(ABS(@A1:A6),0.5)"),
        ("VLOOKUP(5,ABS(A1:A6),1,0)", "VLOOKUP(5,ABS(@A1:A6),1,0)"),
        (r#"MATCH("a",A1:A6&"",0)"#, r#"MATCH("a",@A1:A6&"",0)"#),
        (
            r#"INDEX(A1:A6,MATCH(1,(A1:A6="Sur")*(B1:B6=4),0))"#,
            r#"@INDEX(A1:A6,MATCH(1,(@A1:A6="Sur")*(@B1:B6=4),0))"#,
        ),
    ]);
}

#[test]
fn ranges_inside_of_arrays() {
    check(&[
        (
            "SUMPRODUCT(MAX((A2:A6=1)*B2:B6))",
            "SUMPRODUCT(MAX((A2:A6=1)*B2:B6))",
        ),
        (
            "SUMPRODUCT(MAX(ABS(A1:A3)))",
            "SUMPRODUCT(MAX(ABS(@A1:A3)))",
        ),
    ]);
}

#[test]
fn single_values_inside_of_arrays() {
    check(&[
        (
            "SUMPRODUCT(IF(A2:A6>5,A2:A6,0))",
            "SUMPRODUCT(IF(@A2:A6>5,A2:A6,0))",
        ),
        (
            "SUMPRODUCT(IFERROR(1/A1:A9,0))",
            "SUMPRODUCT(IFERROR(1/@A1:A9,0))",
        ),
        (
            "SUMPRODUCT(VLOOKUP(A2:A3,A1:C6,2,0))",
            "SUMPRODUCT(VLOOKUP(@A2:A3,A1:C6,2,0))",
        ),
        (
            "SUMPRODUCT(INDEX(A1:A6,B1:B2))",
            "SUMPRODUCT(INDEX(A1:A6,@B1:B2))",
        ),
        (
            "SUMPRODUCT(TRANSPOSE(A1:A3)*1)",
            "SUMPRODUCT(TRANSPOSE(@A1:A3)*1)",
        ),
    ]);
}

#[test]
fn single_values() {
    check(&[
        ("VLOOKUP(A1:A6,A1:B6,2,0)", "VLOOKUP(@A1:A6,A1:B6,2,0)"),
        ("MATCH(A1:A6,A1:A6,0)", "MATCH(@A1:A6,A1:A6,0)"),
        ("LOOKUP(A1:A6,A1:A6)", "LOOKUP(@A1:A6,A1:A6)"),
        ("SUMIF(A1:A6,A1:A6,B1:B6)", "SUMIF(A1:A6,@A1:A6,B1:B6)"),
        ("SUMIFS(B1:B6,A1:A6,A1:A6)", "SUMIFS(B1:B6,A1:A6,@A1:A6)"),
        ("COUNTIFS(A1:A6,A1:A6)", "COUNTIFS(A1:A6,@A1:A6)"),
        ("SIN(A1:A3+1)", "SIN(@A1:A3+1)"),
    ]);
}

#[test]
fn first_cell_and_holidays() {
    check_same(&[
        "N(A1:A3)",
        "T(A1:A3)",
        "NETWORKDAYS(45292,45351,A1:A3)",
        "WORKDAY(45292,5,A1:A3)",
        "WORKDAY.INTL(45292,5,11,A1:A3)",
    ]);
}
