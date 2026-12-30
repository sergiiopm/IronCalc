#![allow(clippy::unwrap_used)]

//! Every operator inside every other one, three deep: what is written has to
//! be read as the same formula, in the cell, in the file and when it moves.

use std::collections::HashMap;

use crate::expressions::{
    lexer::LexerMode,
    parser::{
        move_formula::{move_formula, MoveContext},
        stringify::{to_excel_string, to_localized_string, to_rc_format},
        tests::utils::new_parser,
        Node,
    },
    types::{Area, CellReferenceRC},
};
use crate::language::{get_default_language, get_language};
use crate::locale::{get_default_locale, get_locale};

/// `operand` in each place of each operator, with cells in the others.
fn around(operand: &str) -> Vec<String> {
    let mut all = Vec::new();
    for operator in ["=", "<>", "&", "+", "-", "*", "/", "^"] {
        all.push(format!("({operand}){operator}(B2)"));
        all.push(format!("(B2){operator}({operand})"));
    }
    for one in ["-(@)", "(@)%", "ABS(@)", "SUM(@,B2)", "IF(@,B2,1)"] {
        all.push(one.replace('@', operand));
    }
    all
}

#[test]
fn nested_operators_keep_their_meaning() {
    let cell = CellReferenceRC {
        sheet: "Sheet1".to_string(),
        row: 1,
        column: 4,
    };
    let target = CellReferenceRC {
        sheet: cell.sheet.clone(),
        row: 4,
        column: 5,
    };
    let context = MoveContext {
        source_sheet_name: &cell.sheet,
        row: cell.row,
        column: cell.column,
        area: &Area {
            sheet: 0,
            row: 1,
            column: 1,
            width: 4,
            height: 4,
        },
        target_sheet_name: &cell.sheet,
        row_delta: 3,
        column_delta: 1,
    };
    let (locale, language) = (get_default_locale(), get_default_language());
    let spanish = (get_locale("es").unwrap(), get_language("es").unwrap());
    let mut parser = new_parser(vec![cell.sheet.clone()], vec![], HashMap::new());

    let one = [
        "2",
        "-1",
        "50%",
        "\"x\"",
        "TRUE",
        "#N/A",
        "A1:A3",
        "A1:A3 A2:B2",
        "(A1,B2)",
        "A1#",
        "INDEX(A1:A3,2):B2",
        "LAMBDA(x,x)(A1)",
    ];
    let one: Vec<String> = one.iter().flat_map(|leaf| around(leaf)).collect();
    let two: Vec<String> = around("A1")
        .iter()
        .flat_map(|inner| around(inner))
        .collect();
    let three: Vec<String> = two.iter().flat_map(|inner| around(inner)).collect();
    let mut wrong = Vec::new();
    for formula in one.iter().chain(&two).chain(&three) {
        let node = parser.parse(formula, &cell);
        if matches!(node, Node::ParseErrorKind(_)) {
            wrong.push(format!("{formula}: not read"));
            continue;
        }
        let mut check = |how: &str, written: String, read: Node| {
            if read != node {
                wrong.push(format!("{how}: {formula} is written {written}"));
            }
        };
        let written = to_localized_string(&node, &cell, locale, language);
        let read = parser.parse(&written, &cell);
        check("shown", written, read);

        let written = to_excel_string(&node, &cell);
        let read = parser.parse(&written, &cell);
        check("file", written, read);

        let written = to_rc_format(&node);
        parser.set_lexer_mode(LexerMode::R1C1);
        let read = parser.parse(&written, &cell);
        parser.set_lexer_mode(LexerMode::A1);
        check("stored", written, read);

        let written = to_localized_string(&node, &cell, spanish.0, spanish.1);
        parser.set_locale(spanish.0);
        parser.set_language(spanish.1);
        let read = parser.parse(&written, &cell);
        parser.set_locale(locale);
        parser.set_language(language);
        check("Spanish", written, read);

        let written = move_formula(&node, &context, locale, language);
        let read = parser.parse(&written, &target);
        check("moved", written, read);
    }
    wrong.truncate(50);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
