use super::*;

#[test]
fn offsets_cut_the_address_where_the_parser_does() {
    for text in [
        "https://user:pw@Example.com:443/a/../b c?q=1#f",
        "https://example.com",
        "http://[::1]:8080/?",
        "http://127.1/x",
        "mailto:someone@example.com",
        "https://example.com/%zz?a=b c",
    ] {
        let url = Url::parse(text).expect("url");
        let parts = parts(&url);
        let cut = |from: u64, to: u64| &url.as_str()[from as usize..to as usize];
        assert_eq!(cut(0, parts.scheme_end), url.scheme());
        assert_eq!(
            cut(parts.username_start, parts.username_end),
            url.username()
        );
        assert_eq!(
            cut(parts.host_start, parts.host_end),
            url.host_str().unwrap_or_default()
        );
        assert_eq!(cut(parts.path_start, parts.path_end), url.path());
        assert_eq!(
            cut(parts.query_start, parts.query_end),
            url.query().unwrap_or_default()
        );
        assert_eq!(parts.has_host == 1, url.host_str().is_some());
        assert_eq!(parts.has_password == 1, url.password().is_some());
    }
}
