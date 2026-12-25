use abb_engine::session::CoverEdit;
use abb_engine::session::SessionIntent;
use gpui::{AppContext, ImageFormat, TestAppContext};

use super::{image_format, CoverCache, CoverEntry, MAX_COVERS};
use crate::test_support::{rig, settled_cover};

#[test]
fn image_formats_come_from_magic_bytes() {
    assert_eq!(
        image_format(&abb_test_fixtures::media::minimal_jpg_bytes()),
        Some(ImageFormat::Jpeg)
    );
    assert_eq!(
        image_format(b"\x89PNG\r\n\x1a\n...."),
        Some(ImageFormat::Png)
    );
    assert_eq!(
        image_format(b"RIFF\0\0\0\0WEBPVP8 "),
        Some(ImageFormat::Webp)
    );
    assert_eq!(image_format(b"RIFF\0\0\0\0WAVEfmt "), None);
    assert_eq!(image_format(b""), None);
}

#[gpui::test]
fn the_cache_drops_the_least_recently_used_settled_cover_past_its_cap(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let cache = cx.new(|_| CoverCache::new(rig.link.clone()));
    cache.update(cx, |cache, cx| {
        for index in 0..MAX_COVERS {
            cache.insert(format!("session/{index}/"), CoverEntry::Absent, cx);
        }
        assert_eq!(cache.request("session/0/", cx), CoverEntry::Absent);
        cache.insert(format!("session/{MAX_COVERS}/"), CoverEntry::Absent, cx);
        assert_eq!(cache.len(), MAX_COVERS);
        assert!(cache.entry("session/0/").is_some());
        assert!(cache.entry("session/1/").is_none());
        assert!(cache.entry(&format!("session/{MAX_COVERS}/")).is_some());
    });
}

#[gpui::test]
fn covers_still_loading_are_never_evicted(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let cache = cx.new(|_| CoverCache::new(rig.link.clone()));
    cache.update(cx, |cache, cx| {
        for index in 0..MAX_COVERS {
            cache.insert(format!("session/{index}/"), CoverEntry::Loading, cx);
        }
        cache.insert("session/late/".into(), CoverEntry::Loading, cx);
        assert_eq!(cache.len(), MAX_COVERS + 1);
        assert!(cache.entry("session/0/").is_some());
    });
}

#[gpui::test]
fn a_session_cover_loads_once_as_a_jpeg_image(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let book = rig.wav("book");
    let imported = rig.import(&[book]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));
    let cover = abb_test_fixtures::media::MINIMAL_JPG.to_string();
    let loaded = rig.reply(SessionIntent::EditCover {
        binding: rig.binding(),
        edit: CoverEdit::File(cover),
    });
    cx.update(|cx| rig.link.apply_reply(loaded, cx));
    rig.drain(cx);
    let address = cx
        .read(|cx| rig.link.parts.metadata.read(cx).value.cover.image.clone())
        .expect("a session cover address");

    let cache = cx.new(|_| CoverCache::new(rig.link.clone()));
    let first = cache.update(cx, |cache, cx| cache.request(&address, cx));
    assert_eq!(first, CoverEntry::Loading);
    assert_eq!(
        cache.update(cx, |cache, cx| cache.request(&address, cx)),
        CoverEntry::Loading
    );
    match settled_cover(&cache, &address, cx) {
        Some(CoverEntry::Ready(image)) => assert_eq!(image.format, ImageFormat::Jpeg),
        other => panic!("the cover did not load: {other:?}"),
    }
    assert_eq!(cache.read_with(cx, |cache, _| cache.len()), 1);
}

#[gpui::test]
fn a_replaced_cover_leaves_the_image_memory_and_the_shown_one_stays(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let imported = rig.import(&[rig.wav("book")]);
    cx.update(|cx| rig.link.apply_reply(imported, cx));
    let cache = cx.new(|_| CoverCache::new(rig.link.clone()));
    let mut shown = Vec::new();
    let first = abb_test_fixtures::media::minimal_jpg_bytes();
    let mut second = Vec::new();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255]))
        .write_to(
            &mut std::io::Cursor::new(&mut second),
            image::ImageFormat::Png,
        )
        .expect("encode a second cover");
    for (name, bytes) in [("first.jpg", first), ("second.jpg", second)] {
        let cover = rig.file(name, &bytes);
        let loaded = rig.reply(SessionIntent::EditCover {
            binding: rig.binding(),
            edit: CoverEdit::File(cover.display().to_string()),
        });
        cx.update(|cx| rig.link.apply_reply(loaded, cx));
        rig.drain(cx);
        let address = cx
            .read(|cx| rig.link.parts.metadata.read(cx).value.cover.image.clone())
            .expect("a session cover address");
        cache.update(cx, |cache, cx| cache.show(Some(&address), cx));
        let Some(CoverEntry::Ready(image)) = settled_cover(&cache, &address, cx) else {
            panic!("the cover did not load");
        };
        let window = cx.add_empty_window();
        window.update(|window, cx| image.clone().get_render_image(window, cx));
        window.run_until_parked();
        shown.push(image);
    }
    assert_ne!(shown[0].id(), shown[1].id(), "two different pictures");
    cx.read(|cx| {
        assert!(!shown[0].is_asset_cached(cx), "the replaced cover");
        assert!(shown[1].is_asset_cached(cx), "the shown cover");
    });
}
