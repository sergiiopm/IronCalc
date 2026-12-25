#![allow(clippy::unwrap_used)]

use crate::test::util::new_empty_model;

#[test]
fn texts_and_booleans() {
    let mut model = new_empty_model();
    model._set("B1", "'5");
    model._set("B2", "TRUE");
    let cases = [
        // A text that reads as a number is one
        (r#"=TEXT(B1,"0.00")"#, "5.00"),
        (r#"=TEXT("50%","0.00")"#, "0.50"),
        (r#"=TEXT("abc","0.00")"#, "abc"),
        (r#"=TEXT("abc","0;0;0;@!")"#, "abc!"),
        (r#"=ISTEXT(TEXT(B2,"0.00"))"#, "TRUE"),
        (r#"=TEXT(B2,"@@")"#, "TRUETRUE"),
        (
            r#"=ARRAYTOTEXT(TEXT({1,"2","x",TRUE},"0.0"))"#,
            "1.0, 2.0, x, TRUE",
        ),
    ];
    for (index, (formula, _)) in cases.iter().enumerate() {
        model._set(&format!("A{}", index + 1), formula);
    }
    model.evaluate();
    for (index, (formula, expected)) in cases.iter().enumerate() {
        assert_eq!(
            model._get_text(&format!("A{}", index + 1)),
            *expected,
            "{formula}"
        );
    }
}
