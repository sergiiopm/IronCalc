#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use crate::model::Model;
use crate::types::{DefinedName, Table, TableColumn, TableStyleInfo};

/// Sheet1!A2:C6 is the table `Sales`: header, three rows and a row of totals.
/// 1, 2, 3 in "Units", 10, 20, 30 in "Net price" and 100, 200, 300 in a
/// column with a new line, a quote and brackets in its name.
fn model_with_a_table() -> Model<'static> {
    let mut model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    for row in 0..3 {
        for column in 0..3 {
            let value = (row + 1) * 10_i32.pow(column as u32);
            model
                .set_user_input(0, 3 + row, 1 + column, value.to_string())
                .unwrap();
        }
    }
    let columns = ["Units", "Net price", "It's\n[#1]"]
        .iter()
        .enumerate()
        .map(|(id, name)| TableColumn {
            id: id as u32 + 1,
            name: name.to_string(),
            ..Default::default()
        })
        .collect();
    model.workbook.tables = HashMap::from([(
        "Sales".to_string(),
        Table {
            name: "Sales".to_string(),
            display_name: "Sales".to_string(),
            sheet_name: "Sheet1".to_string(),
            reference: "A2:C6".to_string(),
            totals_row_count: 1,
            header_row_count: 1,
            header_row_dxf_id: None,
            data_dxf_id: None,
            totals_row_dxf_id: None,
            columns,
            style_info: TableStyleInfo::default(),
            has_filters: false,
        },
    )]);
    for (name, formula) in [
        ("Whole", "Sales[]"),
        ("OneColumn", "Sales[Net price]"),
        ("Cells", "Sheet1!$A$3:$A$4"),
        ("Moving", "OFFSET(Sheet1!$A$3,0,0,2,1)"),
    ] {
        model.workbook.defined_names.push(DefinedName {
            name: name.to_string(),
            formula: formula.to_string(),
            sheet_id: None,
            comment: String::new(),
            hidden: false,
        });
    }
    Model::from_workbook(model.workbook, "en").unwrap()
}

fn check(cases: &[(&str, &str)]) {
    let mut model = model_with_a_table();
    for (index, (formula, _)) in cases.iter().enumerate() {
        model
            .set_user_input(0, 20 + index as i32, 5, format!("={formula}"))
            .unwrap();
    }
    model.evaluate();
    for (index, (formula, expected)) in cases.iter().enumerate() {
        let text = model
            .get_formatted_cell_value(0, 20 + index as i32, 5)
            .unwrap();
        assert_eq!(&text, expected, "{formula}");
    }
}

#[test]
fn the_whole_table() {
    check(&[
        ("SUM(Sales[])", "666"),
        ("SUM(Sales[ ])", "666"),
        ("SUM(Sales)", "666"),
        ("SUM(sales)", "666"),
        ("ROWS(Sales)", "3"),
        ("COLUMNS(Sales[])", "3"),
        ("SHEET(Sales)", "1"),
        ("SUM(Whole)", "666"),
        ("SUM(OneColumn)", "60"),
    ]);
}

#[test]
fn spaces_and_case() {
    check(&[
        ("SUM(SALES[units])", "6"),
        ("SUM(Sales[[#Totals],[#Data],[Units]])", "6"),
        ("ROWS(Sales[[#Data],[#Headers],[Units]])", "4"),
        ("ROWS(Sales[[#Headers],[#Totals],[Units]])", "#ERROR!"),
        ("ROWS(Sales[#all])", "5"),
        ("ROWS(Sales[ [#All], [Net price] ])", "5"),
        ("SUM(Sales[ [#Data] , [Units] : [NET PRICE] ])", "66"),
    ]);
}

#[test]
fn names_of_columns_with_other_characters() {
    check(&[
        ("SUM(Sales[It''s\n'['#1']])", "600"),
        ("SUM(Sales[[#Data],[It''s\n'['#1']]])", "600"),
        ("SUM(Sales[[Net price]:[It''s\n'['#1']]])", "660"),
    ]);
}

#[test]
fn from_one_column_to_another() {
    check(&[
        ("SUM(Sales[Units]:Sales[Net price])", "66"),
        ("SUM(Sales[Net price]:Sales[Units])", "66"),
        ("SUM(A3:Sales[Net price])", "66"),
        ("SUM(A3:A4:B5)", "66"),
    ]);
}

#[test]
fn this_row_outside_of_the_table() {
    let mut model = model_with_a_table();
    // 1: above, 2: header, 4: data, 6: totals, 7: below
    for row in [1, 2, 4, 6, 7] {
        model
            .set_user_input(0, row, 5, "=SUM(Sales[[#This Row],[Units]])".to_string())
            .unwrap();
    }
    model.evaluate();
    for (row, expected) in [
        (1, "#VALUE!"),
        (2, "#VALUE!"),
        (4, "2"),
        (6, "#VALUE!"),
        (7, "#VALUE!"),
    ] {
        assert_eq!(
            model.get_formatted_cell_value(0, row, 5).unwrap(),
            expected,
            "row {row}"
        );
    }
}

#[test]
fn indirect() {
    check(&[
        (r#"SUM(INDIRECT("Sales[Net price]"))"#, "60"),
        (r#"SUM(INDIRECT("Sales"))"#, "666"),
        (r#"SUM(INDIRECT("Cells"))"#, "3"),
        (r#"SUM(INDIRECT("OneColumn"))"#, "60"),
        // A name with a formula that works out a range is not a reference
        (r#"SUM(INDIRECT("Moving"))"#, "#REF!"),
        (r#"SUM(INDIRECT("Sales[Other]"))"#, "#REF!"),
        (r#"SUM(INDIRECT("1+1"))"#, "#REF!"),
        (r#"SUM(INDIRECT("(A3:A4)"))"#, "#REF!"),
        (r#"SUM(INDIRECT("Sales[Units]:Sales[Net price]"))"#, "#REF!"),
        (r#"SUM(INDIRECT("Sheet1!Cells"))"#, "3"),
        (r#"SUM(INDIRECT("Sales[Units]",FALSE))"#, "6"),
        (r#"SUM(INDIRECT("A3:A4",FALSE))"#, "#REF!"),
        (r#"SUM(INDIRECT("Cells",FALSE))"#, "3"),
    ]);
}

#[test]
fn names_follow_the_tables() {
    let mut model = model_with_a_table();
    model
        .set_user_input(0, 20, 5, "=SUM(OneColumn)".to_string())
        .unwrap();
    model.evaluate();
    assert_eq!(model.get_formatted_cell_value(0, 20, 5).unwrap(), "60");
    let mut tables = model.workbook.tables.clone();
    tables.get_mut("Sales").unwrap().reference = "A2:C5".to_string();
    model.set_tables(tables);
    model.evaluate();
    assert_eq!(model.get_formatted_cell_value(0, 20, 5).unwrap(), "30");
}
