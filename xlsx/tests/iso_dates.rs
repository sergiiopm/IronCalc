#![allow(clippy::unwrap_used)]

//! Dates stored as text, in cells with `t="d"`. The results are the ones of Excel 16.

use std::io::{Cursor, Read, Write};

use ironcalc::{export::save_xlsx_to_writer, import::load_from_xlsx_bytes_cached};
use ironcalc_base::{
    types::{Cell, FormulaValue, SpillValue},
    Model,
};

/// The workbook that IronCalc writes, with these rows and a date format as the style 1.
fn book(rows: &str, date1904: bool) -> Vec<u8> {
    let mut model = Model::new_empty("model", "en", "UTC", "en").unwrap();
    model.set_user_input(0, 1, 1, "2027-01-01".into()).unwrap();
    let written = save_xlsx_to_writer(&model, Cursor::new(Vec::new())).unwrap();
    let mut from = zip::ZipArchive::new(written).unwrap();
    let mut to = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for index in 0..from.len() {
        let mut part = from.by_index(index).unwrap();
        let name = part.name().unwrap().to_string();
        // The date system of a file that is not of IronCalc
        if name == "docProps/custom.xml" || name == "docProps/app.xml" {
            continue;
        }
        let mut text = String::new();
        part.read_to_string(&mut text).unwrap();
        if name == "xl/worksheets/sheet1.xml" {
            let start = text.find("<sheetData").unwrap();
            let end = text.find("</sheetData>").unwrap();
            text.replace_range(start..end, &format!("<sheetData>{rows}"));
        }
        if name == "xl/workbook.xml" && date1904 {
            text = text.replacen("<sheets>", r#"<workbookPr date1904="1"/><sheets>"#, 1);
        }
        to.start_file(name, options).unwrap();
        to.write_all(text.as_bytes()).unwrap();
    }
    to.finish().unwrap().into_inner()
}

fn load(bytes: &[u8]) -> Model<'static> {
    // The time zone is not UTC on purpose: the day may not change
    let workbook = load_from_xlsx_bytes_cached(bytes, "model", "en", "America/New_York").unwrap();
    Model::from_workbook(workbook, "en").unwrap()
}

fn cell(model: &Model, row: i32, column: i32) -> Cell {
    model.workbook.worksheets[0]
        .cell(row, column)
        .unwrap()
        .into_owned()
}

fn text(model: &Model, row: i32, column: i32) -> String {
    model.get_formatted_cell_value(0, row, column).unwrap()
}

const DATE: &str = r#"<row r="1"><c r="A1" s="1" t="d"><v>2027-01-01T00:00:00.000Z</v></c><c r="B1"><f>MONTH(A1)</f><v>1</v></c><c r="C1"><f>IF(B1=1,A1+1,0)</f><v>46389</v></c></row>"#;

#[test]
fn dates_are_numbers_and_keep_their_format() {
    let mut model = load(&book(DATE, false));
    assert_eq!(cell(&model, 1, 1), Cell::NumberCell { v: 46388.0, s: 1 });
    let shown = text(&model, 1, 1);
    assert!(shown.contains("2027"), "{shown}");
    model.evaluate();
    assert_eq!(text(&model, 1, 2), "1");
    assert_eq!(text(&model, 1, 3), "46389");

    // Edit another cell, write and read again
    model.set_user_input(0, 4, 1, "4".to_string()).unwrap();
    model.evaluate();
    let written = save_xlsx_to_writer(&model, Cursor::new(Vec::new())).unwrap();
    let mut again = load(&written.into_inner());
    again.evaluate();
    assert_eq!(text(&again, 1, 1), shown);
    assert_eq!(text(&again, 1, 2), "1");
    assert_eq!(text(&again, 4, 1), "4");
}

#[test]
fn dates_of_a_workbook_that_counts_from_1904() {
    let mut model = load(&book(DATE, true));
    assert_eq!(cell(&model, 1, 1), Cell::NumberCell { v: 44926.0, s: 1 });
    assert!(text(&model, 1, 1).contains("2027"));
    model.evaluate();
    assert_eq!(text(&model, 1, 2), "1");
}

#[test]
fn dates_that_are_the_result_of_a_formula() {
    let rows = r#"<row r="1"><c r="A1" s="1" t="d"><f>DATE(2027,1,1)+0.75</f><v>2027-01-01T18:00:00Z</v></c><c r="B1" t="d"><f>1+1</f><v>hello</v></c><c r="C1" t="d"><f>1+1</f></c></row>
        <row r="2"><c r="A2" s="1" t="d"><f t="array" ref="A2:A3">D1:D2</f><v>2027-01-02</v></c></row><row r="3"><c r="A3" s="1" t="d"><v>2027-01-03</v></c></row>"#;
    let mut model = load(&book(rows, false));
    let number = |row, column| match cell(&model, row, column) {
        Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. } => match v {
            FormulaValue::Number(n) => n.to_string(),
            FormulaValue::Error { ei, .. } => ei.to_string(),
            other => format!("{other:?}"),
        },
        Cell::SpillCell {
            v: SpillValue::Number(n),
            a,
            ..
        } => format!("{n} of {a:?}"),
        other => format!("{other:?}"),
    };
    assert_eq!(number(1, 1), "46388.75");
    assert_eq!(number(1, 2), "#VALUE!");
    // Without a result, as the formulas that have no type
    assert_eq!(number(1, 3), "#ERROR!");
    assert_eq!(number(2, 1), "46389");
    assert_eq!(number(3, 1), "46390 of (2, 1)");
    model.evaluate();
    assert_eq!(text(&model, 1, 2), "2");
    assert_eq!(text(&model, 1, 3), "2");
}

#[test]
fn what_is_not_a_date_is_an_error_and_never_another_date() {
    let rows = r#"<row r="1"><c r="A1" s="1" t="d"><v>2027-02-30</v></c><c r="B1" s="1" t="d"><v>2027-01-01T01:00:00+02:00</v></c><c r="C1" s="1" t="d"><v>1899-12-31</v></c><c r="D1" s="1" t="d"><v></v></c><c r="E1" s="1" t="d"/><c r="F1"><f>YEAR(A1)</f><v>2027</v></c></row>"#;
    let mut model = load(&book(rows, false));
    model.evaluate();
    for column in [1, 2, 3, 6] {
        assert_eq!(text(&model, 1, column), "#VALUE!", "{column}");
    }
    assert_eq!(cell(&model, 1, 4), Cell::EmptyCell { s: 1 });
    assert_eq!(cell(&model, 1, 5), Cell::EmptyCell { s: 1 });
}
