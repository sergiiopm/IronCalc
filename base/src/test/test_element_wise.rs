#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;
use crate::Model;

/// A | B     | C | D | E     | F
/// --|-------|---|---|-------|----
/// 3 | mesa  | 1 | a | Zona  | Uds
///   | Mesa  | 3 | b | Norte | 10
/// 7 | me*sa | 5 | c | Sur   | 4
/// 8 |       | 5 | d | Norte | 6
/// 9 | x     | 7 | e | Este  | 15
///   |       | 9 | f | Sur   |
fn model_with_data() -> Model<'static> {
    let mut model = new_empty_model();
    let columns = [
        ("A", ["3", "", "7", "8", "9", ""]),
        ("B", ["mesa", "Mesa", "me*sa", "", "x", ""]),
        ("C", ["1", "3", "5", "5", "7", "9"]),
        ("D", ["a", "b", "c", "d", "e", "f"]),
        ("E", ["Zona", "Norte", "Sur", "Norte", "Este", "Sur"]),
        ("F", ["Uds", "10", "4", "6", "15", ""]),
    ];
    for (column, values) in columns {
        for (index, value) in values.iter().enumerate() {
            model._set(&format!("{column}{}", index + 1), value);
        }
    }
    model
}

/// All the results are what Excel gives.
fn check(formulas: &[(&str, &str)]) {
    let mut model = model_with_data();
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
fn count_of_different_values() {
    check(&[
        ("=SUMPRODUCT(1/COUNTIF(E1:E6,E1:E6))", "4"),
        (r#"=SUMPRODUCT((E1:E6<>"")/COUNTIF(E1:E6,E1:E6&""))"#, "4"),
        ("=SUM(1/COUNTIF(C1:C6,C1:C6))", "5"),
    ]);
}

#[test]
fn several_criteria() {
    check(&[
        (r#"=SUM(COUNTIF(E1:E6,{"Norte","Sur"}))"#, "4"),
        (r#"=SUM(SUMIF(E1:E6,{"Norte","Sur"},F1:F6))"#, "20"),
        (r#"=SUM(SUMIFS(F1:F6,E1:E6,{"Norte","Sur"}))"#, "20"),
        (r#"=SUM(AVERAGEIF(E1:E6,{"Norte","Sur"},F1:F6))"#, "12"),
        (
            r#"=ARRAYTOTEXT(COUNTIFS(E2:E6,{"Norte","Sur"},F2:F6,{">5","<5"}))"#,
            "2, 1",
        ),
        (
            r#"=ARRAYTOTEXT(SUMIFS(F2:F6,E2:E6,{"Norte";"Sur"},F2:F6,{">5","<5"}))"#,
            "16, 0, 0, 4",
        ),
        (
            r#"=ARRAYTOTEXT(MAXIFS(F2:F6,E2:E6,{"Norte","Sur"}))"#,
            "10, 4",
        ),
    ]);
}

#[test]
fn data_and_a_number() {
    check(&[
        ("=SUM(LARGE(C1:C6,{1,2,3}))", "21"),
        ("=SUMPRODUCT(LARGE(C1:C6,ROW(C1:C3)))", "21"),
        ("=ARRAYTOTEXT(SMALL(C1:C6,{1;2}))", "1, 3"),
        ("=ARRAYTOTEXT(QUARTILE(C1:C6,{0,4}))", "1, 9"),
        ("=ARRAYTOTEXT(RANK({3,5},C1:C6))", "5, 3"),
        ("=ARRAYTOTEXT(RANK(C1:C3,C1:C6))", "6, 5, 3"),
        ("=ARRAYTOTEXT(TRIMMEAN(C1:C6,{0.1,0.5}))", "5, 5"),
        ("=ARRAYTOTEXT(SUBTOTAL({1,9},C1:C6))", "5, 30"),
        ("=ARRAYTOTEXT(AGGREGATE({14,15},6,C1:C6,2))", "7, 3"),
        ("=ARRAYTOTEXT(AGGREGATE(14,6,C1:C6,{1,2}))", "9, 7"),
        ("=ARRAYTOTEXT(FORECAST({1,2},C1:C3,C1:C3))", "1, 2"),
    ]);
}

#[test]
fn lookups() {
    check(&[
        ("=ARRAYTOTEXT(VLOOKUP(3,C1:D6,{1,2},FALSE))", "3, b"),
        (
            "=ARRAYTOTEXT(VLOOKUP({3;5},C1:D6,{1,2},FALSE))",
            "3, b, 5, c",
        ),
        ("=ARRAYTOTEXT(MATCH({3,5},C1:C6,0))", "2, 3"),
        ("=ARRAYTOTEXT(XMATCH({3,5},C1:C6))", "2, 3"),
        ("=ARRAYTOTEXT(XLOOKUP({3;5},C1:C6,D1:D6))", "b, c"),
        ("=ARRAYTOTEXT(LOOKUP({3,6},C1:C6,D1:D6))", "b, d"),
        ("=ARRAYTOTEXT(INDEX(A1:A6,{1,3}))", "3, 7"),
        ("=ARRAYTOTEXT(INDEX(A1:A6,N(IF(1,{1,3}))))", "3, 7"),
        ("=SUM(INDEX(A1:A6,{1,3}))", "10"),
        ("=SUM(INDEX(A1:B6,{1;3},{1,2}))", "10"),
    ]);
}

#[test]
fn numbers_texts_and_dates() {
    check(&[
        (
            "=ARRAYTOTEXT(ROUND({1.234,5.678},{1;2}))",
            "1.2, 5.7, 1.23, 5.68",
        ),
        ("=ARRAYTOTEXT(MOD(C1:C3,{2,3}))", "1, 1, 1, 0, 1, 2"),
        ("=ARRAYTOTEXT(LOG({8,16},2))", "3, 4"),
        (r#"=ARRAYTOTEXT(TEXT(5,{"0","0.0"}))"#, "5, 5.0"),
        ("=ARRAYTOTEXT(HOUR({0.25,0.5}))", "6, 12"),
        ("=ARRAYTOTEXT(EDATE({45292,45300},1))", "45323, 45331"),
        ("=ARRAYTOTEXT(NETWORKDAYS({45292,45300},45400))", "79, 73"),
        (r#"=ARRAYTOTEXT(VALUE({"1","2.5"}))"#, "1, 2.5"),
        ("=ARRAYTOTEXT(ISEVEN({1,2}))", "FALSE, TRUE"),
        (
            r#"=ARRAYTOTEXT(CONCATENATE(C1:C3,"-",{"a","b"}))"#,
            "1-a, 1-b, 3-a, 3-b, 5-a, 5-b",
        ),
        // A quote in the text of an element
        (
            r#"=ARRAYTOTEXT(CONCATENATE({"a","c"}&CHAR(34),"d"))"#,
            "a\"d, c\"d",
        ),
        ("=ARRAYTOTEXT(NPER(0,{-10,-20},100))", "10, 5"),
        ("=ARRAYTOTEXT(FVSCHEDULE({1,2},{1,1}))", "4, 8"),
        ("=ARRAYTOTEXT(SERIESSUM({1,2},0,1,{1,1}))", "2, 3"),
    ]);
}

#[test]
fn conditions() {
    check(&[
        ("=ARRAYTOTEXT(IFS({TRUE,FALSE},1,TRUE,2))", "1, 2"),
        ("=ARRAYTOTEXT(IFS(C1:C3>2,C1:C3,TRUE,0))", "0, 3, 5"),
        (
            r#"=ARRAYTOTEXT(SWITCH({1,2,3},1,"a",2,"b","c"))"#,
            "a, b, c",
        ),
        (r#"=ARRAYTOTEXT(SWITCH(C1:C3,1,"z",D1:D3))"#, "z, b, c"),
    ]);
}

#[test]
fn arrays_of_different_sizes() {
    check(&[
        (
            "=ARRAYTOTEXT(ROUND({1.11,2.22,3.33},{1,0}))",
            "1.1, 2, #N/A",
        ),
        (
            "=ARRAYTOTEXT(VLOOKUP({3;5;9},C1:D6,2,{TRUE;FALSE}))",
            "b, c, #N/A",
        ),
    ]);
}

#[test]
fn n_and_t_take_the_first_cell_of_a_range() {
    check(&[
        ("=ARRAYTOTEXT(N(A1:A4))", "3"),
        ("=ARRAYTOTEXT(N({1,2;3,4}))", "1, 2, 3, 4"),
        ("=ARRAYTOTEXT(T(B1:B3))", "mesa"),
        (r#"=ARRAYTOTEXT(T({"a","b"}))"#, "a, b"),
    ]);
}

#[test]
fn arrays_of_references() {
    check(&[
        ("=SUMPRODUCT(SUBTOTAL(9,OFFSET(C1,{0;1;2},0)))", "9"),
        ("=SUMPRODUCT(SUBTOTAL(103,OFFSET(C1,ROW(C1:C6)-1,0)))", "6"),
        (r#"=SUM(SUMIF(OFFSET(C1,{0,2},0,2),">0"))"#, "14"),
        (r#"=SUM(COUNTIF(INDIRECT({"A1:A5","B1:B5"}),"*"))"#, "4"),
        (
            r#"=SUMPRODUCT(SUMIF(INDIRECT({"A1:A5","C1:C5"}),">1"))"#,
            "47",
        ),
        ("=SUM(N(OFFSET(C1,{0,1,2},0)))", "9"),
        (r#"=SUM(N(INDIRECT("C"&{1,2,3})))"#, "9"),
        ("=ARRAYTOTEXT(COUNTBLANK(OFFSET(A1,{0,1},0)))", "0, 1"),
    ]);
}

#[test]
fn filtered_rows() {
    // The usual way of counting only the visible rows that meet a condition
    let mut model = model_with_data();
    model._set(
        "Z1",
        r#"=SUMPRODUCT(SUBTOTAL(103,OFFSET(E2,ROW(E2:E6)-ROW(E2),0))*(E2:E6="Norte"))"#,
    );
    model.evaluate();
    assert_eq!(model._get_text("Z1"), *"2");
    model.set_row_hidden(0, 4, true).unwrap();
    model.evaluate();
    assert_eq!(model._get_text("Z1"), *"1");
}

#[test]
fn results_spill() {
    let mut model = model_with_data();
    model._set("H1", "=COUNTIF(E1:E6,E1:E3)");
    model._set("J1", "=ROUND(C1:C2/3,{1,2})");
    model.evaluate();
    assert_eq!(model._get_text("H1"), *"1");
    assert_eq!(model._get_text("H2"), *"2");
    assert_eq!(model._get_text("H3"), *"2");
    assert_eq!(model._get_text("J1"), *"0.3");
    assert_eq!(model._get_text("K1"), *"0.33");
    assert_eq!(model._get_text("J2"), *"1");
}

#[test]
fn variables_with_arrays() {
    check(&[
        ("=LET(k,{1,2,3},SUM(LARGE(C1:C6,k)))", "21"),
        ("=LET(k,{0,1,2},SUM(LARGE(C1:C6,k+1)))", "21"),
        ("=LET(k,2,LARGE(C1:C6,k))", "7"),
        ("=SUM(MAP({1,2},LAMBDA(x,ROUND(x/3,1))))", "1"),
    ]);
}

#[test]
fn whole_columns() {
    check(&[
        ("=SUMPRODUCT(ROUND(C:C,0))", "30"),
        ("=SUMPRODUCT(--(HOUR(C:C)=0))", "1048576"),
    ]);
}
