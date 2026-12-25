#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use super::util::new_empty_user_model;
use crate::cell::CellValue;
use crate::expressions::token::Error;
use crate::expressions::types::CellReferenceIndex;
use crate::types::{Table, TableColumn, TableStyleInfo};
use crate::FormulaValue;

fn at(row: i32, column: i32) -> CellReferenceIndex {
    CellReferenceIndex {
        sheet: 0,
        row,
        column,
    }
}

fn number(value: f64) -> FormulaValue {
    FormulaValue::Value(CellValue::Number(value))
}

#[test]
fn values_references_and_arrays() {
    let mut model = new_empty_user_model();
    for row in 1..=3 {
        model
            .set_user_input(0, row, 1, &(row * 10).to_string())
            .unwrap();
    }
    let mut value = |formula: &str, written_in, cell| {
        model
            .evaluate_formula_at(formula, written_in, cell)
            .unwrap()
    };
    let b1 = at(1, 2);
    assert_eq!(value("=A1+1", b1, b1), number(11.0));
    // Relative references are said from the cell it is written in
    assert_eq!(value("A1+1", b1, at(3, 2)), number(31.0));
    assert_eq!(value("$A$1+1", b1, at(3, 2)), number(11.0));
    let whole = FormulaValue::Reference {
        left: at(1, 1),
        right: at(3, 1),
    };
    assert_eq!(value("$A$1:$A$3", b1, b1), whole);
    assert_eq!(value("OFFSET($A$1,0,0,3,1)", b1, b1), whole);
    assert_eq!(value("INDIRECT(\"A\"&1&\":A3\")", b1, b1), whole);
    assert_eq!(
        value("{1,\"x\"}", b1, b1),
        FormulaValue::Array(vec![vec![
            number(1.0),
            FormulaValue::Value(CellValue::String("x".to_string()))
        ]])
    );
    assert_eq!(value("1/0", b1, b1), FormulaValue::Error(Error::DIV));
    assert!(model.evaluate_formula_at("1+", b1, b1).is_err());
    assert!(model
        .evaluate_formula_at(
            "1",
            b1,
            CellReferenceIndex {
                sheet: 4,
                row: 1,
                column: 1
            }
        )
        .is_err());
}

#[test]
fn with_something_typed_in_the_cell() {
    let mut model = new_empty_user_model();
    model.set_user_input(0, 1, 1, "10").unwrap();
    model.set_user_input(0, 2, 1, "20").unwrap();
    model.set_user_input(0, 1, 2, "=SUM(A1:A5)").unwrap();
    model.set_user_input(0, 9, 9, "undone").unwrap();
    model.undo().unwrap();
    let value = |model: &mut crate::UserModel, input: &str| {
        model
            .evaluate_formula_with_input("$B$1<=100", at(1, 1), at(3, 1), input)
            .unwrap()
    };
    // B1 takes the new value into account
    let answer = |value| FormulaValue::Value(CellValue::Boolean(value));
    assert_eq!(value(&mut model, "70"), answer(true));
    assert_eq!(value(&mut model, "71"), answer(false));
    // And everything is as it was
    assert_eq!(model.get_formatted_cell_value(0, 1, 2).unwrap(), "30");
    assert_eq!(model.get_cell_content(0, 3, 1).unwrap(), "");
    assert!(model.can_redo());
    model.redo().unwrap();
    assert_eq!(model.get_cell_content(0, 9, 9).unwrap(), "undone");
}

/// Numbers, texts, an array that spills, a formula that needs others, a
/// format, and something to redo.
fn a_bit_of_everything() -> crate::UserModel<'static> {
    let mut model = new_empty_user_model();
    for (row, column, input) in [
        (1, 1, "10"),
        (1, 2, "=A1+1"),
        (1, 3, "=B1*2"),
        (2, 1, "one"),
        (3, 1, "25%"),
        (1, 5, "=SEQUENCE(3)"),
        (6, 1, "=SUM(A1:A5)"),
        (9, 9, "undone"),
    ] {
        model.set_user_input(0, row, column, input).unwrap();
    }
    model.undo().unwrap();
    model
}

#[test]
fn trying_an_input_changes_nothing() {
    let inputs = [
        "=$A$1*2",
        "5",
        "",
        "a text that did not exist",
        "'007",
        "2025-03-14",
        "12.5%",
        "$3",
        "TRUE",
        "=SEQUENCE(4,2)",
        "=1+",
        "=1/0",
        "=TODAY()",
        "=LET(x,1,x+1)",
    ];
    // Over nothing, a number, a formula, the array and one of its cells, and
    // in the way of it
    let cells = [at(4, 1), at(1, 1), at(1, 2), at(1, 5), at(2, 5), at(9, 9)];
    let formulas = [
        "$C$1>0",
        "SUM($A$1:$E$9)>0",
        "A1>0",
        "COUNTIF($A:$A,A1)=1",
        "SUM(INDIRECT(\"E1:E3\"))>1",
        "LET(x,A1,x>1)",
        "1=1",
        "1+",
        "Nothing",
    ];
    for cell in cells {
        for input in inputs {
            for formula in formulas {
                let mut model = a_bit_of_everything();
                let before = model.to_bytes();
                let result = model.evaluate_formula_with_input(formula, cell, cell, input);
                assert_eq!(result.is_err(), formula == "1+", "{formula}");
                let what = format!("{formula} with {input} in {cell:?}");
                assert_eq!(model.to_bytes(), before, "{what}");
                // New formulas are what they say
                model.set_user_input(0, 5, 7, "=$A$1*3").unwrap();
                model.set_user_input(0, 6, 7, "=$A$1*2").unwrap();
                model.set_user_input(0, 7, 7, "another text").unwrap();
                for (row, expected) in [(5, "30"), (6, "20"), (7, "another text")] {
                    let shown = model.get_formatted_cell_value(0, row, 7).unwrap();
                    assert_eq!(shown, expected, "{what}");
                }
            }
        }
    }
    let mut model = a_bit_of_everything();
    let cell = at(4, 1);
    model
        .evaluate_formula_with_input("SUM($A$1:$A$9)>0", cell, cell, "=$A$1*2")
        .unwrap();
    model.redo().unwrap();
    assert_eq!(model.get_cell_content(0, 9, 9).unwrap(), "undone");
    model.undo().unwrap();
    model.undo().unwrap();
    model.redo().unwrap();
    assert_eq!(model.get_formatted_cell_value(0, 6, 1).unwrap(), "10.25");
}

#[test]
fn what_depends_on_the_input() {
    let mut model = a_bit_of_everything();
    let mut value = |formula: &str, cell, input: &str| {
        model
            .evaluate_formula_with_input(formula, cell, cell, input)
            .unwrap()
    };
    // Through other formulas
    assert_eq!(value("$C$1", at(1, 1), "5"), number(12.0));
    assert_eq!(value("$C$1+0", at(1, 1), "5"), number(12.0));
    // The typed formula reads others
    assert_eq!(value("A4+0", at(4, 1), "=$C$1"), number(22.0));
    // In the way of an array, and an array of its own
    assert_eq!(
        value("$E$1+0", at(2, 5), "5"),
        FormulaValue::Error(Error::SPILL)
    );
    assert_eq!(
        value("SUM($G$1:$G$9)", at(1, 7), "=SEQUENCE(4)"),
        number(10.0)
    );
    assert_eq!(
        value("SUM(INDIRECT(\"A1:A3\"))", at(1, 1), "5"),
        number(5.25)
    );
}

#[test]
fn tables_that_change() {
    let mut model = new_empty_user_model();
    for row in 2..=4 {
        model.set_user_input(0, row, 1, &row.to_string()).unwrap();
    }
    let table = |reference: &str| {
        HashMap::from([(
            "Sales".to_string(),
            Table {
                name: "Sales".to_string(),
                display_name: "Sales".to_string(),
                sheet_name: "Sheet1".to_string(),
                reference: reference.to_string(),
                totals_row_count: 0,
                header_row_count: 1,
                header_row_dxf_id: None,
                data_dxf_id: None,
                totals_row_dxf_id: None,
                columns: vec![TableColumn {
                    id: 1,
                    name: "Units".to_string(),
                    ..Default::default()
                }],
                style_info: TableStyleInfo::default(),
                has_filters: false,
            },
        )])
    };
    model.set_tables(table("A1:A3"));
    model
        .set_user_input(0, 2, 3, "=SUM(INDIRECT(\"Sales\"))")
        .unwrap();
    assert_eq!(model.get_formatted_cell_value(0, 2, 3).unwrap(), "5");
    model.set_tables(table("A1:A4"));
    model.evaluate();
    assert_eq!(model.get_formatted_cell_value(0, 2, 3).unwrap(), "9");
}
