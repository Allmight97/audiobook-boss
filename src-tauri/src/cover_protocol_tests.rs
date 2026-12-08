use super::*;

#[test]
fn covers_answer_as_cacheable_jpeg_and_failures_as_uncached_errors() {
    let found = response(Ok(Some(Arc::from(vec![0xff, 0xd8, 0xff]))));
    assert_eq!(found.status(), StatusCode::OK);
    assert_eq!(found.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(found.body(), &[0xff, 0xd8, 0xff]);

    let png = response(Ok(Some(Arc::from(b"\x89PNG\r\n\x1a\nrest".to_vec()))));
    assert_eq!(png.status(), StatusCode::OK);
    assert_eq!(png.headers()[header::CONTENT_TYPE], "image/png");

    let webp = response(Ok(Some(Arc::from(
        b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec(),
    ))));
    assert_eq!(webp.status(), StatusCode::OK);
    assert_eq!(webp.headers()[header::CONTENT_TYPE], "image/webp");

    let missing = response(Ok(None));
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(missing.headers()[header::CACHE_CONTROL], "no-store");

    let refused = response(Err(abb_engine::AppError::InvalidInput("not shown".into())));
    assert_eq!(refused.status(), StatusCode::NOT_FOUND);

    let failed = response(Err(abb_engine::AppError::General("offline".into())));
    assert_eq!(failed.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(failed.headers()[header::CACHE_CONTROL], "no-store");
}
