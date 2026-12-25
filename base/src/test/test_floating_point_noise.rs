#![allow(clippy::unwrap_used)]

//! How Excel hides, or does not, the error of adding numbers that are not
//! exact. All the expected values are the ones Excel gives.

use crate::test::util::new_empty_model;

#[track_caller]
fn check(formulas: &[(&str, f64)]) {
    let mut model = new_empty_model();
    for (index, (formula, _)) in formulas.iter().enumerate() {
        model._set(&format!("A{}", index + 1), &format!("={formula}"));
    }
    model.evaluate();
    for (index, (formula, expected)) in formulas.iter().enumerate() {
        let value = model
            .get_cell_value_by_index(0, index as i32 + 1, 1)
            .unwrap();
        assert_eq!(
            value,
            crate::cell::CellValue::Number(*expected),
            "{formula}"
        );
    }
}

#[test]
fn the_last_addition_of_a_formula() {
    check(&[
        ("1.1-1-0.1", 0.0),
        ("-0.3+0.1*3", 0.0),
        ("77.1*850-65535", 0.0),
        ("3*(4/3-1)-1", 0.0),
        // From this size on it is not hidden
        ("1-(1-15*2^-53)", 0.0),
        ("1-(1-16*2^-53)", 1.7763568394002505e-15),
        ("1000.5-(1000.5-7*2^-43)", 0.0),
        ("1000.5-(1000.5-8*2^-43)", 9.094947017729282e-13),
        ("43.1-43.2+0.1", -1.4155343563970746e-15),
        ("1E-300-0", 1e-300),
        // Only if it is the last operation
        ("(1.1-1-0.1)*1", 8.326672684688674e-17),
        ("ABS(1.1-1-0.1)", 8.326672684688674e-17),
        ("1.1-1-0.1+0", 8.326672684688674e-17),
    ]);
}

#[test]
fn the_last_addition_of_sum_and_average() {
    check(&[
        ("SUM(1.1,-1,-0.1)*1E17", 0.0),
        ("SUM({1.1;-1;-0.1})*1E17", 0.0),
        ("AVERAGE(1.1,-1,-0.1)*1E17", 0.0),
        ("SUM(1E15,0.3,-1E15)", 0.0),
        ("SUM(1.1,-1,-0.1,0)*1E17", 8.326672684688674),
        ("SUM(1.1-1-0.1,0)*1E17", 8.326672684688674),
        ("SUMPRODUCT({1.1,-1,-0.1})*1E17", 8.326672684688674),
    ]);
}

#[test]
fn comparisons_have_15_digits() {
    let mut model = new_empty_model();
    for (index, (formula, expected)) in [
        ("0.1+0.2=0.3", "TRUE"),
        ("0.1+0.2>0.3", "FALSE"),
        ("1000000+1E-9=1000000", "TRUE"),
        ("1000000+6E-9=1000000", "FALSE"),
        ("SWITCH(1.1-1,0.1,TRUE,FALSE)", "TRUE"),
        // A small number is not zero
        ("0.1*3-0.3=0", "FALSE"),
        ("1E-17=0", "FALSE"),
        ("1E-17>0", "TRUE"),
        ("1E-20=2E-20", "FALSE"),
        // Lookups do not round
        ("ISNA(MATCH(0.1+0.2,{0.1,0.2,0.3},0))", "TRUE"),
        ("ISNA(XLOOKUP(1.1-1,{0.1,5},{1,2}))", "TRUE"),
        ("ISNA(VLOOKUP(1.1-1,{0.1,5},2,FALSE))", "TRUE"),
        ("MATCH(1.1-1,{0.1,5},1)=1", "TRUE"),
        ("ISNA(MATCH(0.1,{1.1,5}-1,1))", "TRUE"),
    ]
    .iter()
    .enumerate()
    {
        let cell = format!("A{}", index + 1);
        model._set(&cell, &format!("={formula}"));
        model.evaluate();
        assert_eq!(model._get_text(&cell), *expected, "{formula}");
    }
}

#[test]
fn int_has_15_digits() {
    check(&[
        ("INT(8.2*100)", 820.0),
        ("INT(4.35*100)", 435.0),
        ("INT(-(1.1*3-0.3))", -3.0),
        ("INT(3-3E-15)", 3.0),
        ("INT(1-1E-16)", 1.0),
        ("INT(1-5E-16)", 0.0),
        ("INT(1000000-1.2E-10)", 1000000.0),
        ("INT(1000000-1E-9)", 999999.0),
        ("INT(-1E-20)", -1.0),
        ("INT(-3.5)", -4.0),
    ]);
}

#[test]
fn mod_is_exact() {
    check(&[
        ("MOD(10,0.1)", 0.09999999999999945),
        ("MOD(1,0.1)", 0.09999999999999995),
        ("MOD(0.9,0.3)", 5.551115123125783e-17),
        ("MOD(-1,0.1)", 5.551115123125783e-17),
        ("MOD(1,-0.1)", -5.551115123125783e-17),
        ("MOD(1.1*3,1.1)", 0.0),
        ("MOD(45351.75,1)", 0.75),
        ("MOD(-7,3)", 2.0),
        ("MOD(7,-3)", -2.0),
        ("MOD(-7,1E300)", 0.0),
        ("MOD(1E15,1000)", 0.0),
        ("MOD(1125899906843,1)", 0.0),
        ("ERROR.TYPE(MOD(1125900000000,1))", 6.0),
        ("ERROR.TYPE(MOD(5,1E-13))", 6.0),
    ]);
}
