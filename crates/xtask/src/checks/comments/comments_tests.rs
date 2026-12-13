use super::*;

fn rejected(file: &str, source: &str) -> Vec<usize> {
    findings(file, source).iter().map(|f| f.line).collect()
}

fn kept(file: &str, source: &str) -> Vec<&'static str> {
    decisions(file, source)
        .into_iter()
        .filter_map(|d| match d.verdict {
            Verdict::Keep(id) => Some(id),
            Verdict::Plain | Verdict::Bare | Verdict::Unlisted(_) => None,
        })
        .collect()
}

#[test]
fn every_allowlist_entry_has_a_reason_and_every_kept_id_is_listed() {
    assert!(ALLOWLIST.iter().all(|(_, reason)| reason.len() > 20));
    for id in [
        "license",
        "safety",
        "rustdoc-test",
        "safety-doc",
        "shellcheck",
    ] {
        assert!(ALLOWLIST.iter().any(|(listed, _)| *listed == id), "{id}");
    }
}

#[test]
fn skips_vendored_frozen_settings_and_fixtures_and_scans_hooks() {
    for file in [
        "vendor/x/src/lib.rs",
        "crates/abb-engine/src/app_settings/saved_settings/v1.toml",
        "scripts/fixtures/a.sh",
        "scripts/x.ts",
    ] {
        assert!(!is_policy_file(file), "{file}");
    }
    assert_eq!(rejected(".githooks/pre-commit", "# a note\n"), [1]);
}

#[test]
fn rejects_a_new_comment_with_the_fix_and_root_cause() {
    let found = findings("crates/x/src/lib.rs", "fn f() {} // explains\n");
    assert_eq!(found.len(), 1);
    assert!(found[0].message.contains("Fix: delete it"));
    assert!(found[0].message.contains("Root cause"));
}

#[test]
fn keeps_a_safety_comment_to_the_end_of_its_sentence() {
    let source = "    // SAFETY: the handle is open, and\n    // Drop closes it.\n    unsafe { free(handle) }\n";
    assert!(rejected("crates/x/src/lib.rs", source).is_empty());
    assert_eq!(
        rejected(
            "crates/x/src/lib.rs",
            "    // SAFETY:\n    unsafe { free(p) }\n"
        ),
        [1]
    );
    let longer = "    // SAFETY: the handle is open and\n    // owned here.\n    // Drop closes it later.\n    unsafe { free(handle) }\n";
    assert_eq!(rejected("crates/x/src/lib.rs", longer), [3]);
}

#[test]
fn drops_toml_and_yaml_comments_but_leaves_prompt_blocks() {
    let cargo = "# The lib name collides.\nspecta = \"=2.0.0\" # pin\n";
    assert_eq!(rejected("Cargo.toml", cargo), [1, 2]);
    let yaml = "      - run: |\n          echo hi # in the script\n      - name: Review\n        with:\n          prompt: |\n            # leave this instruction\n          model: fable # pinned\n";
    assert_eq!(rejected(".github/workflows/ci.yml", yaml), [2, 7]);
    assert_eq!(
        rejected(
            "x.yml",
            "args:\n  - |\n    # literal text\n  - plain # note\n"
        ),
        [4]
    );
}

#[test]
fn reads_heredocs_and_sibling_keys_in_workflow_run_blocks() {
    let heredoc = "      - run: |\n          cat <<'EOF' > notes.md\n          # Release notes\n          EOF\n          echo done # trailing\n";
    assert_eq!(rejected(".github/workflows/ci.yml", heredoc), [5]);
    let sibling = "      - run: |\n          echo a\n        env:\n          NOTE: it's fine\n          OTHER: x # c\n";
    assert_eq!(rejected(".github/workflows/ci.yml", sibling), [5]);
}

#[test]
fn reads_shell_strings_heredocs_and_arithmetic_as_data() {
    assert!(rejected(
        "scripts/x.sh",
        "message=\"first\n# still the string\nlast\"\necho \"${message}\"\n"
    )
    .is_empty());
    assert_eq!(
        rejected("scripts/x.sh", "cat <<EOF\n# data\nEOF\necho x # real\n"),
        [4]
    );
    assert_eq!(
        rejected("scripts/x.sh", "x=$(( 1 << 2 ))\n# a real comment\n"),
        [2]
    );
    assert!(rejected(
        "scripts/x.sh",
        "#!/usr/bin/env bash\necho \"$(printf '#')\"\n"
    )
    .is_empty());
}

#[test]
fn reads_rust_strings_chars_and_lifetimes_as_code() {
    let source = "let s = \"// not\";\nlet r = r#\"/* no \"# ;\nlet c = '\"'; // real\nlet e = 'é'; // also\nfn f<'a>(x: &'a str) {} // third\nlet b = b'/';\n";
    assert_eq!(rejected("crates/x/src/lib.rs", source), [3, 4, 5]);
}

#[test]
fn keeps_shell_selectors_and_rejects_unlisted_disables() {
    assert_eq!(
        kept("scripts/lib.sh", "# shellcheck shell=bash\n"),
        ["shellcheck"]
    );
    let reasoned = findings(
        "scripts/setup.sh",
        "# shellcheck disable=SC2261 # on purpose\n",
    );
    assert!(reasoned[0].message.contains("`SC2261`"));
    let bare = findings("scripts/setup.sh", "# shellcheck disable\n");
    assert!(bare[0].message.contains("no reason"));
}

#[test]
fn keeps_license_sentences_and_drops_narration_beside_them() {
    let rust = "//! What this module does.\n//! Ported from `audible_api` 0.1.0 (MIT OR Apache-2.0).\n//! Copyright (c) 2024 the audible_api author.\nfn kept() {}\n";
    assert_eq!(rejected("crates/x/src/lib.rs", rust), [1]);
    let mit = "// Ported from `example` 1.2.3, MIT License.\n// Copyright (c) 2024 Example Inc. All rights reserved.\n// The above copyright notice and this permission notice shall be included in all\n// copies or substantial portions of the Software.\n// THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND.\nfn f() {}\n";
    assert!(rejected("crates/x/src/lib.rs", mit).is_empty());
    let apache = "# Copyright 2024 Example Authors.\n# Licensed under the Apache License, Version 2.0 (the \"License\").\n# You may not use this file except in compliance with the License.\n";
    assert!(rejected("scripts/x.sh", apache).is_empty());
    let narrated = "// Copyright 2024 Example Authors.\n// Decrypts the key.\nfn f() {}\n";
    assert_eq!(rejected("crates/x/src/lib.rs", narrated), [2]);
    let block =
        "/*\n * Copyright (c) 2026 Ada Lovelace\n * SPDX-License-Identifier: MIT\n */\nfn f() {}\n";
    assert!(rejected("crates/x/src/lib.rs", block).is_empty());
    assert_eq!(
        kept("crates/x/src/lib.rs", "// Copyright © 2024 Ada\n"),
        ["license"]
    );
    assert_eq!(
        rejected("crates/x/src/lib.rs", "// Copyright the team, see below\n"),
        [1]
    );
}

#[test]
fn keeps_only_rustdoc_fences_that_cargo_test_doc_runs() {
    let fence = |info: &str| format!("//! ```{info}\n//! let x = 1;\n//! ```\n");
    for info in ["", "rust", "compile_fail", "no_run,edition2021"] {
        assert!(
            rejected("crates/abb-engine/src/lib.rs", &fence(info)).is_empty(),
            "{info}"
        );
    }
    for info in ["text", "ignore", "rust,ignore", "sh"] {
        assert_eq!(
            rejected("crates/abb-engine/src/lib.rs", &fence(info)),
            [1, 2, 3],
            "{info}"
        );
    }
    assert_eq!(
        rejected("crates/abb-media-core/src/lib.rs", &fence("")),
        [1, 2, 3]
    );
    assert_eq!(
        rejected("crates/abb-engine/src/bin/abb_dev.rs", &fence("")),
        [1, 2, 3]
    );
    let prose = "//! Hosts can read this.\n//!\n//! ```\n//! use crate::Engine;\n//! ```\npub struct Engine;\n";
    assert_eq!(rejected("crates/abb-engine/src/lib.rs", prose), [1, 2]);
}

#[test]
fn keeps_a_safety_doc_section_on_an_unsafe_fn_only() {
    let section = "    /// # Safety\n    /// `ptr` is live for the call\n    /// and owned by the caller.\n    #[inline]\n    pub(crate) unsafe fn read(ptr: *const u8) -> u8 {\n";
    assert_eq!(
        kept("crates/abb-ffmpeg/src/x.rs", section),
        ["safety-doc"; 3]
    );
    let safe = "/// # Safety\n/// `ptr` is live.\npub fn read(ptr: *const u8) {}\n";
    assert_eq!(rejected("crates/abb-ffmpeg/src/x.rs", safe), [1, 2]);
    let prose = "/// Reads one byte.\n/// # Safety\n///\n/// `ptr` is live for the call\n/// and owned by the caller.\nunsafe fn read(ptr: *const u8) {}\n";
    assert_eq!(rejected("crates/abb-ffmpeg/src/x.rs", prose), [1, 3, 4, 5]);
}

#[test]
fn rejects_a_link_paragraph_around_a_url() {
    let linked = "// Retry once.\n// The decoder stalls on\n// https://trac.ffmpeg.org/ticket/10531\n// Keep the buffer small.\nfn f() {}\n";
    assert_eq!(rejected("crates/x/src/lib.rs", linked), [1, 2, 3, 4]);
}

#[test]
fn splits_license_sentences_after_closing_marks() {
    assert_eq!(
        license::sentences("One (a.) Two! \"Three?\" four"),
        ["One (a.)", "Two!", "\"Three?\"", "four"]
    );
}
