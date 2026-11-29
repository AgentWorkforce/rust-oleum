//! Lint group presets for `rust-oleum init --preset`, and the default
//! lint groups a config gets when it declares none.
//!
//! A preset is a set of `[lint_groups]` tables plus the clippy setup that
//! makes those lints show up in the `--clippy-log` (many are
//! allow-by-default, and an unemitted lint can't be ratcheted).
//! BeautifulRust is the default: rust-oleum's opinion of good Rust.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::config::LintGroup;

/// A named lint group inside a preset.
struct GroupDef {
    name: &'static str,
    lints: &'static [&'static str],
}

// The lint list and clippy.toml settings below are derived from the
// individual lints in BeautifulRust v1.6.0 (commit 0166ad7),
// `lints/lints.toml` and `lints/clippy.toml`:
// https://github.com/morganlinton/BeautifulRust
//
// `clippy::all` is not listed as a name. Clippy emits the member lint's
// code (`clippy::len_zero`), and the gate matches that code, so a group
// name would count nothing. The members the skill checks are named below
// (`ptr_arg`, `borrowed_box`, `from_over_into`, `len_without_is_empty`,
// `new_without_default`, `should_implement_trait`, `wrong_self_convention`,
// `missing_safety_doc`, `len_zero`, `mem_replace_with_default`). They are
// warn-by-default, so a normal `cargo clippy` log already contains them.
//
// Left out on purpose:
// - `clippy::pedantic` and `rust_2018_idioms`, same reason: the group name
//   matches no diagnostic. Pedantic membership is also noisy and moves
//   between toolchains. `elided_lifetimes_in_paths`, the useful
//   `rust_2018_idioms` member, stays allow-by-default because rustc marks
//   it as having known issues;
// - allow-level names, which emit nothing to ratchet: `clippy::expect_used`
//   (an explained `expect` is the sanctioned form; the source panic metric
//   still counts it), `clippy::module_name_repetitions`,
//   `clippy::must_use_candidate`, `clippy::module_inception`, and
//   `clippy::enum_glob_use`;
// - `clippy::redundant_clone`, which already matches the built-in
//   redundant-code prefix. A configured group would take those findings
//   away from existing baselines.
//
// MIT License
//
// Copyright (c) 2026 Morgan Linton
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

/// BeautifulRust's machine-checkable lints, grouped by intent. A few
/// warn-by-default `clippy::all` members are named individually: upstream
/// gets them by enabling the group, and the group name itself matches no
/// diagnostic.
const BEAUTIFUL_RUST: &[GroupDef] = &[
    GroupDef {
        name: "panics",
        lints: &[
            "clippy::unwrap_used",
            "clippy::panic_in_result_fn",
            "clippy::missing_assert_message",
        ],
    },
    GroupDef {
        name: "docs",
        lints: &[
            "missing_docs",
            "clippy::missing_errors_doc",
            "clippy::missing_panics_doc",
        ],
    },
    GroupDef {
        name: "api",
        lints: &[
            "clippy::fn_params_excessive_bools",
            "clippy::struct_excessive_bools",
            "clippy::ptr_arg",
            "clippy::borrowed_box",
            "clippy::from_over_into",
            "clippy::len_without_is_empty",
            "clippy::new_without_default",
            "clippy::should_implement_trait",
            "clippy::wrong_self_convention",
            "clippy::clone_on_ref_ptr",
            "clippy::rc_buffer",
            "clippy::exhaustive_enums",
            "missing_debug_implementations",
            "unreachable_pub",
        ],
    },
    GroupDef {
        name: "casts",
        lints: &[
            "clippy::as_conversions",
            "clippy::cast_possible_truncation",
            "clippy::cast_sign_loss",
        ],
    },
    GroupDef {
        name: "unsafe_hygiene",
        lints: &[
            "clippy::undocumented_unsafe_blocks",
            "clippy::multiple_unsafe_ops_per_block",
            "unsafe_op_in_unsafe_fn",
            "clippy::missing_safety_doc",
        ],
    },
    GroupDef {
        name: "suppressions",
        lints: &[
            "clippy::allow_attributes",
            "clippy::allow_attributes_without_reason",
        ],
    },
    GroupDef {
        name: "leftovers",
        lints: &[
            "clippy::dbg_macro",
            "clippy::todo",
            "clippy::print_stdout",
            "clippy::print_stderr",
        ],
    },
    GroupDef {
        name: "idioms",
        lints: &[
            "clippy::string_add",
            "clippy::wildcard_imports",
            "clippy::len_zero",
            "clippy::mem_replace_with_default",
        ],
    },
];

/// `clippy.toml` settings the BeautifulRust preset relies on.
const BEAUTIFUL_RUST_CLIPPY_TOML: &str = "\
max-fn-params-bools = 0
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-print-in-tests = true
";

/// The lint groups a config gets when it has no `[lint_groups]` section.
pub fn default_lint_groups() -> BTreeMap<String, LintGroup> {
    Preset::BeautifulRust
        .groups()
        .iter()
        .map(|g| {
            let group = LintGroup {
                lints: g.lints.iter().map(|l| (*l).to_string()).collect(),
                max: 0,
            };
            (g.name.to_string(), group)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Preset {
    /// Lint groups mirroring BeautifulRust's machine-checkable rules (the
    /// default).
    BeautifulRust,
    /// No lint groups: writes an empty `[lint_groups]` table, opting out of
    /// the defaults.
    None,
}

impl Preset {
    fn groups(self) -> &'static [GroupDef] {
        match self {
            Preset::BeautifulRust => BEAUTIFUL_RUST,
            Preset::None => &[],
        }
    }

    fn clippy_toml(self) -> &'static str {
        match self {
            Preset::BeautifulRust => BEAUTIFUL_RUST_CLIPPY_TOML,
            Preset::None => "",
        }
    }

    /// The `[lint_groups.*]` tables for the config file. With no groups,
    /// an empty `[lint_groups]` table, which opts out of the defaults.
    pub fn toml(self) -> String {
        if self.groups().is_empty() {
            return "[lint_groups]\n\n".to_string();
        }
        let mut out = String::new();
        for g in self.groups() {
            let lints: Vec<String> = g.lints.iter().map(|l| format!("\"{l}\"")).collect();
            let _ = writeln!(out, "[lint_groups.{}]", g.name);
            let _ = writeln!(out, "lints = [{}]\n", lints.join(", "));
        }
        out
    }

    /// Every lint in the preset, in group order.
    fn lints(self) -> impl Iterator<Item = &'static str> {
        self.groups().iter().flat_map(|g| g.lints.iter().copied())
    }

    /// A `cargo clippy` invocation that emits every lint of the preset.
    pub fn clippy_command(self) -> String {
        let flags: Vec<String> = self.lints().map(|l| format!("-W {l}")).collect();
        format!(
            "cargo clippy --workspace --all-targets --message-format=json -- {} > clippy-log.json",
            flags.join(" ")
        )
    }

    /// What `init` prints after writing a config with this preset.
    pub fn setup_notes(self) -> String {
        if self.groups().is_empty() {
            return "  lint groups: none (opted out of the BeautifulRust defaults)\n".to_string();
        }
        let mut out = format!(
            "  lint groups: {} (preset inspired by BeautifulRust v1.6.0, https://github.com/morganlinton/BeautifulRust, MIT)\n\
             the restriction and pedantic ones are off by default, so enable them when producing the clippy log:\n  {}\n\
             and put this in clippy.toml next to Cargo.toml:\n",
            self.groups()
                .iter()
                .map(|g| g.name)
                .collect::<Vec<_>>()
                .join(", "),
            self.clippy_command(),
        );
        for line in self.clippy_toml().lines() {
            let _ = writeln!(out, "  {line}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn beautiful_rust_groups_load_without_overlap() {
        let p = Preset::BeautifulRust;
        let text = format!("[targets]\n{}[sources]\nrust_roots = []\n", p.toml());
        let config = Config::parse(&text).unwrap();
        let names: Vec<&str> = config.lint_groups.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "api",
                "casts",
                "docs",
                "idioms",
                "leftovers",
                "panics",
                "suppressions",
                "unsafe_hygiene"
            ]
        );
        assert_eq!(config.lint_group_of("clippy::unwrap_used"), Some("panics"));
        assert_eq!(
            config.lint_group_of("clippy::missing_assert_message"),
            Some("panics")
        );
        assert_eq!(config.lint_group_of("missing_docs"), Some("docs"));
        assert_eq!(config.lint_group_of("clippy::borrowed_box"), Some("api"));
        assert_eq!(config.lint_group_of("clippy::len_zero"), Some("idioms"));
        assert_eq!(
            config.lint_group_of("clippy::missing_safety_doc"),
            Some("unsafe_hygiene")
        );
        // Group names are not diagnostic codes, so they must not match.
        assert_eq!(config.lint_group_of("clippy::all"), None);
        assert_eq!(config.lint_group_of("clippy::pedantic"), None);
        assert_eq!(config.lint_group_of("rust_2018_idioms"), None);
        assert_eq!(config.lint_group_of("clippy::rc_buffer"), Some("api"));
        assert_eq!(
            config.lint_group_of("clippy::exhaustive_enums"),
            Some("api")
        );
        assert_eq!(config.lint_group_of("clippy::string_add"), Some("idioms"));
        assert_eq!(
            config.lint_group_of("clippy::wildcard_imports"),
            Some("idioms")
        );
        // Already counted as redundant code. A group must not claim it.
        assert_eq!(config.lint_group_of("clippy::redundant_clone"), None);
        assert_eq!(
            config.lint_group_of("clippy::print_stderr"),
            Some("leftovers")
        );
        assert!(config.lint_groups.values().all(|g| g.max == 0));
        assert_eq!(p.lints().count(), 37);
        assert!(p.toml().starts_with(
            "[lint_groups.panics]\nlints = [\"clippy::unwrap_used\", \"clippy::panic_in_result_fn\", \"clippy::missing_assert_message\"]\n\n"
        ));
    }

    #[test]
    fn setup_notes_name_the_clippy_command_and_config() {
        let p = Preset::BeautifulRust;
        let cmd = p.clippy_command();
        assert!(cmd.starts_with(
            "cargo clippy --workspace --all-targets --message-format=json -- -W clippy::unwrap_used -W clippy::panic_in_result_fn -W clippy::missing_assert_message -W missing_docs "
        ));
        assert!(
            cmd.ends_with("-W clippy::mem_replace_with_default > clippy-log.json"),
            "{cmd}"
        );
        let notes = p.setup_notes();
        assert!(
            notes.starts_with("  lint groups: panics, docs, api, casts,"),
            "{notes}"
        );
        assert!(notes.contains(&format!("\n  {cmd}\n")), "{notes}");
        assert!(
            notes.contains(
                "BeautifulRust v1.6.0, https://github.com/morganlinton/BeautifulRust, MIT"
            ),
            "{notes}"
        );
        assert!(notes.ends_with("  max-fn-params-bools = 0\n  allow-unwrap-in-tests = true\n  allow-expect-in-tests = true\n  allow-print-in-tests = true\n"), "{notes}");
    }
}
