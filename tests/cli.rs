//! End-to-end tests that run the real `rust-oleum` binary against a scratch
//! crate: `init`, the gate's exit codes and outputs, every optional input,
//! `--write-baseline`, and `--tighten`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A throwaway crate with one tidy function and one over-complex one.
struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let w = |rel: &str, content: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, content).unwrap();
        };
        w(
            "Cargo.toml",
            "[package]\nname = \"fx\"\nversion = \"0.1.0\"\n",
        );
        w(
            "src/lib.rs",
            "pub fn tidy(x: u8) -> u8 { x + 1 }\n\
             pub fn knotty(a: bool, b: bool, c: bool) -> u8 {\n\
             \x20   if a { if b { if c { 1 } else { 2 } } else { 3 } } else { 4 }\n\
             }\n",
        );
        Self { dir }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let p = self.root().join(rel);
        std::fs::write(&p, content).unwrap();
        p
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root().join(rel)).unwrap()
    }

    /// Targets strict enough that `knotty` violates cyclomatic/cognitive.
    fn strict_config(&self) {
        self.write(
            "rust-oleum.toml",
            "[targets]\ncyclomatic_max = 2\ncognitive_max = 2\n\n[sources]\nrust_roots = [\"src\"]\n",
        );
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rust-oleum"))
            .current_dir(self.root())
            .args(args)
            .output()
            .expect("spawn rust-oleum")
    }

    /// lcov covering `tidy` (line 1) fully and `knotty` (lines 2-4) not at all.
    fn lcov(&self) -> PathBuf {
        self.write(
            "lcov.info",
            "SF:src/lib.rs\nDA:1,3\nDA:2,0\nDA:3,0\nDA:4,0\nend_of_record\n",
        )
    }

    /// A clippy JSON log from a rebuilt local crate with one dead-code
    /// finding inside `tidy`.
    fn clippy_log(&self) -> PathBuf {
        self.write(
            "clippy.json",
            concat!(
                r#"{"reason":"compiler-artifact","package_id":"path+file:///fx#0.1.0","fresh":false}"#,
                "\n",
                r#"{"reason":"compiler-message","message":{"code":{"code":"unused_variables"},"message":"unused variable: `y`","spans":[{"file_name":"src/lib.rs","line_start":1,"column_start":5,"is_primary":true}]}}"#,
                "\n",
                r#"{"reason":"build-finished","success":true}"#,
                "\n",
            ),
        )
    }

    fn mutants(&self, missed: usize) -> PathBuf {
        self.write(
            "outcomes.json",
            &format!(
                r#"{{"total_mutants":3,"caught":{},"missed":{missed},"timeout":0,"unviable":0,
                    "outcomes":[{{"summary":"MissedMutant","scenario":{{"Mutant":{{"name":"src/lib.rs: replace + with -"}}}}}}]}}"#,
                3 - missed
            ),
        )
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn init_writes_config_then_refuses_to_clobber_without_force() {
    let fx = Fixture::new();
    let out = fx.run(&["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("wrote rust-oleum.toml"));
    let config = fx.read("rust-oleum.toml");
    assert!(config.contains("rust_roots = [\"src\"]"));
    // Default targets are generous enough that the fixture has no debt.
    assert!(!config.contains("[baseline.cyclomatic]"));

    let again = fx.run(&["init"]);
    assert!(!again.status.success());
    assert!(stderr(&again).contains("--force"));

    let forced = fx.run(&["init", "--force"]);
    assert!(forced.status.success(), "{}", stderr(&forced));
}

#[test]
fn init_with_inputs_grandfathers_coverage_crap_and_lints() {
    let fx = Fixture::new();
    let lcov = fx.lcov();
    let log = fx.clippy_log();
    let out = fx.run(&[
        "init",
        "--coverage",
        lcov.to_str().unwrap(),
        "--clippy-log",
        log.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let config = fx.read("rust-oleum.toml");
    assert!(config.contains("coverage_min_pct = 24.5"), "{config}");
    // knotty: cc 4, 0% covered => CRAP 4^2 + 4 = 20, under the 25 target,
    // so no CRAP entry is grandfathered.
    assert!(!config.contains("[baseline.crap]"), "{config}");
    assert!(
        config.contains("\"unused_variables@src/lib.rs::tidy\" = 1"),
        "{config}"
    );

    // The config it wrote passes its own gate with the same inputs.
    let gate = fx.run(&[
        "--coverage",
        lcov.to_str().unwrap(),
        "--clippy-log",
        log.to_str().unwrap(),
    ]);
    assert!(gate.status.success(), "{}", stderr(&gate));
    assert!(stdout(&gate).contains("coverage input: 4 instrumented lines"));
}

#[test]
fn gate_passes_with_exit_zero_and_prints_the_table() {
    let fx = Fixture::new();
    fx.write(
        "rust-oleum.toml",
        "[targets]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let out = fx.run(&[]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Cyclomatic complexity (per fn)"));
    assert!(text.contains("not measured"));
    assert!(stderr(&out).is_empty());
}

#[test]
fn invalid_numeric_policy_is_rejected_before_tightening() {
    let fx = Fixture::new();
    for (table, field, value) in [
        ("targets", "halstead_difficulty_max", "nan"),
        ("targets", "crap_max", "inf"),
        ("targets", "coverage_min_pct", "101.0"),
        ("baseline", "coverage_min_pct", "nan"),
        ("baseline.halstead", "\"src/lib.rs::tidy\"", "-1.0"),
        ("baseline.crap", "\"src/lib.rs::tidy\"", "inf"),
    ] {
        let mut config = "[sources]\nrust_roots = [\"src\"]\n".to_string();
        if table != "targets" {
            config.push_str("[targets]\n");
        }
        config.push_str(&format!("[{table}]\n{field} = {value}\n"));
        fx.write("rust-oleum.toml", &config);
        for args in [vec![], vec!["--tighten"]] {
            let out = fx.run(&args);
            assert!(!out.status.success(), "accepted {table}.{field} = {value}");
            assert!(
                stderr(&out).contains("validating config"),
                "{}",
                stderr(&out)
            );
            assert_eq!(fx.read("rust-oleum.toml"), config);
        }
    }
}

#[test]
fn malformed_mutation_report_cannot_pass_as_zero_survivors() {
    let fx = Fixture::new();
    assert!(fx.run(&["init"]).status.success());
    fx.write("outcomes.json", "{}");
    let out = fx.run(&["--mutants", "outcomes.json"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("parsing mutants outcomes"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn error_unwraps_are_gated_as_panics() {
    let fx = Fixture::new();
    assert!(fx.run(&["init"]).status.success());
    fx.write(
        "src/lib.rs",
        "pub fn f(x: Result<(), ()>) { x.unwrap_err(); x.expect_err(\"error\"); }",
    );
    let out = fx.run(&[]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("panic: src/lib.rs::f = 2"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn gate_fails_with_exit_one_and_writes_json_and_summary() {
    let fx = Fixture::new();
    fx.strict_config();
    let json = fx.root().join("report.json");
    let summary = fx.root().join("summary.md");
    std::fs::write(&summary, "existing\n").unwrap();
    let out = fx.run(&[
        "--json",
        json.to_str().unwrap(),
        "--github-summary",
        summary.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("quality gate violations:"), "{err}");
    assert!(
        err.contains("cyclomatic: src/lib.rs::knotty = 4 exceeds target 2 (new violation)"),
        "{err}"
    );

    // One hint per metric, after the violations.
    assert!(
        err.contains("(new violation)\nhow to fix:\n  - cyclomatic: extract named helper fns"),
        "{err}"
    );
    assert!(err.contains("\n  - cognitive: flatten nesting"), "{err}");
    assert_eq!(err.matches("how to fix:").count(), 1, "{err}");

    let report: serde_json::Value = serde_json::from_str(&fx.read("report.json")).unwrap();
    assert_eq!(report["violations"].as_array().unwrap().len(), 2);
    assert_eq!(report["hints"][0]["metric"], "cyclomatic");
    assert_eq!(report["hints"].as_array().unwrap().len(), 2);
    assert_eq!(report["rows"][0]["passes_gate"], false);

    // Summary is appended, not truncated, and marks the failing rows.
    let md = fx.read("summary.md");
    assert!(
        md.starts_with("existing\n### rust-oleum quality gate"),
        "{md}"
    );
    assert!(
        md.contains("| Cyclomatic complexity (per fn) | 4 | <= 2 | ⚠️ | ❌ |"),
        "{md}"
    );
    assert!(md.contains("**Violations:**"), "{md}");
    assert!(
        md.contains("(new violation)\n\n**How to fix:**\n- **cyclomatic**: extract"),
        "{md}"
    );
    assert!(md.contains("\n- **cognitive**: flatten nesting"), "{md}");
}

#[test]
fn github_summary_without_violations_has_no_violations_section() {
    let fx = Fixture::new();
    fx.write(
        "rust-oleum.toml",
        "[targets]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let summary = fx.root().join("summary.md");
    let out = fx.run(&["--github-summary", summary.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    let md = fx.read("summary.md");
    assert!(md.contains("| ✅ | ✅ |"), "{md}");
    assert!(!md.contains("**Violations:**"), "{md}");
    assert!(!md.contains("How to fix"), "{md}");
}

#[test]
fn coverage_and_mutants_inputs_gate_their_rows() {
    let fx = Fixture::new();
    fx.write(
        "rust-oleum.toml",
        "[targets]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let lcov = fx.lcov();
    let mutants = fx.mutants(1);
    let out = fx.run(&[
        "--coverage",
        lcov.to_str().unwrap(),
        "--mutants",
        mutants.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.contains("coverage: 25.00% is below the enforced floor 100.00%"),
        "{err}"
    );
    assert!(!err.contains("crap:"), "{err}");
    assert!(
        err.contains("mutants: 1 surviving mutants (max 0): src/lib.rs: replace + with -"),
        "{err}"
    );
    let text = stdout(&out);
    assert!(text.contains("3 tested, 2 caught, 0 unviable"), "{text}");

    // With every mutant caught the mutants row passes.
    let mutants = fx.mutants(0);
    let out = fx.run(&["--mutants", mutants.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn clippy_log_findings_are_gated_per_item() {
    let fx = Fixture::new();
    fx.write(
        "rust-oleum.toml",
        "[targets]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let log = fx.clippy_log();
    let out = fx.run(&["--clippy-log", log.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("dead code: unused_variables@src/lib.rs::tidy = 1 exceeds target 0"),
        "{}",
        stderr(&out)
    );

    // An empty log (nothing rebuilt) is rejected rather than passing.
    let empty = fx.write("empty.json", "");
    let out = fx.run(&["--clippy-log", empty.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("warm cargo cache"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn write_baseline_prints_a_section_without_gating() {
    let fx = Fixture::new();
    fx.strict_config();
    let out = fx.run(&["--write-baseline"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with("[baseline]\n"), "{text}");
    assert!(
        text.contains("[baseline.cyclomatic]\n\"src/lib.rs::knotty\" = 4"),
        "{text}"
    );
    assert!(
        text.contains("[baseline.cognitive]\n\"src/lib.rs::knotty\" = 9"),
        "{text}"
    );
    // Pasting it back yields a passing config.
    let config = format!("{}{}", fx.read("rust-oleum.toml"), text);
    fx.write("rust-oleum.toml", &config);
    assert!(fx.run(&[]).status.success());
}

#[test]
fn tighten_rewrites_the_config_in_place() {
    let fx = Fixture::new();
    fx.write(
        "rust-oleum.toml",
        "# keep me\n[targets]\ncyclomatic_max = 2\ncognitive_max = 2\n\n[sources]\nrust_roots = [\"src\"]\n\n\
         [baseline]\n\n[baseline.cyclomatic]\n\"src/lib.rs::knotty\" = 99\n\"src/lib.rs::gone\" = 7\n\n\
         [baseline.cognitive]\n\"src/lib.rs::knotty\" = 9\n",
    );
    // Loose and unmatched entries fail the gate first.
    let gate = fx.run(&[]);
    assert_eq!(gate.status.code(), Some(1));
    assert!(stderr(&gate).contains("below its grandfathered ceiling 99"));
    assert!(stderr(&gate).contains("matches no function"));
    assert!(
        stderr(&gate).contains("how to fix:\n  - baseline: run `rust-oleum --tighten`"),
        "{}",
        stderr(&gate)
    );

    let out = fx.run(&["--tighten"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("tightened baseline: 1 entries removed, 1 lowered"),
        "{}",
        stdout(&out)
    );
    let config = fx.read("rust-oleum.toml");
    assert!(config.starts_with("# keep me\n"), "{config}");
    assert!(config.contains("\"src/lib.rs::knotty\" = 4\n"), "{config}");
    assert!(!config.contains("gone"), "{config}");
    assert!(fx.run(&[]).status.success());
}

#[test]
fn tighten_refuses_a_config_with_tables_after_the_baseline() {
    let fx = Fixture::new();
    fx.write(
        "rust-oleum.toml",
        "[targets]\n\n[baseline]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let before = fx.read("rust-oleum.toml");
    let out = fx.run(&["--tighten"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("move the [baseline] tables to the end of the file"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fx.read("rust-oleum.toml"), before);
}

#[test]
fn custom_config_path_and_missing_config_error() {
    let fx = Fixture::new();
    fx.write(
        "alt.toml",
        "[targets]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    assert!(fx.run(&["--config", "alt.toml"]).status.success());

    let out = fx.run(&[]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("reading config"), "{}", stderr(&out));
}

#[test]
fn bare_panics_are_gated_alongside_the_unchanged_panic_metric() {
    let fx = Fixture::new();
    fx.write(
        "src/lib.rs",
        "pub fn a(x: Option<u8>) -> u8 { x.expect(\"caller checked is_some\") }\n\
         pub fn b(x: Option<u8>) -> u8 { x.unwrap() }\n",
    );
    // A config written before bare_panic existed: panics grandfathered via
    // [baseline.panic] still load and still pass the panic row.
    fx.write(
        "rust-oleum.toml",
        "[targets]\npanic_max = 0\n\n[sources]\nrust_roots = [\"src\"]\n\n\
         [baseline.panic]\n\"src/lib.rs::a\" = 1\n\"src/lib.rs::b\" = 1\n",
    );
    let out = fx.run(&[]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.contains("bare_panic: src/lib.rs::b = 1 exceeds target 0 (new violation)"),
        "{err}"
    );
    assert!(!err.contains("src/lib.rs::a"), "{err}");
    assert!(!err.contains("  - panic:"), "{err}");

    // The regenerated baseline grandfathers only the unexplained one.
    let text = stdout(&fx.run(&["--write-baseline"]));
    assert!(
        text.contains("[baseline.bare_panic]\n\"src/lib.rs::b\" = 1\n"),
        "{text}"
    );

    // Allowing explained panics: only the bare `.unwrap()` still fails.
    fx.write(
        "rust-oleum.toml",
        "[targets]\npanic_max = 1000\nbare_panic_max = 0\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let out = fx.run(&[]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("bare_panic: src/lib.rs::b = 1"), "{err}");
    let (violations, _) = err.split_once("how to fix:\n").unwrap();
    assert_eq!(violations.matches("\n  - ").count(), 1, "{err}");
    let table = stdout(&out);
    assert!(table.contains("Unexplained panics (per fn)"), "{table}");
}

/// BeautifulRust's deliberately messy `inventory.rs` (see
/// `tests/fixtures/beautiful_rust_inventory/README.md`) in a temp crate.
fn beautiful_rust_inventory() -> Fixture {
    let fx = Fixture::new();
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/beautiful_rust_inventory/src/lib.rs");
    std::fs::copy(src, fx.root().join("src/lib.rs")).unwrap();
    fx.write(
        "Cargo.toml",
        "[package]\nname = \"inventory\"\nversion = \"0.1.0\"\n",
    );
    fx
}

/// What the gate catches in the BeautifulRust inventory fixture today:
/// (violation key, baseline table, item, value). When a metric starts
/// flagging one of the smells below, add its rows here.
///
/// BeautifulRust smells in the fixture that rust-oleum does not detect yet:
/// - bool parameters (`add_item(.., perishable: bool)`, `report(verbose: bool)`)
///   where an enum would name the choice (the `api` lint group catches them
///   with `--clippy-log`);
/// - clippy findings the source walk does not see: `&String` / `&Vec`
///   (`clippy::ptr_arg`), `len() == 0` (`clippy::len_zero`), `new` without
///   `Default` (`clippy::new_without_default`). The default lint groups
///   count them once a clippy log is passed. (`needless_bool` and
///   `redundant_field_names` count as redundant code with `--clippy-log`;
///   this test runs the source metrics only.);
/// - check-then-unwrap (`is_some()` followed by `unwrap()`);
/// - the error enum's `Other(String)` catch-all; public fields; missing
///   `# Errors` docs;
/// - string building with `+` instead of `format!` (the `idioms` group
///   catches `clippy::string_add` once the clippy log enables it).
const INVENTORY_CATCHES: &[(&str, &str, &str, u32)] = &[
    ("panic", "panic", "src/lib.rs::Inventory::get_item", 1),
    ("panic", "panic", "src/lib.rs::Inventory::load", 1),
    ("panic", "panic", "src/lib.rs::Inventory::parse_line", 2),
    ("panic", "panic", "src/lib.rs::Inventory::restock", 1),
    ("panic", "panic", "src/lib.rs::Inventory::total_value", 1),
    (
        "bare_panic",
        "bare_panic",
        "src/lib.rs::Inventory::get_item",
        1,
    ),
    ("bare_panic", "bare_panic", "src/lib.rs::Inventory::load", 1),
    (
        "bare_panic",
        "bare_panic",
        "src/lib.rs::Inventory::parse_line",
        2,
    ),
    (
        "bare_panic",
        "bare_panic",
        "src/lib.rs::Inventory::restock",
        1,
    ),
    (
        "bare_panic",
        "bare_panic",
        "src/lib.rs::Inventory::total_value",
        1,
    ),
    // `Rc<RefCell<Inventory>>` returned from `new` and `load`.
    (
        "pub_wrapper",
        "pub_wrapper",
        "src/lib.rs::Inventory::new",
        2,
    ),
    (
        "pub_wrapper",
        "pub_wrapper",
        "src/lib.rs::Inventory::load",
        2,
    ),
    ("deny_warnings", "deny_warnings", "src/lib.rs", 1),
    (
        "missing_error_impl",
        "missing_error_impl",
        "src/lib.rs::InventoryError",
        1,
    ),
];

#[test]
fn beautiful_rust_inventory_init_grandfathers_what_the_gate_catches() {
    let fx = beautiful_rust_inventory();
    let out = fx.run(&["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let summary = format!("grandfathered {} baseline entries", INVENTORY_CATCHES.len());
    assert!(stdout(&out).contains(&summary), "{}", stdout(&out));
    let config = fx.read("rust-oleum.toml");
    for (_, table, item, value) in INVENTORY_CATCHES {
        // The entry sits in its own table: before the next `[` header.
        let (_, table_body) = config.split_once(&format!("[baseline.{table}]\n")).unwrap();
        let table_body = table_body.split("\n[").next().unwrap();
        let entry = format!("\"{item}\" = {value}\n");
        assert!(table_body.contains(&entry), "{entry} in {config}");
    }
    // The config init wrote passes its own gate.
    let gate = fx.run(&[]);
    assert!(gate.status.success(), "{}", stderr(&gate));
}

#[test]
fn beautiful_rust_inventory_gate_flags_each_catch_with_a_fix_hint() {
    let fx = beautiful_rust_inventory();
    fx.write(
        "rust-oleum.toml",
        "[targets]\n\n[sources]\nrust_roots = [\"src\"]\n",
    );
    let out = fx.run(&[]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    for (metric, _, item, value) in INVENTORY_CATCHES {
        let line = format!("  - {metric}: {item} = {value} exceeds target");
        assert!(err.contains(&line), "{line} in {err}");
    }
    let (violations, hints) = err.split_once("how to fix:\n").unwrap();
    assert_eq!(
        violations.matches("\n  - ").count(),
        INVENTORY_CATCHES.len(),
        "{err}"
    );
    // One hint per metric, not per violation.
    let metrics: std::collections::BTreeSet<&str> =
        INVENTORY_CATCHES.iter().map(|(m, ..)| *m).collect();
    assert_eq!(hints.lines().count(), metrics.len(), "{err}");
    assert!(
        hints.starts_with("  - panic: return an error with `?`"),
        "{err}"
    );
}

/// One clippy `compiler-message` line for `code` at `src/lib.rs:line`.
fn diag(code: &str, line: usize) -> String {
    format!(
        r#"{{"reason":"compiler-message","message":{{"code":{{"code":"{code}"}},"message":"m","spans":[{{"file_name":"src/lib.rs","line_start":{line},"column_start":1,"is_primary":true}}]}}}}"#
    ) + "\n"
}

#[test]
fn init_with_preset_ratchets_lint_groups_end_to_end() {
    let fx = Fixture::new();
    let log = fx.write(
        "clippy.json",
        &(diag("clippy::unwrap_used", 1) + &diag("missing_docs", 2) + &diag("clippy::ptr_arg", 2)),
    );
    let log = log.to_str().unwrap();
    let out = fx.run(&["init", "--preset", "beautiful-rust", "--clippy-log", log]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("cargo clippy --workspace --all-targets --message-format=json -- -W clippy::unwrap_used"),
        "{text}"
    );
    assert!(text.contains("max-fn-params-bools = 0"), "{text}");
    let config = fx.read("rust-oleum.toml");
    assert!(config.contains("[lint_groups.unsafe_hygiene]"), "{config}");
    assert!(
        config.contains(
            "[baseline.lint_groups.panics]\n\"clippy::unwrap_used@src/lib.rs::tidy\" = 1\n"
        ),
        "{config}"
    );
    assert!(
        config.contains("[baseline.lint_groups.api]\n\"clippy::ptr_arg@src/lib.rs::knotty\" = 1\n"),
        "{config}"
    );

    // The written config passes with the same log, and the summary shows
    // one row per group.
    let summary = fx.root().join("summary.md");
    let summary_arg = summary.to_str().unwrap();
    let gate = fx.run(&["--clippy-log", log, "--github-summary", summary_arg]);
    assert!(gate.status.success(), "{}", stderr(&gate));
    assert!(stdout(&gate).contains("Lint group: panics"));
    let md = fx.read("summary.md");
    assert!(
        md.contains("| Lint group: docs | 1 | <= 0/item | ⚠️ | ✅ |"),
        "{md}"
    );
    assert!(
        md.contains("| Lint group: casts | 0 | <= 0/item | ✅ | ✅ |"),
        "{md}"
    );

    // A new finding in a group fails; a fixed one leaves a stale entry.
    let worse = fx.write(
        "worse.json",
        &(diag("clippy::unwrap_used", 1)
            + &diag("clippy::dbg_macro", 3)
            + &diag("clippy::ptr_arg", 2)),
    );
    let worse = worse.to_str().unwrap();
    let out = fx.run(&["--clippy-log", worse]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.contains("lints.leftovers: clippy::dbg_macro@src/lib.rs::knotty = 1 exceeds target 0 (new violation)"),
        "{err}"
    );
    assert!(
        err.contains(
            "lints.docs: baseline entry missing_docs@src/lib.rs::knotty matches no finding"
        ),
        "{err}"
    );

    // --tighten drops the fixed entry but never grandfathers the new one.
    let out = fx.run(&["--tighten", "--clippy-log", worse]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("1 entries removed, 0 lowered; 1 new"),
        "{}",
        stdout(&out)
    );
    let config = fx.read("rust-oleum.toml");
    assert!(!config.contains("[baseline.lint_groups.docs]"), "{config}");
    assert!(!config.contains("dbg_macro@"), "{config}");
    assert!(config.contains("[lint_groups.docs]"), "{config}");
    assert_eq!(fx.run(&["--clippy-log", worse]).status.code(), Some(1));
    let clean = fx.write(
        "clean.json",
        &(diag("clippy::unwrap_used", 1) + &diag("clippy::ptr_arg", 2)),
    );
    let out = fx.run(&["--clippy-log", clean.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn custom_lint_groups_match_prefixes_and_reject_overlaps() {
    let fx = Fixture::new();
    let base = "[targets]\n\n[lint_groups.style]\nlints = [\"clippy::needless_*\"]\nmax = 1\n\n";
    fx.write(
        "rust-oleum.toml",
        &format!("{base}[sources]\nrust_roots = [\"src\"]\n"),
    );
    // Two findings in `knotty` exceed the per-item max of 1; the group
    // claims them from the built-in redundant-code group.
    let log = fx.write(
        "clippy.json",
        &(diag("clippy::needless_return", 3)
            + &diag("clippy::needless_return", 4)
            + &diag("clippy::needless_bool", 3)
            + &diag("clippy::needless_return", 1)),
    );
    let out = fx.run(&["--clippy-log", log.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.contains(
            "lints.style: clippy::needless_return@src/lib.rs::knotty = 2 exceeds target 1"
        ),
        "{err}"
    );
    assert!(!err.contains("redundant code:"), "{err}");
    assert!(!err.contains("needless_bool"), "{err}");
    assert!(!err.contains("::tidy"), "{err}");
    // Without a log the group's row is reported as not measured.
    let out = fx.run(&[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Lint group: style"));

    fx.write(
        "rust-oleum.toml",
        &format!(
            "{base}[lint_groups.other]\nlints = [\"clippy::needless_bool\"]\n\n[sources]\nrust_roots = [\"src\"]\n"
        ),
    );
    let out = fx.run(&[]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains(
            "`clippy::needless_*` in [lint_groups.style] overlaps `clippy::needless_bool`"
        ),
        "{}",
        stderr(&out)
    );

    let out = fx.run(&["init", "--force", "--preset", "nope"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("beautiful-rust"), "{}", stderr(&out));
}

/// Every lint in the preset must be one the installed clippy recognises.
/// Lint names change between toolchains (lints get renamed, removed or moved
/// between groups), and clippy simply never reports a lint it doesn't know.
/// So this runs the flags `init` prints and fails on the warnings rustc gives
/// for unknown, renamed or removed lints named on the command line (`-D` does
/// not apply to those, so the check reads the diagnostics).
#[test]
fn preset_lints_are_known_to_the_installed_clippy() {
    let fx = Fixture::new();
    let out = fx.run(&["init", "--preset", "beautiful-rust"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    let command = text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("cargo clippy "))
        .expect("init prints the clippy command");
    let (_, flags) = command.split_once(" -- ").unwrap();
    let flags: Vec<&str> = flags.split_whitespace().take_while(|t| *t != ">").collect();
    assert_eq!(flags.iter().filter(|f| **f == "-W").count(), 37);

    // Isolate the nested build from this test run's own instrumentation
    // and target directory.
    let target = fx.root().join("target");
    let mut cmd = Command::new(env!("CARGO"));
    for var in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "LLVM_PROFILE_FILE",
        "CARGO_LLVM_COV",
        "CARGO_LLVM_COV_TARGET_DIR",
    ] {
        cmd.env_remove(var);
    }
    let out = cmd
        .current_dir(fx.root())
        .env("CARGO_TARGET_DIR", &target)
        .args(["clippy", "--quiet", "--offline", "--"])
        .args(&flags)
        .output()
        .expect("spawn cargo clippy");
    let err = stderr(&out);
    assert!(out.status.success(), "{err}");
    for bad in ["unknown lint", "has been renamed", "has been removed"] {
        assert!(!err.contains(bad), "{err}");
    }
}
