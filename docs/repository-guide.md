<div align="center">

# Rust-Oleum

**A protective coating for your codebase.**

A code-quality ratchet for Rust codebases.
Existing debt is grandfathered. New debt fails the build. The baseline only shrinks.

</div>

## Install
```sh
cargo install rust-oleum
```

## Use
```sh
rust-oleum init   # scan the repo, write rust-oleum.toml: targets + a baseline of today's violations
rust-oleum        # the gate: exits non-zero on any NEW violation or regression
```

That's it. Commit `rust-oleum.toml` and put `rust-oleum` in CI. Refactor a
grandfathered offender and the gate makes you lock the gain in (run
`rust-oleum --tighten`): the ratchet tightens, and it never loosens.

## Agent improvement loop

For an agent-driven improvement loop, use `measure` and `compare`:
```sh
mkdir -p .rust-oleum
rust-oleum measure --output .rust-oleum/before.json
# Make one change, keeping the policy and existing tests intact.
rust-oleum measure --output .rust-oleum/candidate.json
rust-oleum compare --before .rust-oleum/before.json --after .rust-oleum/candidate.json
```

`measure` runs fresh workspace Clippy, explicitly enables every tracked lint,
and runs workspace tests and doctests. It requires a lockfile and publishes a
snapshot only after successful checks. Add `--coverage` to run `cargo-llvm-cov`;
this is required when the baseline contains coverage or CRAP debt. Snapshot
files are never overwritten. Measurements include existing debt even when the
ordinary gate would fail, so partial improvements are visible.

`compare` returns JSON and exits **0 for improved**, **1 for unchanged or
regressed**, and **2 for incomparable/invalid evidence**. Policy changes,
removed entities, changed existing tests, and incompatible measurement contexts
require review. Improving one metric cannot compensate for increasing another
metric's excess above its target. Reaching a target ends the reward for that
metric. Neither command edits the baseline.

See [AGENTS.md](../AGENTS.md) for the operating instructions and
[the agent protocol](agent-protocol.md) for schema, validation, and limits.

## What it checks

| Metric | Default target | Measured from |
|---|---|---|
| Cyclomatic complexity | ≤ 22 per function | source |
| Cognitive complexity | ≤ 22 per function | source |
| Halstead difficulty | ≤ 80 per function | source |
| Lines of code | ≤ 500 per file | source |
| `unsafe` blocks (`unsafe fn` counts 1) | 0 per function | source |
| Panic calls (`.unwrap()`, `.expect()`, `.unwrap_err()`, `.expect_err()`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, `assert!`/`assert_eq!`/`assert_ne!`) | 0 per function | source |
| Unexplained panics (`.unwrap()`, `.unwrap_err()`, `.expect("")`/`.expect_err("")`, message-less `panic!()`/`unreachable!()`/`assert!`/`assert_eq!`/`assert_ne!`, `todo!`, `unimplemented!`) | 0 per function | source |
| Lint suppressions (`#[allow]` / `#[expect]`, each lint counted) | 0 per function | source |
| Unjustified suppressions (anything but `#[expect(lint, reason = "...")]`) | 0 per function | source |
| Lint suppressions outside functions (`#![allow]`, on mods/impls/types) | 0 per file | source |
| Unjustified suppressions outside functions | 0 per file | source |
| Warning groups denied in source (`#![deny(warnings)]`, `#![deny(clippy::all)]`, ...) | 0 per file | source |
| `Rc` / `RefCell` / `Arc` / `Cell` / `Mutex` in a `pub` fn's parameter or return types, and `Box` as a whole parameter type | 0 per function | source |
| `get_`-prefixed getters (`pub fn get_x(&self)`) | 0 per function | source |
| Public error types (returned as `E` in a `pub fn`'s `Result<_, E>`) without an `std::error::Error` impl | 0 per type | source |
| Test coverage | 100% | `--coverage` lcov file |
| CRAP score | ≤ 25 per function | `--coverage` lcov file |
| Dead code | 0 findings per item, grandfathered | `--clippy-log` JSON |
| Redundant code | 0 findings per item, grandfathered | `--clippy-log` JSON |
| Any clippy / rustc lint, in [lint groups](#lint-groups) you define | `max` findings per item (default 0), grandfathered | `--clippy-log` JSON |
| Surviving mutants | 0 | `--mutants` outcomes file |

Source metrics work with zero setup and skip test code (`tests/`,
`*_tests.rs`, `#[cfg(test)]`). The rest gate only when you pass the input:
```sh
cargo llvm-cov --workspace --lcov --output-path lcov.info
cargo clippy --workspace --all-targets --message-format=json > clippy-log.json
cargo mutants --in-diff pr.diff

rust-oleum --coverage lcov.info --clippy-log clippy-log.json --mutants mutants.out/outcomes.json
```

Mutation reports must contain nonnegative integer `total_mutants`, `caught`,
`missed`, `timeout`, and `unviable` counts and an `outcomes` array. Missing or
malformed fields fail the run instead of being treated as zero survivors.

Dead code (`dead_code`, `unused_*`, `unreachable_*`) and redundant code
(`clippy::redundant_*`, `clippy::needless_*`, `clippy::duplicate*`, ...)
findings are tracked per item, not as a project total, so fixing one
warning doesn't pay for adding another. An item is
`"<lint>@<file>::<function>"` — the production function enclosing the
finding — or `"<lint>@<file>#L<line>"` for findings outside any function
(module-level imports, test code). Its value is the number of findings
under that key; identical diagnostics that cargo emits once per target
(lib, bin, test) count once. `rust-oleum init --clippy-log clippy-log.json`
grandfathers today's findings.

### Panics and suppressions: explained vs. bare

Both are counted twice, and the two counts gate independently:

- `panic_max` / `[baseline.panic]` count **every** panic call, exactly as
  before. `bare_panic_max` / `[baseline.bare_panic]` count the unexplained
  subset: a panic is explained when it says why it can't happen
  (`.expect("index checked above")`, `assert!(n > 0, "n = {n}")`,
  `panic!("...")`). A message that is not a string literal counts as
  explained; a blank literal does not. `todo!` and `unimplemented!` are
  always bare.
- `allow_max` / `file_allow_max` count every suppressed lint, as before.
  `bare_allow_max` / `file_bare_allow_max` count those not written as
  `#[expect(lint, reason = "...")]` — `#[expect]` warns once the lint stops
  firing, so a justified suppression can't silently outlive its reason.

With every target at its default of 0, a bare `.unwrap()` fails both rows
and `.expect("why")` fails only the total. To adopt the "explained panics are fine" policy, raise `panic_max`
and keep `bare_panic_max = 0`: converting `.unwrap()` to
`.expect("why")` then pays down the ratchet, while swallowing the error with
`.unwrap_or_default()` no longer looks like the only way to make progress.

### Public API checks

Where clippy is silent, rust-oleum checks a few
[Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) rules on
items declared `pub` (not `pub(crate)`; module reachability isn't
resolved, and trait-impl methods never count):

- wrapper types (`Rc`, `RefCell`, `Arc`, `Cell`, `Mutex`) in a `pub`
  fn's parameter or return types, each occurrence counted
  (`self: Arc<Self>` receivers excepted), and each parameter whose whole
  type is a `Box` (`p: Box<T>` or `p: &Box<T>`; take `T` or `impl Trait`).
  A returned `Box<dyn Trait>`, or one inside a parameter such as
  `&[Box<dyn Trait>]`, is not counted: it carries a set of types chosen at
  run time, which the caller cannot choose instead;
- `pub fn get_x(&self)` getters (`get_mut`, `get_ref`, `get_unchecked`,
  `get_unchecked_mut` are fine);
- error types defined in the crate and returned as `E` from a `pub` fn
  (or a `pub type ... = Result<_, E>` alias) that lack an
  `impl Error for E` or `#[derive(Error)]` / `#[derive(Snafu)]`. This is a
  crate-wide scan per `rust_roots` entry, matching types by name; the item
  key is `"<defining file>::<Type>"` with a value of 1 per offending type.

### Upgrading

New metrics default to a target of 0, so code that already violates one
fails the gate after upgrading even though the config still loads.
Grandfather it by running
`rust-oleum --write-baseline` and replacing the `[baseline]` section with
its output (or `rust-oleum init --force`).

### Lint groups

Dead and redundant code are two built-in groups. On top of them,
rust-oleum is opinionated: a config with no `[lint_groups]` section gets
the [BeautifulRust groups](#default-lint-groups-beautifulrust) below. Any
`[lint_groups]` table replaces them, so define your own groups, or write an
empty `[lint_groups]` to opt out. Each group gets its own report row and is
ratcheted per item exactly like dead code:
```toml
[lint_groups.panics]
lints = ["clippy::unwrap_used", "clippy::panic_in_result_fn"]
max = 0                    # allowed findings per item (default 0)

[lint_groups.style]
lints = ["clippy::needless_*"]   # a trailing * matches by prefix
```

Lint names are the codes clippy reports: `clippy::<name>` for clippy
lints, the bare name for rustc lints (`missing_docs`). Each lint may belong
to one group only: patterns in two groups that could match the same lint
(e.g. `clippy::needless_*` and `clippy::needless_bool`) are a config error.
A configured group takes precedence over the built-in groups, so the
`style` group above claims `clippy::needless_*` findings that would
otherwise count as redundant code. Grandfathered items go under
`[baseline.lint_groups.<group>]` with the same keys as dead code, and
violations are reported as `lints.<group>: ...`.

A lint only reaches the log if it is enabled, and many useful ones are
allow-by-default: enable them in `Cargo.toml`'s `[lints]` table or with
`-W` flags when producing the log.

### Default lint groups: BeautifulRust

rust-oleum's opinion of good Rust is
[BeautifulRust](https://github.com/morganlinton/BeautifulRust)'s. Its
groups apply whenever a config declares none, and `rust-oleum init` writes
them into the new config explicitly so they are easy to edit
(`init --preset none` writes an empty `[lint_groups]` instead). They are
inspired by the machine-checkable rules of
[BeautifulRust](https://github.com/morganlinton/BeautifulRust) (MIT),
pinned to its v1.6.0 lint list (commit `0166ad7`; see
[THIRD_PARTY_NOTICES](../THIRD_PARTY_NOTICES)). They use individual lint
names. Where BeautifulRust enables `clippy::all`, the preset names the
member lints the skill checks, because Clippy reports `clippy::len_zero`
and a pattern of `clippy::all` matches nothing. A test checks that the
installed clippy recognises every lint name in them.

| Group | Lints |
|---|---|
| `panics` | `clippy::unwrap_used`, `clippy::panic_in_result_fn`, `clippy::missing_assert_message` |
| `docs` | `missing_docs`, `clippy::missing_errors_doc`, `clippy::missing_panics_doc` |
| `api` | `clippy::fn_params_excessive_bools`, `clippy::struct_excessive_bools`, `clippy::ptr_arg`, `clippy::borrowed_box`, `clippy::from_over_into`, `clippy::len_without_is_empty`, `clippy::new_without_default`, `clippy::should_implement_trait`, `clippy::wrong_self_convention`, `clippy::clone_on_ref_ptr`, `clippy::rc_buffer`, `clippy::exhaustive_enums`, `missing_debug_implementations`, `unreachable_pub` |
| `casts` | `clippy::as_conversions`, `clippy::cast_possible_truncation`, `clippy::cast_sign_loss` |
| `unsafe_hygiene` | `clippy::undocumented_unsafe_blocks`, `clippy::multiple_unsafe_ops_per_block`, `unsafe_op_in_unsafe_fn`, `clippy::missing_safety_doc` |
| `suppressions` | `clippy::allow_attributes`, `clippy::allow_attributes_without_reason` |
| `leftovers` | `clippy::dbg_macro`, `clippy::todo`, `clippy::print_stdout`, `clippy::print_stderr` |
| `idioms` | `clippy::string_add`, `clippy::wildcard_imports`, `clippy::len_zero`, `clippy::mem_replace_with_default` |

The `clippy::all` members (`ptr_arg`, `borrowed_box`, `from_over_into`, `len_without_is_empty`, `new_without_default`, `should_implement_trait`, `wrong_self_convention`, `missing_safety_doc`, `len_zero`, `mem_replace_with_default`) are warn-by-default, so a normal `cargo clippy` log already contains them. The others are allow-by-default and count only when the log enables them.

Left out on purpose:

- `clippy::pedantic` and `rust_2018_idioms` are groups. The name matches no diagnostic. Pedantic membership is noisy and changes between toolchains. The useful `rust_2018_idioms` member, `elided_lifetimes_in_paths`, stays allow-by-default because rustc marks it as having known issues.
- These are allow, so there is nothing to ratchet: `clippy::expect_used` (an explained `expect` is the sanctioned form; the source panic metric still counts every `expect`), `clippy::module_name_repetitions`, `clippy::must_use_candidate`, `clippy::module_inception`, and `clippy::enum_glob_use`. `module_inception` is warn-by-default; the allow is what keeps a leaf module named after its main type quiet once `clippy::all` is on.
- `clippy::redundant_clone` stays in the built-in redundant-code group. A lint group would take those findings out of existing baselines.

`exhaustive_enums`, `missing_docs`, `missing_errors_doc`, `missing_panics_doc`, `print_stdout`, and `print_stderr` are the ones BeautifulRust marks for libraries. `exhaustive_enums` stays quiet in a binary. `print_stdout` and `print_stderr` are the wrong lint for a program whose job is to print; drop them from a binary's groups.

`init` prints the clippy command that enables them all:
```sh
cargo clippy --workspace --all-targets --message-format=json -- \
  -W clippy::unwrap_used -W clippy::panic_in_result_fn -W clippy::missing_assert_message \
  -W missing_docs -W clippy::missing_errors_doc -W clippy::missing_panics_doc \
  -W clippy::fn_params_excessive_bools -W clippy::struct_excessive_bools -W clippy::ptr_arg \
  -W clippy::borrowed_box -W clippy::from_over_into -W clippy::len_without_is_empty \
  -W clippy::new_without_default -W clippy::should_implement_trait -W clippy::wrong_self_convention \
  -W clippy::clone_on_ref_ptr -W clippy::rc_buffer -W clippy::exhaustive_enums \
  -W missing_debug_implementations -W unreachable_pub \
  -W clippy::as_conversions -W clippy::cast_possible_truncation -W clippy::cast_sign_loss \
  -W clippy::undocumented_unsafe_blocks -W clippy::multiple_unsafe_ops_per_block -W unsafe_op_in_unsafe_fn \
  -W clippy::missing_safety_doc \
  -W clippy::allow_attributes -W clippy::allow_attributes_without_reason \
  -W clippy::dbg_macro -W clippy::todo -W clippy::print_stdout -W clippy::print_stderr \
  -W clippy::string_add -W clippy::wildcard_imports -W clippy::len_zero \
  -W clippy::mem_replace_with_default \
  > clippy-log.json
```

or enable them once in `Cargo.toml` (BeautifulRust's `lints/lints.toml`
is a ready-made version of this block):
```toml
[lints.rust]
missing_docs = "warn"
missing_debug_implementations = "warn"
unreachable_pub = "warn"
unsafe_op_in_unsafe_fn = "warn"

[lints.clippy]
unwrap_used = "warn"
panic_in_result_fn = "warn"
# ... one line per clippy lint in the table above
```

and add a `clippy.toml` next to `Cargo.toml` so every `bool` parameter is
flagged and tests may unwrap and print:
```toml
max-fn-params-bools = 0
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-print-in-tests = true
```

## Fix hints

The gate's output is often read by coding agents, and a bare
`panic: src/x.rs::f = 2 exceeds target 0` invites the cheapest dodge. So
after the violations list, the gate prints one hint per failing metric (not
per violation) naming the proper fix, the dodge to avoid, and the rule it
comes from where there is one:
```text
how to fix:
  - panic: return an error with `?` or handle the `None`/`Err` case explicitly; `expect("why")` still counts, so keep one only as a reviewed baseline entry; don't hide the failure with `unwrap_or_default()` (BeautifulRust §5, Rust API Guidelines C-GOOD-ERR)
```

Loose or stale baseline entries get one hint to run `rust-oleum --tighten`.
The hints also appear in the `--github-summary` markdown and as `hints` in
the `--json` report. Citations point to
[BeautifulRust](https://github.com/morganlinton/BeautifulRust)'s
`rust-best-practices` skill, which distills the Rust API Guidelines,
Effective Rust and other guides. All hints live in one table in
`src/hints.rs`, keyed by the metric's violation prefix.

## CI (GitHub Actions)
```yaml
- run: cargo install rust-oleum --locked
- run: cargo llvm-cov --workspace --lcov --output-path lcov.info
- run: cargo clippy --workspace --all-targets --message-format=json > clippy-log.json
- run: rust-oleum --coverage lcov.info --clippy-log clippy-log.json --github-summary "$GITHUB_STEP_SUMMARY"
```

The `--github-summary` flag renders the metric table on the workflow run page.

**Enable the default lints before creating the baseline.** Most lints in
the default lint groups are off unless enabled, and a lint that never
reaches the log reads as "no findings". Produce the log with the `-W` flags
`init` prints (see [Default lint groups](#default-lint-groups-beautifulrust)),
or enable them in `Cargo.toml`'s `[lints]` table. Then create the baseline
from that log with `rust-oleum init --clippy-log clippy-log.json`, so
existing findings are grandfathered before the gate runs in CI.

**Warm caches.** If cargo considers your crates up to date (e.g. a cached
`target/`, or a prior `cargo check`), `cargo clippy` may lint nothing and
the log would silently report zero findings. rust-oleum refuses such a log:
when it holds no `compiler-message` records and no workspace crate was
rebuilt, the run fails with an error. Force a re-lint before producing it:
```yaml
- run: touch src/lib.rs   # or: cargo clean -p <your-crate>
- run: cargo clippy --workspace --all-targets --message-format=json > clippy-log.json
```

## How the ratchet works

`rust-oleum.toml` holds aspirational `[targets]` and a `[baseline]` listing
each existing violation at its current ceiling:
```toml
[targets]
cyclomatic_max = 22

[baseline.cyclomatic]
"src/parser.rs::parse_event" = 45   # grandfathered — may only go down

[baseline.dead_code]
"unused_variables@src/parser.rs::parse_event" = 2   # two findings in this fn
"unused_imports@src/lib.rs#L4" = 1                  # module-level finding

[baseline.redundant_code]
"clippy::redundant_clone@src/cli.rs::run" = 1

[baseline.lint_groups.panics]
"clippy::unwrap_used@src/cli.rs::run" = 3
```

Numeric targets and baseline values must be finite and nonnegative;
coverage percentages must be between 0 and 100 inclusive. Invalid values
are rejected before gating or rewriting the baseline.

The gate fails on a violation that is not in the baseline, or that exceeds
its grandfathered ceiling. For dead and redundant code and lint groups the
ceiling is a finding count per item, and `dead_code_max` /
`redundant_code_max` in `[targets]` (a group's own `max`) are the per-item
allowance (default 0). The coverage floor works the same way: measured
coverage may never drop below the baseline floor while you climb toward the
target.

The baseline must also stay tight, so improvements are locked in instead
of leaving room to slide back. The gate fails when:

- a ceiling is looser than the measured value (`parse_event` dropped from
  45 to 30 but its entry still says 45). Float metrics (Halstead, CRAP)
  compare at one decimal, with a tenth of slack;
- a grandfathered item now meets its target, so the entry is unnecessary;
- an entry matches no measured file or function (it was deleted or renamed);
- measured coverage is more than a point above the baseline floor, or
  meets the target.

Entries for metrics that weren't measured in a run (CRAP and coverage
without `--coverage`, dead/redundant code and lint groups without `--clippy-log`) are
left alone.

`rust-oleum --tighten` fixes all of this in place: it rewrites the
`[baseline]` section of `rust-oleum.toml` (everything above it is kept
byte-for-byte), removing stale entries and lowering loose ceilings. It
never grandfathers a regression or a new violation, so those still fail.
`rust-oleum --write-baseline` prints a freshly regenerated section instead.

## License

Apache-2.0 © Agent Workforce Incorporated
