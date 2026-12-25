use super::*;

const AWKWARD: &str = "/books/a b/100% (final) ä#1?x=y&z.m4b";

#[test]
fn every_offered_cover_path_parses_back_to_its_request() {
    let url = "https://covers.test/a b/c.jpg?x=1&y=ä";
    for (address, request) in [
        (
            remote(url),
            CoverRequest::Remote {
                url: url.to_string(),
            },
        ),
        (
            audio(Path::new(AWKWARD), 41),
            CoverRequest::Audio {
                path: PathBuf::from(AWKWARD),
            },
        ),
        (session(7), CoverRequest::Session { revision: 7 }),
        (
            preview("run/1 %"),
            CoverRequest::Preview {
                run_id: "run/1 %".to_string(),
            },
        ),
        (
            export(&OperationId("op/1 %".to_string()), 3),
            CoverRequest::Export {
                id: OperationId("op/1 %".to_string()),
                index: 3,
            },
        ),
    ] {
        assert_eq!(
            CoverRequest::parse(&address).expect("parses"),
            request,
            "{address}"
        );
    }
}

#[test]
fn only_known_kinds_parse() {
    for request in [
        "elsewhere/0/x",
        "remote/0",
        "session/x/",
        "export/x/1",
        "remote",
    ] {
        assert!(CoverRequest::parse(request).is_err(), "{request}");
    }
}
