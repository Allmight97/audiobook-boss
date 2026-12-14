use super::*;

fn lines(file: &str, text: &str) -> Vec<usize> {
    check_file(file, text).iter().map(|f| f.line).collect()
}

fn message(file: &str, text: &str) -> String {
    check_file(file, text)
        .first()
        .map(|f| f.message.clone())
        .unwrap_or_default()
}

#[test]
fn keeps_pure_cores_free_of_io_and_provider_names() {
    let core = "crates/abb-media-core/src/lib.rs";
    assert_eq!(
        lines(
            core,
            "use std::fs::read;\n    // std::fs::read\nlet s = \"std::fs::\";\n"
        ),
        [1]
    );
    assert!(lines(
        "crates/abb-media-core/src/lib_tests.rs",
        "use std::fs::read;\n"
    )
    .is_empty());
    assert!(message(
        "crates/abb-remote-source-core/src/lib.rs",
        "fn audible() {}\n"
    )
    .contains("provider"));
    assert!(lines("crates/abb-audible-core/src/lib.rs", "fn audible() {}\n").is_empty());
}

#[test]
fn keeps_engine_owner_boundaries() {
    let session = "crates/abb-engine/src/session/state.rs";
    assert!(message(session, "let f = File::open(p)?;\n").contains("ReadTicket"));
    assert!(lines(
        "crates/abb-engine/src/session/runtime.rs",
        "let f = File::open(p)?;\n"
    )
    .is_empty());
    let audio = "crates/abb-media-pipeline/src/audio/mux.rs";
    assert_eq!(
        lines(
            audio,
            "use crate::processing::Job;\nstd::fs::copy(a, b)?;\n"
        ),
        [1, 2]
    );
    assert!(message(
        "crates/abb-engine/src/metadata/x.rs",
        "use crate::audio::{Probe, AudioFile};\n"
    )
    .contains("PassthroughSource"));
    assert!(message(
        "crates/abb-engine/src/work_runtime/x.rs",
        "use crate::remote_source::Book;\n"
    )
    .contains("provider-neutral"));
}

#[test]
fn keeps_format_name_comparisons_in_the_classifiers() {
    let source = "if name == \"matroska\" {}\nif format_name() == \"mp4\" {}\nif ext == \"mp4\" {}\nmatch ctx.format_name() {\n";
    assert_eq!(
        lines("crates/abb-media-pipeline/src/audio/x.rs", source),
        [1, 2, 4]
    );
    assert!(lines("crates/abb-media-pipeline/src/audio/format.rs", source).is_empty());
}

#[test]
fn keeps_raw_pointers_and_output_artifact_reexports_out_of_public_surfaces() {
    let ffmpeg = "crates/abb-ffmpeg/src/x.rs";
    assert_eq!(lines(ffmpeg, "pub fn raw(\n    p: *mut u8,\n) {\npub(crate) fn ok(p: *mut u8) {}\npub fn fine(p: &u8) {}\n"), [1]);
    let processing = "crates/abb-media-pipeline/src/processing.rs";
    assert_eq!(
        lines(
            processing,
            "// pub use crate::output_artifact::X;\npub use crate::{a, output_artifact::X};\n"
        ),
        [2]
    );
}

#[test]
fn places_tests_in_sibling_test_files() {
    assert!(message("crates/x/src/a.rs", "#[test]\nfn t() {}\n").contains("sibling"));
    assert!(lines("crates/x/src/a_tests.rs", "#[test]\nfn t() {}\n").is_empty());
    assert!(lines("crates/x/tests/all.rs", "#[test]\nfn t() {}\n").is_empty());
    assert_eq!(
        lines("crates/x/src/a.rs", "#[cfg(test)]\nmod tests;\n"),
        [2]
    );
    assert!(lines(
        "crates/x/src/a.rs",
        "#[path = \"a_tests.rs\"]\nmod tests;\n"
    )
    .is_empty());
    assert!(lines(
        "crates/x/src/m/mod.rs",
        "#[path = \"m_tests.rs\"]\nmod tests;\n"
    )
    .is_empty());
    assert!(lines(
        "crates/x/src/bin/tool.rs",
        "#[path = \"tool/tests.rs\"]\nmod tests;\n"
    )
    .is_empty());
}

#[test]
fn rejects_gnu_only_shell_unless_recorded() {
    assert_eq!(
        lines(
            "scripts/x.sh",
            "sed -i 's/a/b/' f\nreadlink -f x\n# sed -i x\nsed -E 's/a/b/' f\n"
        ),
        [1, 2]
    );
    assert!(message("scripts/x.sh", "mapfile -t missing < f\n").contains("GNU_ALLOWANCES"));
    assert!(lines("scripts/setup.sh", "mapfile -t missing < f\n").is_empty());
}

#[test]
fn rejects_silenced_command_substitutions_unless_recorded() {
    assert_eq!(
        lines(
            "scripts/x.sh",
            "v=\"$(tool 2>/dev/null)\"\ntool 2>/dev/null\n"
        ),
        [1]
    );
    assert_eq!(
        lines(
            ".githooks/pre-commit",
            "v=\"$(\n  tool || true\n)\"\nother || true\n"
        ),
        [2]
    );
    assert!(lines(
        "scripts/setup.sh",
        "x=\"$(git config --local --get core.hooksPath || true)\"\n"
    )
    .is_empty());
}

#[test]
fn rejects_profile_writes_and_permission_fakes() {
    assert!(message("scripts/x.sh", "echo x >> \"$HOME/.zshrc\"\n").contains("profile"));
    assert!(message(
        "crates/x/src/a_tests.rs",
        "set_permissions(p, Permissions::from_mode(0o444));\n"
    )
    .contains("root"));
    assert!(lines(
        "crates/abb-engine/tests/all_tests.rs",
        "Permissions::from_mode(0o444)\n"
    )
    .is_empty());
    assert!(lines("crates/x/src/a_tests.rs", "Permissions::from_mode(0o755)\n").is_empty());
}

#[test]
fn the_permission_rule_does_not_flag_its_own_record_table() {
    let anchor = concat!("from_mode(", "0o000)");
    assert!(lines("crates/xtask/src/checks/mistakes/records.rs", anchor).is_empty());
    assert_eq!(lines("crates/xtask/src/other.rs", anchor), [1]);
}

#[test]
fn rejects_a_vague_join_reason() {
    let text = "#[expect(clippy::disallowed_methods, reason = \"joined by the parent\")]\n";
    assert!(message("crates/x/src/a.rs", text).contains("joined by <function>"));
}

#[test]
fn requires_a_reason_for_each_exact_cargo_pin() {
    assert_eq!(
        lines(
            "crates/x/Cargo.toml",
            "serde = \"=1.0.0\"\n# x = \"=1\"\ngpui = { version = \"=0.3.0\" }\n"
        ),
        [1]
    );
    let root = check_file("Cargo.toml", "gpui = \"=0.3.0\"\n");
    assert_eq!(root.len(), records::CARGO_EXACT_PIN_REASONS.len() - 1);
    assert!(root
        .iter()
        .any(|finding| finding.message.contains("gpui_platform")));
    assert!(check_file("vendor/x/Cargo.toml", "serde = \"=1.0.0\"\n").is_empty());
}

#[test]
fn freezes_landed_saved_settings_samples() {
    let dir = "crates/abb-engine/src/app_settings/saved_settings";
    let diff = format!("A\t{dir}/new.toml\nM\t{dir}/v1.toml\nD\t{dir}/v2.toml\nR100\t{dir}/v3.toml\t{dir}/v4.toml\nM\tREADME.md\n");
    let found = records::frozen_sample_findings(&diff);
    let files: Vec<&str> = found.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(
        files,
        [
            format!("{dir}/v1.toml"),
            format!("{dir}/v2.toml"),
            format!("{dir}/v3.toml")
        ]
    );
    assert!(found[2].message.contains("renamed"));
}

#[test]
fn reports_stale_line_records() {
    let found = records::stale_records(
        "scripts/setup.sh",
        "echo\n",
        "GNU_ALLOWANCES",
        records::GNU_ALLOWANCES,
    );
    assert_eq!(found.len(), records::GNU_ALLOWANCES.len());
    assert!(found[0].message.contains("no longer contains"));
}

#[test]
fn rejects_raw_color_literals_outside_theme() {
    let source = r#"
fn paint(theme: &Theme) {
    let _ok = color(theme.accent);
    let _ok_alpha = alpha_color(theme.modal_backdrop);
    let _comment = "gpui::rgba(0x0000_0066)";
    let _a = gpui::rgba(
        0x0000_0066,
    );
    let _b = rgb(0x60a5fa);
    let _c = hsla(0.5, 0.5, 0.5, 1.0);
    let _d = color(0x60a5fa);
    let _e = RgbaHex(0xffff_ff40);
}
"#;
    let found = check_file("crates/abb-app/src/ui/mod.rs", source);
    assert_eq!(found.len(), 5);
    assert!(check_file("crates/abb-app/src/theme.rs", source).is_empty());
    assert!(check_file("crates/abb-app/src/ui/mod_tests.rs", source).is_empty());
}
