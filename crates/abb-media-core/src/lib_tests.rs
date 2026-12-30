use super::*;

#[test]
fn sha256_hex_matches_known_vector() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn supplemental_pdf_streaming_identity_matches_chunked_pdf() {
    let mut identity = SupplementalPdfIdentityBuilder::new();
    identity.update(b"%P");
    identity.update(b"DF-1.7\nbody");

    let identity = identity.finalize();

    assert_eq!(identity.size_bytes, 13);
    assert!(identity.has_pdf_magic);
    assert_eq!(identity.sha256, sha256_hex(b"%PDF-1.7\nbody"));
}
