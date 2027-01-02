/// The plan and the execution use the same classification. Never infer a
/// runner from an arbitrary occurrence of "test" in a command's arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Check {
    CargoTest,
    SwiftTest,
    Unittest,
    Pytest,
    GoTest,
    NodeTest,
    Auxiliary,
    Unknown,
}
impl Check {
    pub(super) fn identify(kind: &str, cmd: &[String]) -> Self {
        let args: Vec<_> = cmd[1..].iter().map(String::as_str).collect();
        let args = args.as_slice();
        match (kind, cmd[0].as_str()) {
            ("swift", "swiftc") if args.first() == Some(&"-parse-as-library") => Self::SwiftTest,
            ("swift", "swiftc") | ("node", "node")
                if cmd.get(1).is_some_and(|a| {
                    a == "-typecheck" || a == "node_modules/typescript/bin/tsc"
                }) =>
            {
                Self::Auxiliary
            }
            ("rust", "cargo") => {
                let subcommand = args.iter().find(|arg| !arg.starts_with(['-', '+']));
                match subcommand.copied() {
                    Some("test") => Self::CargoTest,
                    Some("build" | "fmt" | "check" | "clippy") => Self::Auxiliary,
                    _ => Self::Unknown,
                }
            }
            ("rust", "rustfmt") | ("python", "ruff") | ("node", "tsc") => Self::Auxiliary,
            ("python", "python3") => {
                let mut it = args
                    .iter()
                    .copied()
                    .skip_while(|a| matches!(*a, "-B" | "-I" | "-E" | "-s" | "-q" | "-O" | "-u"));
                match (it.next(), it.next()) {
                    (Some("-m"), Some("unittest")) => Self::Unittest,
                    (Some("-m"), Some("pytest")) => Self::Pytest,
                    (Some("-m"), Some("compileall" | "py_compile")) => Self::Auxiliary,
                    _ if args.starts_with(&["-B", "-W", "error", "-m", "compileall"]) => {
                        Self::Auxiliary
                    }
                    _ => Self::Unknown,
                }
            }
            ("python", "pytest") => Self::Pytest,
            ("node", "node") => match args.first().copied() {
                Some("--test") => Self::NodeTest,
                Some("--check" | "-c") => Self::Auxiliary,
                _ => Self::Unknown,
            },
            ("node", "npm") => {
                let mut it = args.iter().copied().skip_while(|a| a.starts_with('-'));
                let subcommand = match it.next() {
                    Some("run" | "run-script") => it.next(),
                    other => other,
                };
                match subcommand {
                    Some("test") => Self::NodeTest,
                    Some("lint" | "build") => Self::Auxiliary,
                    _ => Self::Unknown,
                }
            }
            ("go", "go") => match args.first().copied() {
                Some("test") => Self::GoTest,
                Some("vet" | "build" | "fmt") => Self::Auxiliary,
                _ => Self::Unknown,
            },
            _ => Self::Unknown,
        }
    }

    pub(super) fn count(self, out: &str) -> Option<usize> {
        Some(match self {
            Self::SwiftTest => out.lines().filter(|s| *s == "LEGION_TEST_OK").count(),
            Self::CargoTest => out
                .lines()
                .filter_map(|s| {
                    s.strip_prefix("test result: ok. ")?
                        .split_once(" passed")
                        .map(|p| p.0)
                })
                .try_fold(0usize, |sum, n| sum.checked_add(n.parse().ok()?))
                .unwrap_or(0),
            Self::Unittest => unittest_passes(out).unwrap_or(0),
            Self::Pytest => pytest_passes(out).unwrap_or(0),
            Self::GoTest => out.lines().filter(|s| s.starts_with("--- PASS:")).count(),
            Self::NodeTest => node_count(out),
            Self::Auxiliary | Self::Unknown => return None,
        })
    }
}

// unittest reports expected failures in the successful footer. Count only
// actual passes and reject ambiguous or inconsistent totals.
fn unittest_passes(out: &str) -> Option<usize> {
    let mut lines = out.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    let footer = lines.next()?;
    let (n, suffix) = lines.next()?.strip_prefix("Ran ")?.split_once(' ')?;
    let mut passed: usize = n.parse().ok()?;
    if !(suffix.starts_with("test in ") || suffix.starts_with("tests in "))
        || lines.any(|l| l.starts_with("Ran ") && l.contains(" in "))
    {
        return None;
    }
    if footer == "OK" {
        return Some(passed);
    }
    let mut seen = std::collections::BTreeSet::new();
    for field in footer.strip_prefix("OK (")?.strip_suffix(')')?.split(',') {
        let (key, value) = field.trim().split_once('=')?;
        if !matches!(key, "skipped" | "expected failures") || !seen.insert(key) {
            return None;
        }
        passed = passed.checked_sub(value.parse().ok()?)?;
    }
    Some(passed)
}
fn node_count(out: &str) -> usize {
    out.lines()
        .rev()
        .find_map(|s| {
            let s = s.trim();
            if let Some(n) = s
                .strip_prefix("# pass ")
                .or_else(|| s.strip_prefix("ℹ pass "))
            {
                return n.trim().parse().ok();
            }
            if s.starts_with("Tests:") || s.starts_with("Tests ") {
                return s
                    .split_once(" passed")?
                    .0
                    .split_whitespace()
                    .last()?
                    .parse()
                    .ok();
            }
            None
        })
        .unwrap_or(0)
}

#[test]
fn rejects_empty_skipped_and_ambiguous_test_summaries() {
    assert_eq!(
        Check::NodeTest.count("# tests 2\n# pass 0\n# skipped 2"),
        Some(0)
    );
    assert_eq!(
        Check::Unittest.count("Ran 3 tests in 0s\nOK (skipped=3)"),
        Some(0)
    );
    assert_eq!(
        Check::CargoTest.count("test result: ok. 0 passed; 1 ignored"),
        Some(0)
    );
    assert_eq!(Check::GoTest.count("? project [no test files]"), Some(0));
    assert_eq!(Check::NodeTest.count("done"), Some(0));
}

#[test]
fn unittest_counts_only_real_successes() {
    for (text, expected) in [
        ("Ran 1 test in 0.001s\n\nOK (expected failures=1)", 0),
        ("Ran 2 tests in 0s\nOK (skipped=1, expected failures=1)", 0),
        ("Ran 5 tests in 0s\nOK (skipped=1, expected failures=2)", 2),
        ("Ran 2 tests in 0s\nOK (expected failures=1)", 1),
        ("Ran 1 test in 0s\nOK", 1),
        ("Ran 1 test in 0s\nOK (unexpected successes=1)", 0),
        ("Ran 2 tests in 0s\nOK (skipped=1, skipped=1)", 0),
        ("Ran 2 tests in 0s\nOK (expected failures=oops)", 0),
        ("Ran 1 test in 0s\nOK\nRan 2 tests in 0s\nOK", 0),
        ("Ran 2 tests in 0s\nOK (skipped=3)", 0),
    ] {
        assert_eq!(Check::Unittest.count(text), Some(expected), "{text}");
    }
}

// Only pytest's final nonempty stdout line can attest passes.
fn pytest_passes(out: &str) -> Option<usize> {
    let footer = out
        .lines()
        .rev()
        .map(str::trim)
        .find(|s| !s.is_empty())?
        .trim_matches('=')
        .trim();
    let (counts, elapsed) = footer.rsplit_once(" in ")?;
    let seconds = elapsed.strip_suffix('s')?;
    if !seconds.bytes().all(|c| c.is_ascii_digit() || c == b'.')
        || !seconds.parse::<f64>().ok()?.is_finite()
    {
        return None;
    }
    let mut passes = None;
    for field in counts.split(',') {
        let (n, label) = field.trim().split_once(' ')?;
        let n = n.parse::<usize>().ok()?;
        match label {
            "passed" if passes.is_none() => passes = Some(n),
            "skipped" | "deselected" | "xfailed" | "xpassed" | "warning" | "warnings" | "rerun"
            | "reruns" => {}
            _ => return None,
        }
    }
    passes
}

#[test]
fn pytest_requires_a_final_success_summary() {
    for s in [
        "fake 99 passed\n1 skipped in 0.02s",
        "9 passed in 1.0s\ntrailing log",
        "5 passed",
        "1 passed, 1 failed in 0.02s",
        "1 passed, 4 passed in 1s",
    ] {
        assert_eq!(Check::Pytest.count(s), Some(0), "{s}");
    }
    assert_eq!(
        Check::Pytest.count("99 passed\n=== 2 passed, 3 skipped, 1 warning in 0.05s ===\n"),
        Some(2)
    );
}
