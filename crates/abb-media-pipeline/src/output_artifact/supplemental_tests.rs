use super::*;
use tempfile::TempDir;

#[test]
fn a_supplemental_pdf_may_be_100_mib_and_not_one_byte_more() {
    let root = TempDir::new().expect("temp root");
    let source = root.path().join("source.pdf");
    let file = std::fs::File::create(&source).expect("create source");

    file.set_len(104_857_600).expect("sparse pdf at the limit");
    assert_eq!(
        inspect_supplemental_pdf_source(&source).expect("the limit itself is allowed"),
        104_857_600
    );

    file.set_len(104_857_601)
        .expect("sparse pdf over the limit");
    let error = inspect_supplemental_pdf(&source).expect_err("oversized pdf should fail");
    assert!(error.to_string().contains("100 MiB size limit"));
}

#[test]
fn a_renamed_pdf_whose_suffix_would_overrun_the_name_limit_is_refused() {
    let root = TempDir::new().expect("temp root");
    let source = root.path().join("source.pdf");
    std::fs::write(&source, b"%PDF-1.7\nbody").expect("write pdf");
    let stem = "a".repeat(251);
    let taken = root.path().join(format!("{stem}.pdf"));
    std::fs::write(&taken, b"existing").expect("a name at the limit is taken");

    let error =
        commit_supplemental_output_asset(SupplementalOutputAssetCommitRequest::new(&source, taken))
            .expect_err("the renamed name would be too long");

    assert!(error.to_string().contains("can be at most"), "{error}");
    assert_eq!(std::fs::read_dir(root.path()).expect("list").count(), 2);
}

#[test]
fn supplemental_commit_sweeps_stale_temp_only_after_publish_succeeds() {
    let root = TempDir::new().expect("temp root");
    let source = root.path().join("source.pdf");
    std::fs::write(&source, b"%PDF-1.7\nbody").expect("write pdf");
    let destination = root.path().join("Book One - Supplemental PDF.pdf");
    let stale_temp = super::super::commit::replacement_temp_named(&destination, "0000-crashed");
    std::fs::write(&stale_temp, b"stranded pdf").expect("write stale temp");

    let missing_source = root.path().join("missing.pdf");
    super::super::commit::publish_copy_without_replacing(&missing_source, &destination)
        .expect_err("failed copy publish must leave stale temp");
    assert_eq!(
        std::fs::read(&stale_temp).expect("stale temp stays when publish fails"),
        b"stranded pdf"
    );

    commit_supplemental_output_asset(SupplementalOutputAssetCommitRequest::new(
        &source,
        destination.clone(),
    ))
    .expect("commit pdf");

    assert!(!stale_temp.exists(), "stale temp swept after publish");
    assert_eq!(
        std::fs::read(&destination).expect("read destination"),
        b"%PDF-1.7\nbody"
    );
}
