use super::*;
use lumen_page_wire::Frame;

#[test]
fn adjacent_columns_obey_grid_tracks_and_gap() {
    let frame = render(
        br#"{
      "width":600,"height":420,"nodes":[
        {"css":{"display":"grid","columns":[{"min":0,"fr":1},{"min":0,"fr":2}],"gap":[0,12]}},
        {"parent":0,"node":1,"runs":[{"text":"First"}]},
        {"parent":0,"node":2,"runs":[{"text":"Second"}]}
      ]}"#,
    )
    .unwrap();
    let page = Frame::parse(&frame).unwrap();
    assert_eq!(page.target(195, 4), Some((1, "")));
    assert_eq!(page.target(196, 4), None);
    assert_eq!(page.target(208, 4), Some((2, "")));
}

#[test]
fn layout_measures_and_centers_a_flex_child() {
    let frame = render(
        br#"{
      "width":640,"height":480,"nodes":[
        {"css":{"display":"flex","justify":"center","align":"center"}},
        {"parent":0,"css":{"size":[120,56]},"node":9,"line":20,
         "runs":[{"text":"Continue","font":5}]}
      ]}"#,
    )
    .unwrap();
    let page = Frame::parse(&frame).unwrap();
    assert_eq!(page.target(260, 212), Some((9, "")));
    assert_eq!(page.target(259, 212), None);
    assert!(page.items().any(|i| matches!(
        i,
        Item::Text {
            label: "Continue",
            ..
        }
    )));
}

#[test]
fn wraps_across_spans_and_separates_explicit_links() {
    let frame = render(
        br#"{
      "width":144,"height":100,"nodes":[
        {"css":{"padding":[6,6,6,6]},"line":18,
        "runs":[{"text":"The first long line wraps ","font":4},
        {"text":"See more","node":7,"url":"https://example.org/","font":5}]}
      ]}"#,
    )
    .unwrap();
    let page = Frame::parse(&frame).unwrap();
    let mut rows = 0;
    for item in page.items() {
        if let Item::Text { area, .. } = item {
            assert!(area.x >= 6 && area.y >= 6);
            rows = rows.max(area.y);
        }
    }
    assert!(rows >= 24);
    assert!(page.items().any(|i| matches!(i, Item::Hit { node: 7, .. })));
}

#[test]
fn refuses_non_trees_and_malformed_input() {
    for bytes in [
        &b"not JSON"[..],
        &br#"{"width":600,"height":320,"nodes":[{},{"parent":1}]}"#[..],
        &br#"{"width":20000,"height":320,"nodes":[{}]}"#[..],
    ] {
        assert!(render(bytes).is_none());
    }
}

#[test]
fn fixed_width_child_contributes_horizontal_extent() {
    let frame = render(
        br#"{
      "width":480,"height":360,"nodes":[{},{"css":{"size":[830,96]},"node":3}]
    }"#,
    )
    .unwrap();
    let page = Frame::parse(&frame).unwrap();
    assert_eq!(page.width, 830);
    assert_eq!(page.target(810, 12), Some((3, "")));
}

#[test]
fn batched_scene_has_identical_display_and_cannot_mix_partial_frames() {
    let mut stream = super::Stream::default();
    let cache = crate::pictures::Pictures::default();
    let root = br#"{"width":400,"height":120}"#;
    let input =
        r#"{"width":400,"height":120,"nodes":[{},{"parent":0,"runs":[{"text":"Salut 世界"}]}]}"#
            .as_bytes();
    let original = render(input).unwrap();
    stream.append(b"[{}]").unwrap();
    stream
        .append("[{\"parent\":0,\"runs\":[{\"text\":\"Salut 世界\"}]}]".as_bytes())
        .unwrap();
    assert_eq!(stream.finish(root, &cache).unwrap(), original);
    assert!(stream.finish(root, &cache).is_none());
    stream.append(b"[{}]").unwrap();
    assert!(stream.finish(input, &cache).is_none());
    assert!(stream.append(b"[]").is_none());
    assert!(stream.append(&[0; 32]).is_none());
}

#[test]
fn retained_caret_matches_a_full_layout_after_each_change() {
    let cache = crate::pictures::Pictures::default();
    let mut stream = Stream::default();
    let field = r#"{"parent":0,"node":5,"css":{"size":[140,38],"padding":[8,6,8,6]},"line":17,
        "field":{"caret":4,"anchor":0},"runs":[{"font":5,"color":4278190080,"text":"TEXT"}]}"#;
    let full = r#"{"width":400,"height":120,"editing":true,"focus":5,"retain":true,"nodes":[{},
        FIELD,{"parent":0,"node":7,"runs":[{"text":"After"}]}]}"#
        .replace("FIELD", field);
    let patch = r#"{"edit":FIELD}"#.replace("FIELD", field);
    assert!(stream.finish(patch.as_bytes(), &cache).is_none());
    stream.finish(full.as_bytes(), &cache).unwrap();
    for value in [
        "a",
        "little words",
        "文字",
        "a longer selection than the available width",
        "é",
    ] {
        let expected = render(full.replace("TEXT", value).as_bytes()).unwrap();
        let actual = stream
            .finish(patch.replace("TEXT", value).as_bytes(), &cache)
            .unwrap();
        assert_eq!(actual, expected);
    }
    let bad = patch.replace("\"node\":5", "\"node\":7");
    assert!(stream.finish(bad.as_bytes(), &cache).is_none());
    assert!(stream.finish(patch.as_bytes(), &cache).is_none());
    stream.finish(full.as_bytes(), &cache).unwrap();
    stream.append(b"[{}]").unwrap();
    assert!(stream.finish(patch.as_bytes(), &cache).is_none());
}

#[test]
fn link_focus_only_replaces_the_outline_and_cannot_create_links() {
    let cache = crate::pictures::Pictures::default();
    let mut stream = Stream::default();
    let data = br#"{"width":400,"height":120,"links":true,"nodes":[{},
        {"parent":0,"node":5,"css":{"size":[140,38]},"url":"https://example.org/a"},
        {"parent":0,"node":7,"css":{"size":[140,38]},"url":"https://example.org/b"}]}"#;
    let base = stream.finish(data, &cache).unwrap();
    let count = Frame::parse(&base).unwrap().items().count();
    for (id, url) in [
        (7, "https://example.org/b"),
        (5, "https://example.org/a"),
        (7, "https://example.org/b"),
    ] {
        let msg = alloc::format!("{{\"jump\":{id}}}");
        let bytes = stream.finish(msg.as_bytes(), &cache).unwrap();
        let f = Frame::parse(&bytes).unwrap();
        assert_eq!(f.items().count(), count + 4);
        assert_eq!(f.focused().unwrap().1, url);
    }
    let bytes = stream.finish(br#"{"jump":9}"#, &cache).unwrap();
    let f = Frame::parse(&bytes).unwrap();
    assert!(f.focused().is_none());
    assert_eq!(f.items().count(), count);
    assert_eq!(stream.finish(br#"{"jump":0}"#, &cache).unwrap(), base);
    assert!(stream.finish(br#"{"jump":7,"edit":{}}"#, &cache).is_none());
}

#[test]
fn css_sprite_crops_exactly_the_visible_source_pixels() {
    let mut images = crate::pictures::Pictures::default();
    let data = br##"<svg viewBox="0 0 8 6"><rect width="8" height="6" fill="red"/>
        <rect x="3" y="2" width="4" height="2" fill="#148051"/></svg>"##;
    images.vector(data).unwrap();
    let bytes = Stream::default()
        .finish(
            br#"{"width":400,"height":120,"nodes":[{},
        {"parent":0,"backdrop":1,"css":{"size":[8,4]},
            "texture":{"natural":[8,6],"size":[16],"position":[-6,-4],"repeat":"no-repeat"}}]}"#,
            &images,
        )
        .unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    let Some(Item::Raster {
        area,
        width,
        height,
        rgba,
    }) = frame.items().next()
    else {
        panic!("missing crop")
    };
    assert_eq!((width, height), (4, 2));
    assert_eq!((area.w, area.h), (8, 4));
    assert!(rgba.chunks_exact(4).all(|p| p == [20, 128, 81, 255]));
}

#[test]
fn element_geometry_stays_local_to_the_last_layout() {
    let mut scene = Stream::default();
    let images = Pictures::default();
    let data = br#"{"width":600,"height":420,"links":true,"nodes":[
        {"css":{"display":"grid","columns":[{"min":0,"fr":1},{"min":0,"fr":2}],"gap":[0,12]}},
        {"parent":0,"element":21,"runs":[{"text":"First"}]},
        {"parent":0,"element":38,"node":5,"runs":[{"text":"Second"}]}
    ]}"#;
    let bytes = scene.finish(data, &images).unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(frame.target(2, 4), None);
    assert_eq!(scene.bounds(21).unwrap().w, 196);
    let second = scene.bounds(38).unwrap();
    assert_eq!((second.x, second.w), (208, 392));
    assert_eq!(scene.bounds(5), None);
    scene.finish(br#"{"jump":5}"#, &images).unwrap();
    assert_eq!(scene.bounds(38), Some(second));
    scene
        .finish(br#"{"width":640,"height":320,"nodes":[{}]}"#, &images)
        .unwrap();
    assert_eq!(scene.bounds(38), None);
}

#[test]
fn nested_form_fits_the_dom_depth_budget() {
    fn nested(depth: usize) -> String {
        let mut scene = String::from(r#"{"width":600,"height":420,"nodes":[{}"#);
        for parent in 0..depth {
            scene.push_str(&std::format!(
                r#",{{"parent":{parent},"css":{{"display":"flex","direction":"column"}}}}"#
            ));
        }
        scene.push_str(&std::format!(
            r#",{{"parent":{depth},"node":8,"runs":[{{"text":"Field"}}]}}]}}"#
        ));
        scene
    }

    let bytes = render(nested(42).as_bytes()).unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(frame.target(2, 4), Some((8, "")));
    assert!(render(nested(MAX_DEPTH).as_bytes()).is_none());
}
