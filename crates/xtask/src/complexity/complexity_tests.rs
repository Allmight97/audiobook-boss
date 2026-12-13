use super::*;

fn scores(source: &str) -> Vec<(String, usize)> {
    let mut scores = Scores::default();
    scores.visit_file(&syn::parse_file(source).expect("valid fixture"));
    scores.functions
}

#[test]
fn counts_control_flow_and_short_circuits() {
    for (body, expected) in [
        ("", 1),
        ("if a {} else if b {} else {}", 3),
        ("if a && b || c {}", 4),
        ("match a { A | B if b && c => (), _ => () }", 5),
        ("while a {} for i in items {} loop { break; }", 4),
        ("a()?.b()?;", 3),
        ("let a = 1 + 2; let s = \"if ?\";", 1),
    ] {
        assert_eq!(
            scores(&format!("fn f() {{ {body} }}")),
            [("f".into(), expected)],
            "{body}"
        );
    }
}

#[test]
fn measures_nested_functions_methods_and_trait_defaults_independently() {
    assert_eq!(
        scores(
            "
        fn outer() { if a {} fn inner() { a()?; b()?; } }
        impl T { fn method(&self) { loop {} } }
        trait U { fn required(); fn default() { a()?; } }
    "
        ),
        [
            ("inner".into(), 3),
            ("outer".into(), 2),
            ("method".into(), 2),
            ("default".into(), 2)
        ]
    );
}

#[test]
fn skips_test_items_and_modules() {
    assert!(scores("#![cfg(test)] fn f() {}").is_empty());
    assert_eq!(
        scores(
            "
        #[cfg(test)] mod tests { fn f() {} }
        #[cfg(test)] fn g() {}
        #[cfg(test)] impl T { fn h() {} }
        impl T { #[cfg(test)] fn i() {} }
        #[cfg(test)] trait U { fn j() {} }
        trait V { #[cfg(test)] fn k() {} }
        #[cfg(not(test))] fn live() { match a { #[cfg(test)] A => (), _ => () } }
    "
        ),
        [("live".into(), 2)]
    );
}

#[test]
fn scans_only_production_sources() -> Result<()> {
    let root = tempfile::tempdir()?;
    let src = root.path().join("crates/example/src");
    fs::create_dir_all(src.join("test_cases/nested"))?;
    for file in [
        "../build.rs",
        "tests.rs",
        "unit_tests.rs",
        "test_cases/nested/case.rs",
        "data.txt",
    ] {
        fs::write(src.join(file), "invalid Rust")?;
    }
    fs::write(src.join("lib.rs"), "fn live() {}")?;
    assert_eq!(
        scan(root.path())?,
        [("crates/example/src/lib.rs".into(), "live".into(), 1)]
    );
    fs::write(src.join("lib.rs"), "invalid Rust")?;
    assert!(scan(root.path()).is_err());
    Ok(())
}

const RULE: Exemption = Exemption {
    path: "src/file.rs",
    function: "f",
    ceiling: 23,
    reason: "dispatch",
};

fn sample(score: usize) -> (String, String, usize) {
    (RULE.path.into(), RULE.function.into(), score)
}

#[test]
fn enforces_limit_and_exact_exemption_scope() {
    assert!(check(&[sample(20)], &[]).is_ok());
    assert!(check(&[sample(21)], &[]).is_err());
    assert!(check(&[sample(23)], &[RULE]).is_ok());
    assert!(check(&[sample(24)], &[RULE]).is_err());
    assert!(check(&[sample(21), sample(22)], &[RULE]).is_err());
    assert!(check(&[("other.rs".into(), "f".into(), 21)], &[RULE]).is_err());
}

#[test]
fn rejects_missing_renamed_and_reduced_exemptions() {
    for results in [
        vec![],
        vec![sample(20)],
        vec![(RULE.path.into(), "renamed".into(), 1)],
    ] {
        assert!(check(&results, &[RULE])
            .expect_err("stale")
            .to_string()
            .contains("stale exemption"));
    }
}
