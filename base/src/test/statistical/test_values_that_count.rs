#![allow(clippy::unwrap_used)]

//! Which values count in the functions that take any number of arguments: not
//! the same in a reference, in an array and as an argument. All the expected
//! values are the ones Excel gives.

use crate::test::util::new_empty_model;

/// B1 is empty, B2 is the text "5", B3 is TRUE and B4 is 6
#[track_caller]
fn check(formulas: &[(&str, &str)]) {
    let mut model = new_empty_model();
    model._set("B2", "'5");
    model._set("B3", "TRUE");
    model._set("B4", "6");
    for (index, (formula, _)) in formulas.iter().enumerate() {
        model._set(&format!("D{}", index + 1), &format!("={formula}"));
    }
    model.evaluate();
    for (index, (formula, expected)) in formulas.iter().enumerate() {
        let value = model._get_text(&format!("D{}", index + 1));
        assert_eq!(value, *expected, "{formula}");
    }
}

#[test]
fn only_numbers_count_in_arrays() {
    check(&[
        // What IF gives for the rows that are not chosen is FALSE
        ("AVERAGE(IF({1,0,1},{3,4,5}))", "4"),
        ("MEDIAN(IF({1,0,1},{3,4,5}))", "4"),
        ("COUNT(IF({1,0,1},{3,4,5}))", "2"),
        ("PRODUCT(IF({1,0,1},{3,4,5}))", "15"),
        ("GEOMEAN(IF({1,0,1},{2,4,8}))", "4"),
        ("STDEV.S(IF({1,0,1},{3,4,5}))", "1.414213562"),
        (r#"AVERAGE({TRUE,"3","x",4})"#, "4"),
        (r#"COUNT({TRUE,"3","x",4})"#, "1"),
        (r#"SUMSQ({TRUE,"3","x",4})"#, "16"),
        ("AVERAGE({TRUE})", "#DIV/0!"),
        ("MEDIAN({TRUE})", "#NUM!"),
        ("NPV(0.1,{1,TRUE,3})", "$3.39"),
        // AVERAGEA counts the texts too, but not the booleans
        (r#"AVERAGEA({TRUE,FALSE,"3","x",4})"#, "1.333333333"),
        (r#"MINA({"x",4})"#, "4"),
        (r#"MAXA({TRUE,-4})"#, "-4"),
    ]);
}

#[test]
fn a_value_as_an_argument_is_converted() {
    check(&[
        (r#"AVERAGE(2,"3",TRUE)"#, "2"),
        (r#"STDEV.S(2,"3",TRUE)"#, "1"),
        (r#"VAR.P(1,TRUE,4)"#, "2"),
        (r#"VARA(1,TRUE,4)"#, "3"),
        (r#"DEVSQ(1,"3")"#, "2"),
        (r#"AVEDEV(1,"3")"#, "1"),
        (r#"SUMSQ(TRUE,"3")"#, "10"),
        (r#"STDEV.S(1,"x",3)"#, "#VALUE!"),
        (r#"SUMSQ(1,"x")"#, "#VALUE!"),
        (r#"COUNT("5",TRUE,"x")"#, "2"),
        (r#"NPV(0.1,1,"2",3)"#, "$4.82"),
    ]);
}

#[test]
fn an_argument_left_out_is_zero() {
    check(&[
        ("AVERAGE(2,,4)", "2"),
        ("COUNT(2,,4)", "3"),
        ("MEDIAN(2,,4)", "2"),
        ("MINA(2,,4)", "0"),
        ("NPV(0.1,1,,3)", "$3.16"),
        // but not here
        ("PRODUCT(2,,4)", "8"),
    ]);
}

#[test]
fn a_reference_to_a_cell_is_like_a_range() {
    check(&[
        ("AVERAGE(2,B2,B3)", "2"),
        ("COUNT(2,B2,B3)", "1"),
        ("STDEVA(2,B2)", "1.414213562"),
        ("VARPA(1,B3,4)", "2"),
        ("MINA(2,B2)", "0"),
        ("MAXA(B1)", "0"),
        ("MAXA(B3)", "1"),
        ("STDEVPA(B1:B4)", "2.624669291"),
        // however the reference is given
        ("SUM(2,INDEX(B1:B4,2))", "2"),
        ("AVERAGE(2,INDEX(B1:B4,3))", "2"),
        ("SUM(2,IF(TRUE,B2,1))", "2"),
        ("AVERAGE(2,OFFSET(B2,0,0))", "2"),
        // and in a union
        ("AVERAGEA(2,(B2:B3,B4))", "2.25"),
        ("SUMSQ((B2:B3,B4))", "36"),
    ]);
}

#[test]
fn if_gives_a_reference() {
    check(&[
        ("ROW(IF(TRUE,B4))", "4"),
        ("ISREF(IF(TRUE,B4,5))", "TRUE"),
        ("ISREF(IF(FALSE,B4,5))", "FALSE"),
        ("SUM(IF(TRUE,B1,5):B4)", "6"),
    ]);
}
