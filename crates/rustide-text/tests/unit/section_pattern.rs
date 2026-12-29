//! Unit tests for [`SectionPattern`].

use super::SectionPattern;

/// More work than any of these patterns needs.
const ENOUGH: usize = 1_000_000;

/// Returns whether the file at `path`, from the folder of the convention file, is in the section `name`.
fn is_in_section(name: &str, path: &str) -> bool {
    let characters: Vec<char> = format!("/{path}").chars().collect();
    let mut work_left = ENOUGH;
    SectionPattern::new(name).and_then(|pattern| pattern.matches(&characters, &mut work_left)).unwrap_or_default()
}

/// Covers CONVENTION-020 and CONVENTION-021.
#[test]
fn matches_when_the_pattern_has_wildcards_should_follow_the_specification() {
    let cases: [(&str, &[&str], &[&str]); 19] = [
        ("*", &["a", "a.cs", "x/y/a.cs"], &[]),
        ("*.cs", &["a.cs", "x/y/a.cs", ".cs"], &["a.CS", "a.csx", "a.cs/b"]),
        ("a.cs", &["a.cs", "x/a.cs"], &["ba.cs", "a.csx"]),
        ("/a.cs", &["a.cs"], &["x/a.cs"]),
        ("x/*.cs", &["x/a.cs"], &["a.cs", "x/y/a.cs", "z/x/a.cs"]),
        ("x/**.cs", &["x/a.cs", "x/y/a.cs"], &["a.cs"]),
        ("x/**/a.cs", &["x/a.cs", "x/y/a.cs", "x/y/z/a.cs"], &["xa.cs", "a.cs", "x/ya.cs"]),
        ("**/a.cs", &["a.cs", "x/y/a.cs"], &["xa.cs"]),
        ("**/**/a.cs", &["a.cs", "x/a.cs"], &["xa.cs"]),
        ("a?c", &["abc", "a\u{fc}c"], &["ac", "abbc", "a/c"]),
        ("[ab]", &["a", "x/b"], &["c", "ab"]),
        ("[!ab]c", &["cc", "!c"], &["ac", "x/c/c/d"]),
        ("[a-c]", &["a", "-", "c"], &["b"]),
        ("[!]", &["!"], &["a"]),
        ("[]a", &["[]a"], &["a"]),
        ("x[/]y", &["x[/]y"], &["x/y"]),
        ("[a", &["[a"], &["a"]),
        ("x/", &[], &["x", "x/a"]),
        ("", &[], &["a"]),
    ];
    for (name, inside, outside) in cases {
        // Act
        let found = (inside.iter().all(|path| is_in_section(name, path)), outside.iter().any(|path| is_in_section(name, path)));

        // Assert
        assert_eq!(found, (true, false), "[{name}]");
    }
}

/// Covers CONVENTION-020.
#[test]
fn matches_when_the_pattern_has_braces_should_try_each_of_its_patterns() {
    let cases: [(&str, &[&str], &[&str]); 14] = [
        ("*.{cs,vb}", &["a.cs", "x/a.vb"], &["a.", "a.cs,vb", "a.fs"]),
        ("a{,b}c", &["ac", "abc"], &["a,bc"]),
        ("{a,b{c,d}e}", &["a", "bce", "bde"], &["be", "bc", "ae"]),
        ("{a}", &["{a}"], &["a"]),
        ("{}", &["{}"], &[""]),
        ("{*}", &["{x}", "{}"], &["x"]),
        ("{a,b", &["{a,b"], &["a", "b"]),
        ("a,b}", &["a,b}"], &["a", "b"]),
        ("{a,{b}", &["{a,{b}"], &["a", "b"]),
        ("{a{b}c,d}", &["a{b}c", "d"], &["abc"]),
        ("{x/a,b}", &["x/a", "b"], &["y/x/a", "x/b"]),
        ("{[,]a,b}", &[",a", "b"], &["a"]),
        (r"\{a,b\}", &["{a,b}"], &["a", "b"]),
        (r"\*\", &[r"*\"], &["a"]),
    ];
    for (name, inside, outside) in cases {
        // Act
        let found = (inside.iter().all(|path| is_in_section(name, path)), outside.iter().any(|path| is_in_section(name, path)));

        // Assert
        assert_eq!(found, (true, false), "[{name}]");
    }
}

/// Covers CONVENTION-020: a number counts as a whole, without zeros in front.
#[test]
fn matches_when_the_pattern_has_a_range_should_compare_the_number() {
    let cases: [(&str, &[&str], &[&str]); 8] = [
        ("a{3..12}", &["a3", "a7", "a12"], &["a2", "a13", "a07", "a", "a3x", "a{3..12}"]),
        ("a{12..3}.cs", &["a3.cs", "x/a12.cs"], &["a13.cs"]),
        ("{-3..+3}", &["-3", "0", "3"], &["-4", "-0", "4", "00"]),
        ("{1..99999999999}", &["1", "99999999999"], &["0", "100000000000"]),
        ("{1..99999999999999999999999999}", &["1", "999999999999999999"], &["0", "99999999999999999999999999"]),
        ("{-99999999999999999999999999..1}", &["1", "-999999999999999999"], &["2"]),
        ("{a..c}", &["{a..c}"], &["b"]),
        ("{..}", &["{..}"], &["1"]),
    ];
    for (name, inside, outside) in cases {
        // Act
        let found = (inside.iter().all(|path| is_in_section(name, path)), outside.iter().any(|path| is_in_section(name, path)));

        // Assert
        assert_eq!(found, (true, false), "[{name}]");
    }
}

/// Covers CONVENTION-070.
#[test]
fn new_when_the_pattern_is_at_its_limit_should_take_only_what_is_not_longer() {
    // Arrange
    let longest = "a".repeat(1_024);

    // Act
    let taken = (SectionPattern::new(&longest).is_some(), SectionPattern::new(&format!("{longest}a")).is_some());

    // Assert
    assert_eq!(taken, (true, false));
}

/// Covers CONVENTION-071.
#[test]
fn matches_when_the_work_is_not_enough_should_say_so() {
    // Arrange
    let pattern = SectionPattern::new("*.cs").expect("the pattern is short");
    let path: Vec<char> = "/folder/a.cs".chars().collect();

    for work in [0, 5] {
        // Act
        let found = pattern.matches(&path, &mut { work });

        // Assert
        assert_eq!(found, None, "{work}");
    }
}
