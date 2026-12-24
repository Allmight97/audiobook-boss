use super::*;
use crate::metadata::AudiobookMetadata;

const CHOSEN: [u8; 3] = [1, 2, 3];
const SOURCE: [u8; 3] = [9, 9, 9];

fn passthrough_with_cover(bytes: &[u8]) -> PassthroughMetadata {
    PassthroughMetadata {
        cover_art: Some(bytes.to_vec()),
        ..Default::default()
    }
}

fn origin_and_bytes(cover: Option<ResolvedCover<'_>>) -> Option<(&'static str, &[u8])> {
    cover.map(|cover| (cover.source(), cover.bytes().as_slice()))
}

#[test]
fn a_save_takes_the_chosen_cover_then_the_source_cover_and_a_clear_takes_none() {
    let chosen = PatchOp::Set(CHOSEN.to_vec());
    let source = passthrough_with_cover(&SOURCE);
    let empty = passthrough_with_cover(&[]);
    for (intent, passthrough, expected) in [
        (Some(&chosen), &source, Some(("explicit", &CHOSEN[..]))),
        (None, &source, Some(("passthrough", &SOURCE[..]))),
        (Some(&PatchOp::Clear), &source, None),
        (None, &empty, None),
    ] {
        assert_eq!(
            origin_and_bytes(ResolvedCover::select(intent, Some(passthrough))),
            expected
        );
    }
}

#[test]
fn a_failed_embed_skips_a_source_cover_but_fails_a_chosen_one() {
    let bytes = SOURCE.to_vec();
    let failure = || MediaError::General("boom".to_string());
    assert!(ResolvedCover::Passthrough(&bytes)
        .handle_embed_failure(failure(), "cover art")
        .is_ok());
    assert!(ResolvedCover::Explicit(&bytes)
        .handle_embed_failure(failure(), "cover art")
        .is_err());
}

#[test]
fn an_encode_takes_the_output_cover_then_the_source_cover_and_a_clear_takes_none() {
    let with_cover = |cover_art: Option<&[u8]>| AudiobookMetadata {
        cover_art: cover_art.map(<[u8]>::to_vec),
        ..Default::default()
    };
    let output = with_cover(Some(&CHOSEN));
    let cleared = with_cover(Some(&[]));
    let unnamed = with_cover(None);
    let source = passthrough_with_cover(&SOURCE);
    for (metadata, expected) in [
        (Some(&output), Some(("explicit", &CHOSEN[..]))),
        (Some(&cleared), None),
        (Some(&unnamed), Some(("passthrough", &SOURCE[..]))),
        (None, Some(("passthrough", &SOURCE[..]))),
    ] {
        assert_eq!(
            origin_and_bytes(ResolvedCover::select_for_encode(metadata, Some(&source))),
            expected
        );
    }
}
