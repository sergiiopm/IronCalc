#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;

/// The formulas go in column Z of a sheet with this data and all the results are
/// what Excel gives:
///
/// |    | A    | B                    | C      | D        | E |
/// |----|------|----------------------|--------|----------|---|
/// | 1  | 3    | mesa                 |        | 5        | 1 |
/// | 2  |      | Mesa                 | ""     | #N/A     | 3 |
/// | 3  | 7    | me*sa                | 5 text | 3        | 5 |
/// | 4  | text | (blank)              | TRUE   | #DIV/0!  | 5 |
/// | 5  | TRUE | ""                   | #N/A   |          | 7 |
/// | 6  | -4   | 10 text              | abc    | x        | 9 |
/// | 7  | 0.5  | mesas                | 0      | 2        |   |
/// | 8  |      | árbol                | 45351  | 1        |   |
/// | 9  | 12   | ARBOL                | -2.5   | TRUE     |   |
/// | 10 | 0    | a?b                  | a b    | ""       |   |
fn check(formulas: &[(&str, &str)]) {
    let mut model = new_empty_model();
    let columns = [
        (
            "A",
            ["3", "", "7", "'7", "TRUE", "-4", "0.5", "", "12", "0"],
        ),
        (
            "B",
            [
                "mesa", "Mesa", "me*sa", "", "=\"\"", "'10", "mesas", "árbol", "ARBOL", "a?b",
            ],
        ),
        (
            "C",
            [
                "", "=\"\"", "'5", "TRUE", "=NA()", "abc", "0", "45351", "-2.5", "  a  b ",
            ],
        ),
        (
            "D",
            [
                "5", "=NA()", "3", "=1/0", "", "x", "2", "1", "TRUE", "=\"\"",
            ],
        ),
        ("E", ["1", "3", "5", "5", "7", "9", "", "", "", ""]),
    ];
    for (column, values) in columns {
        for (index, value) in values.iter().enumerate() {
            model._set(&format!("{column}{}", index + 1), value);
        }
    }
    for (index, (formula, _)) in formulas.iter().enumerate() {
        model._set(&format!("Z{}", index + 1), formula);
    }
    model.evaluate();
    for (index, (formula, expected)) in formulas.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("Z{}", index + 1)),
            *expected,
            "{formula}"
        );
    }
}

#[test]
fn not_equal_to_a_text_matches_everything_else() {
    check(&[
        ("=COUNTIF(A1:A10,\"<>mesa\")", "10"),
        ("=COUNTIF(B1:B10,\"<>mesa\")", "8"),
        ("=COUNTIF(D1:D10,\"<>mesa\")", "10"),
        ("=COUNTIF(A:A,\"<>mesa\")", "1048576"),
        ("=COUNTIF(B1:B10,\"<> \")", "10"),
        ("=COUNTIF(C1:C10,\"<>*\")", "6"),
        ("=SUMIF(B1:B10,\"<>mesa\",E1:E10)", "26"),
        ("=SUMIFS(E1:E10,B1:B10,\"<>mesa\")", "26"),
        ("=AVERAGEIFS(E1:E10,B1:B10,\"<>mesa\")", "6.5"),
        ("=MAXIFS(E1:E10,A1:A10,\"<>mesa\")", "9"),
    ]);
}

#[test]
fn texts_in_order() {
    check(&[
        ("=COUNTIF(B1:B10,\"<mesa\")", "6"),
        ("=COUNTIF(B1:B10,\"<=mesa\")", "8"),
        ("=COUNTIF(B1:B10,\">=mesa\")", "3"),
        ("=COUNTIF(B1:B10,\">b\")", "4"),
        ("=COUNTIF(B1:B10,\"<=arbol\")", "4"),
        ("=COUNTIF(B1:B10,\">=arbol\")", "6"),
        ("=COUNTIF(B1:B10,\">árbol\")", "4"),
        // Wildcards are only for "=" and "<>"
        ("=COUNTIF(B1:B10,\"<=me*\")", "5"),
        ("=COUNTIF(B1:B10,\">me*\")", "4"),
        // A second operator is part of the text
        ("=COUNTIF(A1:A10,\"><7\")", "1"),
        ("=COUNTIF(A1:A10,\"==7\")", "0"),
    ]);
}

#[test]
fn blank_cells_and_empty_texts() {
    check(&[
        ("=COUNTIF(B1:B10,\"\")", "2"),
        ("=COUNTIF(B1:B10,\"=\")", "1"),
        ("=COUNTIF(B1:B10,\"<>\")", "9"),
        ("=COUNTIF(A1:A10,C1)", "1"),
        ("=COUNTIF(C1:C10,\"<\")", "0"),
        ("=COUNTIF(C1:C10,\">=\")", "0"),
    ]);
}

#[test]
fn numbers_written_in_other_ways() {
    check(&[
        ("=COUNTIF(A1:A10,\"7\")", "2"),
        ("=COUNTIF(A1:A10,\" 7\")", "2"),
        ("=COUNTIF(A1:A10,\"= 7\")", "2"),
        ("=COUNTIF(A1:A10,\"700%\")", "2"),
        ("=COUNTIF(A1:A10,\"$7\")", "2"),
        ("=COUNTIF(A1:A10,\"+7\")", "2"),
        ("=COUNTIF(A1:A10,\"12:00\")", "1"),
        ("=COUNTIF(A1:A10,\"> 5\")", "2"),
        ("=COUNTIF(A1:A10,\">50%\")", "3"),
        ("=COUNTIF(A1:A10,\"<>7\")", "9"),
    ]);
}

#[test]
fn booleans_and_errors_in_order() {
    check(&[
        ("=COUNTIF(C1:C10,\"<FALSE\")", "0"),
        ("=COUNTIF(C1:C10,\">=FALSE\")", "1"),
        ("=COUNTIF(C1:C10,\"<=TRUE\")", "1"),
        ("=COUNTIF(D1:D10,\"<=#DIV/0!\")", "1"),
        ("=COUNTIF(D1:D10,\"<#N/A\")", "1"),
        ("=COUNTIF(D1:D10,\"<>#N/A\")", "9"),
    ]);
}

#[test]
fn wildcards_match_line_breaks() {
    check(&[
        ("=SEARCH(\"a*b\",\"xa\"&CHAR(10)&\"b\")", "2"),
        ("=SEARCH(\"a?b\",\"xa\"&CHAR(10)&\"b\")", "2"),
    ]);
}

#[test]
fn ranges_must_have_the_same_size() {
    check(&[
        ("=COUNTIFS(A1:A10,\">0\",B1:B9,\"*\")", "#VALUE!"),
        ("=COUNTIFS(A1:A10,\">0\",B1:C5,\"*\")", "#VALUE!"),
        ("=SUMIFS(E1:E6,B1:B5,\"mesa\")", "#VALUE!"),
        ("=AVERAGEIFS(E1:E5,A1:A6,\">0\")", "#VALUE!"),
        ("=MAXIFS(E1:E5,A1:A6,\">0\")", "#VALUE!"),
        ("=SUMIFS(D1:E1,A1:B1,\">0\")", "5"),
    ]);
}

#[test]
fn decimal_comma() {
    let mut model = crate::Model::new_empty("model", "es", "UTC", "es").unwrap();
    model._set("A1", "2,5");
    model._set("A2", "3");
    model._set("A3", "2");
    model._set("B1", "=CONTAR.SI(A1:A3;\">=2,5\")");
    model._set("B2", "=CONTAR.SI(A1:A3;\"2,5\")");
    model.evaluate();
    assert_eq!(model._get_text("B1"), *"2");
    assert_eq!(model._get_text("B2"), *"1");
}
