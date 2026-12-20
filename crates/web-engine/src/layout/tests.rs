use super::*;
use lumen_page_wire::Frame;

#[test]
fn outer_shadows_paint_back_to_front_and_do_not_expand_hit_targets() {
    let frame = render(
        br#"{
        "width":640,"height":480,"nodes":[
            {},
            {"parent":0,"css":{"size":[140,56]},"node":9,"radius":8,"background":4294967295,
                "shadows":[
                    {"color":2147483648,"offset":[0,1],"blur":4,"spread":-1},
                    {"color":1073741824,"offset":[0,4],"blur":12,"spread":2}
                ]}
        ]}"#,
    )
    .unwrap();
    let page = Frame::parse(&frame).unwrap();
    let mut items = page.items();
    for blur in [12, 4] {
        let Item::Shadow { shadow, .. } = items.next().unwrap() else {
            panic!()
        };
        assert_eq!(shadow.blur, blur);
        assert_eq!(shadow.radius, 8);
    }
    assert!(matches!(items.next(), Some(Item::Box { radius: 8, .. })));
    assert_eq!(page.target(136, 52), Some((9, "")));
    assert_eq!(page.target(142, 56), None);
}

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
fn stream_reserves_the_scene_header_and_preserves_a_complete_prefix() {
    let cache = Pictures::default();
    let mut scene = Stream::default();
    let too_large = alloc::vec![b' '; MAX_SCENE];
    assert_eq!(scene.append(&too_large), None);
    assert_eq!(scene.append(b"[{}]"), Some(true));
    assert_eq!(scene.append(b"[]"), None);
    assert_eq!(scene.append(&too_large), Some(false));
    assert_eq!(scene.count, 1);
    assert_eq!(scene.bytes, 4);
    let mut remaining = alloc::vec![b' '; MAX_SCENE - SCENE_HEADER - scene.bytes];
    remaining[..4].copy_from_slice(b"[{}]");
    assert_eq!(scene.append(&remaining), Some(true));
    assert_eq!(scene.append(b"[{}]"), Some(false));
    let bytes = scene
        .finish(br#"{"width":400,"height":120,"partial":true}"#, &cache)
        .unwrap();
    assert!(Frame::parse(&bytes).unwrap().partial);
    assert_eq!(scene.count, 0);
    assert_eq!(scene.bytes, 0);
    assert_eq!(scene.append(b"[{}]"), Some(true));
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
fn same_sized_avatar_children_respect_the_rounded_overflow_clip() {
    let mut images = crate::pictures::Pictures::default();
    let data = br#"<svg viewBox="0 0 16 16"><rect width="16" height="16" fill="red"/></svg>"#;
    images.vector(data, 1).unwrap();
    let bytes = Stream::default()
        .finish(
            br#"{"width":400,"height":120,"nodes":[{},
                {"radius":8,"css":{"size":[16,16],"overflow":[1,1]}},
                {"parent":1,"css":{"size":[16,16]}},
                {"parent":2,"picture":1,"css":{"size":[16,16]}},
                {"parent":0,"picture":1,"css":{"size":[16,16]}},
                {"radius":4,"css":{"size":[16,16]}},
                {"parent":5,"picture":1,"css":{"size":[16,16]}}
            ]}"#,
            &images,
        )
        .unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    let radii: alloc::vec::Vec<_> = frame
        .items()
        .filter_map(|item| match item {
            Item::Raster { radius, .. } => Some(radius),
            _ => None,
        })
        .collect();
    assert_eq!(radii, [8, 0, 0]);
}

#[test]
fn css_sprite_crops_exactly_the_visible_source_pixels() {
    let mut images = crate::pictures::Pictures::default();
    let data = br##"<svg viewBox="0 0 8 6"><rect width="8" height="6" fill="red"/>
        <rect x="3" y="2" width="4" height="2" fill="#148051"/></svg>"##;
    images.vector(data, 1).unwrap();
    let bytes = Stream::default()
        .finish(
            br#"{"width":400,"height":120,"nodes":[{},
        {"parent":0,"css":{"size":[8,4]},
            "textures":[{"image":1,"natural":[8,6],"size":[16],"position":[-6,-4],"repeat":"no-repeat"}]}]}"#,
            &images,
        )
        .unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    let Some(Item::Raster {
        area,
        width,
        height,
        rgba,
        ..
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
fn concealed_boxes_reserve_space_without_painting_or_intercepting_input() {
    let mut scene = Stream::default();
    let data = br#"{"width":600,"height":420,"nodes":[{},
        {"parent":0,"element":21,"node":5,"css":{"size":[140,38]},"concealed":true,
         "background":4294967295,"shield":true,"runs":[
             {"text":"Reserved","node":6,"concealed":true},{"text":"Here","node":7}
         ]},
        {"parent":0,"element":22,"node":8,"css":{"size":[140,24]}}
    ]}"#;
    let bytes = scene.finish(data, &Pictures::default()).unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(scene.bounds(21).unwrap().h, 38);
    assert_eq!(scene.bounds(22).unwrap().y, 38);
    assert_eq!(frame.target(2, 4), None);
    assert_eq!(frame.target(2, 40), Some((8, "")));
    let mut labels = frame.items().filter_map(|item| match item {
        Item::Text { area, label, .. } => Some((area, label)),
        Item::Shield { .. } | Item::Box { .. } => panic!(),
        _ => None,
    });
    let (area, label) = labels.next().unwrap();
    assert_eq!(label, "Here");
    assert!(area.x > 0);
    assert_eq!(frame.target(area.x + 1, area.y + 1), Some((7, "")));
    assert!(labels.next().is_none());
}

#[test]
fn size_containment_keeps_virtual_list_space_out_of_a_flex_items_minimum() {
    let mut scene = Stream::default();
    let data = br#"{"width":600,"height":420,"nodes":[{},
        {"parent":0,"element":21,"css":{"display":"flex","direction":"column","max":[null,320]}},
        {"parent":1,"element":22,"css":{"size":[null,2320],"shrink":1}},
        {"parent":2,"element":23,"css":{"size":["100%","100%"],"contain_size":true,"overflow":[2,2]}},
        {"parent":3,"element":24,"css":{"position":"relative","size":["100%",2320]}},
        {"parent":4,"element":25,"css":{"position":"absolute","inset":[0,0,null,0],"size":[null,40]}}
    ]}"#;
    scene.finish(data, &Pictures::default()).unwrap();
    assert_eq!(scene.bounds(21).unwrap().h, 320);
    assert_eq!(scene.bounds(22).unwrap().h, 320);
    let [_, _, _, h, _, _, _, inner, _, scroll] = scene.metrics(23).unwrap();
    assert_eq!((h, inner, scroll), (320, 320, 2320));
    assert_eq!(scene.bounds(24).unwrap().h, 2320);
    assert_eq!(scene.bounds(25).unwrap().h, 40);
}

#[test]
fn observers_can_distinguish_content_padding_and_overflow() {
    let mut scene = Stream::default();
    let data = br#"{"width":600,"height":420,"nodes":[{},
        {"parent":0,"element":22,"css":{"size":[140,38],"padding":[8,6,8,6]}},
        {"parent":1,"element":23,"css":{"size":[210,80]}}
    ]}"#;
    scene.finish(data, &Pictures::default()).unwrap();
    let [_, _, width, height, x, y, inner_width, inner_height, scroll_width, scroll_height] =
        scene.metrics(22).unwrap();
    assert_eq!((width, height), (140, 38));
    assert_eq!((x, y, inner_width, inner_height), (6, 8, 128, 22));
    assert!(scroll_width >= 216 && scroll_height >= 88);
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

#[test]
fn absolute_fields_use_the_nearest_positioned_ancestor() {
    let source=br#"{"width":400,"height":280,"nodes":[
        {},
        {"css":{"position":"relative","size":[340,100],"margin":[10,0,0,15]}},
        {"parent":1,"css":{"size":[300,60],"margin":[0,0,0,12]}},
        {"parent":2,"element":21,"css":{"position":"absolute","inset":["50%",null,null,18],"translate":[0,"-50%"],"size":[120,24]}}
    ]}"#;
    let mut stream = Stream::default();
    stream.finish(source, &Pictures::default()).unwrap();
    assert_eq!(
        stream.bounds(21),
        Some(Bounds {
            x: 33,
            y: 48,
            w: 120,
            h: 24
        })
    );
}

#[test]
fn clipped_panels_keep_geometry_without_spending_the_paint_budget() {
    let mut scene = String::from(
        r#"{"width":720,"height":520,"nodes":[{},
        {"css":{"position":"relative","overflow":[1,1],"size":[200,100]}},
        {"parent":1,"element":22,"node":22,"css":{"position":"absolute","inset":[0,null,null,220],"size":[600,600]},"background":4294967295},
        {"parent":2,"node":9,"css":{"position":"absolute","inset":[10,null,null,-218],"size":[20,20]}}"#,
    );
    for _ in 0..40 {
        scene.push_str(r#",{"parent":1,"css":{"position":"absolute","inset":[0,null,null,400],"size":[600,600]},
            "background":4294967295,"shadows":[{"color":4281541137,"offset":[0,1],"spread":0,"blur":8}]}"#);
    }
    scene.push_str(r#",{"css":{"size":[70,30]},"node":33}]}"#);
    let mut stream = Stream::default();
    let bytes = stream
        .present(scene.as_bytes(), &Pictures::default(), |b| b.to_vec())
        .unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert!(!frame.partial);
    assert_eq!(stream.bounds(22).unwrap().x, 220);
    assert_eq!(frame.target(8, 15), Some((9, "")));
    assert_eq!(frame.target(25, 115), Some((33, "")));
    assert!(!frame
        .items()
        .any(|item| matches!(item, Item::Shadow { .. } | Item::Hit { node: 22, .. })));
}

#[test]
fn a_shadow_cast_into_a_clip_remains_visible() {
    let bytes = render(
        br#"{"width":720,"height":520,"nodes":[{},
        {"css":{"position":"relative","overflow":[1,1],"size":[200,100]}},
        {"parent":1,"node":9,"css":{"position":"absolute","inset":[0,null,null,201],"size":[30,30]},
          "shadows":[{"color":4281541137,"offset":[-5,0],"spread":0,"blur":4}]}]}"#,
    )
    .unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert!(frame.items().any(|i| matches!(i, Item::Shadow { .. })));
    assert_eq!(frame.target(202, 15), None);
}

#[test]
fn independent_scroll_region_has_a_viewport_and_clips_overflow() {
    let source = br#"{"width":400,"height":280,"nodes":[
        {},
        {"css":{"position":"fixed","inset":[0,0,0,0]}, "shield":true},
        {"parent":1,"css":{"overflow":[1,2],"size":[200,100]}, "element":19},
        {"parent":2,"css":{"size":[700,500]},"node":29},
        {"parent":3,"css":{"position":"fixed","inset":[null,0,0,null],"size":[20,20]},"node":30}
    ]}"#;
    let bytes = render(source).unwrap();
    let f = Frame::parse(&bytes).unwrap();
    assert_eq!((f.width, f.height), (400, 280));
    assert!(f.layered);
    assert_eq!(f.target(10, 95), Some((29, "")));
    assert_eq!(f.target(10, 100), None);
    assert_eq!(f.target(205, 60), None);
    assert_eq!(f.target(385, 270), Some((30, "")));
    assert!(f.items().any(|i| matches!(
        i,
        Item::Region {
            node: 19,
            width: 200,
            height: 500,
            ..
        }
    )));
}

#[test]
fn transparent_outlines_do_not_cover_the_interior() {
    let bytes = render(
        br#"{"width":400,"height":280,"nodes":[
        {},{"css":{"size":[140,60],"border":2},"stroke":4280821800,"radius":16}
    ]}"#,
    )
    .unwrap();
    let f = Frame::parse(&bytes).unwrap();
    assert!(f.items().any(|i| matches!(
        i,
        Item::Outline {
            radius: 16,
            width: 2,
            ..
        }
    )));
    assert!(!f.items().any(|i| matches!(i, Item::Box { .. })));
}

#[test]
fn percentage_images_use_intrinsic_width_in_automatic_flex_bases() {
    let source=br#"{"width":600,"height":420,"nodes":[
        {},
        {"css":{"display":"flex","size":[500,null],"justify":"space-between"}},
        {"element":12,"parent":1,"css":{"display":"flex","direction":"column","padding":[0,5,0,5],"shrink":0,"max":["100%",null]}},
        {"parent":2,"css":{"size":["100%",null]}},
        {"parent":3,"element":21,"natural":210,"css":{"size":["100%",null],"aspect":2}},
        {"element":13,"parent":1,"css":{"display":"flex","direction":"column","padding":[0,5,0,5],"shrink":0,"max":["100%",null]}},
        {"parent":5,"css":{"size":["100%",null]}},
        {"parent":6,"element":22,"natural":210,"css":{"size":["100%",null],"aspect":2}}
    ]}"#;
    let mut stream = Stream::default();
    let data = stream.finish(source, &Pictures::default()).unwrap();
    assert_eq!(stream.bounds(21).unwrap().w, 210);
    assert_eq!(stream.bounds(22).unwrap().x, 285);
    assert_eq!(Frame::parse(&data).unwrap().width, 600);
}

#[test]
fn nested_math_uses_the_inner_size_and_cannot_inflate_percentage_columns() {
    let source=br#"{"width":840,"height":420,"nodes":[
        {},
        {"css":{"display":"flex","size":[480,null],"justify":"space-between"}},
        {"element":12,"parent":1,"css":{"display":"flex","direction":"column","padding":[0,5,0,5],"shrink":0,"max":["100%",null]}},
        {"parent":2,"css":{"size":["100%",null]}},
        {"parent":3,"element":21,"natural":210,"css":{"size":["100%",null],"aspect":2}},
        {"parent":3,"element":22,"css":{"size":[{"calc":[[0,1],[6,0],"add"]},20],"margin":[0,-3,0,-3]}},
        {"element":13,"parent":1,"css":{"display":"flex","direction":"column","padding":[0,5,0,5],"shrink":0,"max":["100%",null]}},
        {"parent":6,"element":23,"natural":210,"css":{"size":["100%",null],"aspect":2}},
        {"parent":6,"element":24,"css":{"size":[{"calc":[[32,0],[0,0.5],[1,0],"add",[120,0],"clamp"]},20]}}
    ]}"#;
    let mut stream = Stream::default();
    let data = stream.finish(source, &Pictures::default()).unwrap();
    assert_eq!(stream.bounds(21).unwrap().w, 210);
    assert_eq!(stream.bounds(22).unwrap().w, 216);
    assert_eq!(stream.bounds(22).unwrap().x, 2);
    assert_eq!(stream.bounds(23).unwrap().x, 265);
    assert_eq!(stream.bounds(24).unwrap().w, 106);
    assert_eq!(Frame::parse(&data).unwrap().width, 840);
}

#[test]
fn captions_wrap_within_constrained_intrinsic_image_columns() {
    let source=br#"{"width":448,"height":420,"nodes":[
        {},
        {"css":{"display":"flex","size":[448,null],"justify":"space-between"}},
        {"element":12,"parent":1,"css":{"display":"flex","direction":"column","padding":[0,5,0,5],"shrink":0,"min":[0,null],"max":["100%",null]}},
        {"parent":2,"element":21,"natural":210,"css":{"size":["100%",null],"aspect":2}},
        {"parent":2,"element":31,"line":20,"runs":[{"font":4,"text":"This long caption should fit under the first image"}]},
        {"element":13,"parent":1,"css":{"display":"flex","direction":"column","padding":[0,5,0,5],"shrink":0,"min":[0,null],"max":["100%",null]}},
        {"parent":5,"element":22,"natural":210,"css":{"size":["100%",null],"aspect":2}},
        {"parent":5,"element":32,"line":20,"runs":[{"font":4,"text":"Second image"}]}
    ]}"#;
    let mut stream = Stream::default();
    let data = stream.finish(source, &Pictures::default()).unwrap();
    assert_eq!(stream.bounds(21).unwrap().w, 210);
    assert_eq!(stream.bounds(22).unwrap().x, 233);
    assert_eq!(stream.bounds(31).unwrap().w, 210);
    assert!(stream.bounds(31).unwrap().h >= 40);
    assert_eq!(Frame::parse(&data).unwrap().width, 448);
}

#[test]
fn auto_repeated_tracks_fit_the_grid_content_box() {
    let source=br#"{"width":960,"height":420,"nodes":[
        {},
        {"css":{"display":"grid","size":[664,null],"padding":[0,12,0,12],"gap":[16,20],"columns":[{"min":200,"fr":1,"repeat":{"fit":false,"count":1}}]}},
        {"parent":1,"element":21,"css":{"size":[null,24]}},
        {"parent":1,"element":22,"css":{"size":[null,24]}},
        {"parent":1,"element":23,"css":{"size":[null,24]}},
        {"parent":1,"element":24,"css":{"size":[null,24]}},
        {"css":{"display":"grid","size":[640,null],"columns":[{"min":200,"fr":1,"repeat":{"fit":true,"count":1}}]}},
        {"parent":6,"element":25,"css":{"size":[null,28]}},
        {"parent":6,"element":26,"css":{"size":[null,28]}}
    ]}"#;
    let mut stream = Stream::default();
    let data = stream.finish(source, &Pictures::default()).unwrap();
    let first = stream.bounds(21).unwrap();
    let third = stream.bounds(23).unwrap();
    let fourth = stream.bounds(24).unwrap();
    assert_eq!((first.x, first.w), (12, 200));
    assert_eq!((third.x, third.y), (452, first.y));
    assert_eq!((fourth.x, fourth.y), (first.x, first.y + 40));
    assert_eq!(stream.bounds(25).unwrap().w, 320);
    assert_eq!(stream.bounds(26).unwrap().x, 320);
    assert_eq!(Frame::parse(&data).unwrap().width, 960);
}

#[test]
fn repeated_one_pixel_tracks_have_a_hard_upper_bound() {
    let source=br#"{"width":1024,"height":420,"nodes":[
        {},
        {"css":{"display":"grid","size":[1024,320],"columns":[{"min":1,"fr":1,"repeat":{"fit":false,"count":1}}],"rows":[{"min":0,"fr":1,"repeat":{"fit":false,"count":1}}]}},
        {"parent":1,"element":21},
        {"parent":1,"element":22}
    ]}"#;
    let mut stream = Stream::default();
    stream.finish(source, &Pictures::default()).unwrap();
    assert_eq!(stream.bounds(21).unwrap().w, 32);
    assert_eq!(stream.bounds(22).unwrap().x, 32);
    assert_eq!(stream.bounds(22).unwrap().h, 10);
}

#[test]
fn compact_layout_stream_rejects_excess_nodes_before_measuring() {
    assert!(core::mem::size_of::<Node>() <= 480);
    assert!(core::mem::size_of::<style::Css>() <= 272);
    let mut scene = Stream::default();
    let mut batch = String::from("[{}");
    for _ in 1..32 {
        batch.push_str(",{}");
    }
    batch.push(']');
    for _ in 0..MAX_NODES / 32 {
        scene.append(batch.as_bytes()).unwrap();
    }
    assert_eq!(scene.count, MAX_NODES);
    assert!(scene.append(b"[{}]").is_none());
    assert_eq!(scene.count, MAX_NODES);
    let frame = scene
        .present(
            br#"{"width":960,"height":520}"#,
            &Pictures::default(),
            |b| b.to_vec(),
        )
        .unwrap();
    assert!(Frame::parse(&frame).is_some());
}

#[test]
fn dense_pages_stop_on_a_complete_element_without_losing_the_first_links() {
    for size in [4, 360] {
        let mut scene = String::from(r#"{"width":720,"height":480,"links":true,"nodes":[{}"#);
        for id in 1..=650 {
            scene.push_str(&std::format!(r#",{{"element":{id},"line":20,"background":4294967295,"runs":[{{"node":{id},"url":"https://test.invalid/{}","underline":true,"text":"link","font":4}}]}}"#,"a".repeat(size)));
        }
        scene.push_str("]}");
        let mut stream = Stream::default();
        let data = stream
            .finish(scene.as_bytes(), &Pictures::default())
            .unwrap();
        let page = Frame::parse(&data).unwrap();
        assert!(page.partial);
        let count = page
            .items()
            .filter(|it| matches!(it, Item::Hit { .. }))
            .count();
        assert!((200..650).contains(&count));
        assert_eq!(page.items().count(), count * 4);
        assert!(stream.bounds(count as u16).is_some());
        assert!(stream.bounds(count as u16 + 1).is_none());
        assert_eq!(page.height, count as u32 * 20);
        let focused = stream
            .finish(br#"{"jump":1}"#, &Pictures::default())
            .unwrap();
        assert!(Frame::parse(&focused).unwrap().focused().is_some());
    }
}

#[test]
fn dense_pages_do_not_drop_a_pending_modal() {
    let mut scene = String::from(r#"{"width":640,"height":480,"nodes":[{}"#);
    for _ in 0..600 {
        scene.push_str(
            r#",{"background":4294967295,"runs":[{"node":2,"underline":true,"text":"a link"}]}"#,
        );
    }
    scene.push_str(
        r#",{"shield":true,"css":{"position":"fixed","size":[160,80],"inset":[0,null,null,0]}},
        {"parent":601,"node":33,"element":33,"css":{"size":[80,36]},"runs":[{"text":"Close"}]}]}"#,
    );
    let mut stream = Stream::default();
    let data = stream
        .finish(scene.as_bytes(), &Pictures::default())
        .unwrap();
    let page = Frame::parse(&data).unwrap();
    assert!(page.partial);
    assert!(page.items().any(|op| matches!(op, Item::Shield { .. })));
    assert_eq!(page.target(6, 8), Some((33, "")));
    assert_eq!(page.target(105, 10), None);
    assert!(stream.bounds(33).is_some());
    assert!(page
        .items()
        .any(|op| matches!(op, Item::Hit { node: 2, .. })));
}

#[test]
fn budget_recovery_keeps_the_focused_field_and_its_clip() {
    let mut scene = String::from(
        r#"{"width":720,"height":480,"editing":true,"retain":true,"focus":72,"nodes":[{}"#,
    );
    for id in 1..=610 {
        scene.push_str(&std::format!(r#",{{"element":{id},"background":4294967295,"runs":[{{"node":1,"underline":true,"text":"link"}}]}}"#));
    }
    scene.push_str(r#",{"css":{"size":[170,36],"overflow":[1,1]}},
        {"parent":611,"node":72,"element":660,"css":{"size":[180,32]},"field":{"caret":0,"anchor":0},"runs":[{"text":"one","font":4}]}]}"#);
    let mut stream = Stream::default();
    let data = stream
        .finish(scene.as_bytes(), &Pictures::default())
        .unwrap();
    let page = Frame::parse(&data).unwrap();
    assert!(page.partial && page.layered);
    assert!(page.focused().is_some());
    assert!(stream.bounds(660).is_some());
    assert!(stream.bounds(609).is_none());
    let edit =
        br#"{"edit":{"node":72,"field":{"caret":3,"anchor":3},"runs":[{"text":"two","font":4}]}}"#;
    let data = stream.finish(edit, &Pictures::default()).unwrap();
    let page = Frame::parse(&data).unwrap();
    assert!(page.items().any(|v| matches!(
        v,
        Item::Field {
            node: 72,
            label: "two",
            ..
        }
    )));
}

#[test]
fn over_budget_foreground_never_exposes_unshielded_controls() {
    let mut scene = String::from(
        r#"{"width":1920,"height":1080,"nodes":[{},{"node":9,"css":{"size":[80,80]}}"#,
    );
    for _ in 0..15 {
        scene.push_str(r#",{"shield":true,"background":4294967295,"css":{"position":"fixed","inset":[0,0,0,0]}}"#);
    }
    scene.push_str("]}");
    assert!(render(scene.as_bytes()).is_none());
}

#[test]
fn an_anchor_marks_the_laid_out_heading_for_only_one_frame() {
    let mut stream = Stream::default();
    let message=br#"{"width":600,"height":480,"anchor":2,"links":true,"nodes":[{},{"css":{"size":[300,900]}},{"runs":[{"text":"Heading"}]}]}"#;
    let data = stream.finish(message, &Pictures::default()).unwrap();
    let page = Frame::parse(&data).unwrap();
    let (layer, area) = page.anchor.unwrap();
    assert_eq!((layer, area.y), (lumen_page_wire::DOCUMENT, 900));
    assert!(stream
        .finish(br#"{"jump":1}"#, &Pictures::default())
        .is_none());
}

#[test]
fn galleries_share_a_paint_budget_only_when_their_images_overlap_in_view() {
    let mut images = Pictures::default();
    let data = br#"<svg width="8" height="8"><rect width="8" height="8" fill="green"/></svg>"#;
    images.vector(data, 1).unwrap();
    let mut input = String::from(r#"{"width":800,"height":480,"nodes":[{}"#);
    for _ in 0..10 {
        input.push_str(r#",{"picture":1,"css":{"size":[800,500]}}"#);
    }
    input.push_str(r#",{"runs":[{"text":"More cards"}]}]}"#);
    let overlap = input.replace(
        r#""size""#,
        r#""position":"absolute","inset":[0,null,null,0],"size""#,
    );
    for (scene, count, partial) in [(input, 10, false), (overlap, 6, true)] {
        let bytes = Stream::default().finish(scene.as_bytes(), &images).unwrap();
        let page = Frame::parse(&bytes).unwrap();
        assert_eq!(page.partial, partial);
        assert_eq!(
            page.items()
                .filter(|i| matches!(i, Item::Raster { .. }))
                .count(),
            count
        );
        assert!(page.items().any(|i| matches!(
            i,
            Item::Text {
                label: "More cards",
                ..
            }
        )));
    }
}

#[test]
fn preserved_space_runs_wrap_without_losing_words_or_forced_breaks() {
    let frame = render(
        br#"{"width":98,"height":120,"nodes":[
        {"line":20,"preserve":true,"runs":[{"font":5,"text":"First   choice     second choice\nThird line"}]}
        ]}"#
    ).unwrap();
    let page = Frame::parse(&frame).unwrap();
    let mut rows = alloc::vec::Vec::new();
    for item in page.items() {
        if let Item::Text { area, label, .. } = item {
            rows.push((area.y, label));
        }
    }
    assert_eq!(
        rows,
        [
            (0, "First   choice     "),
            (20, "second choice"),
            (40, "Third line")
        ]
    );
}

#[test]
fn preformatted_text_without_wrap_restricts_breaks_to_newlines() {
    let frame = render(
        br#"{"width":80,"height":100,"nodes":[
        {"line":20,"preserve":true,"nowrap":true,"runs":[{"font":5,"text":"one    two    three\nfour"}]}
        ]}"#
    ).unwrap();
    let page = Frame::parse(&frame).unwrap();
    assert!(page
        .items()
        .any(|item| matches!(item, Item::Text {area, label: "four", ..} if area.y == 20)));
}

#[test]
fn table_rows_past_thirty_two_retain_their_own_position() {
    let source=br#"{"width":400,"height":120,"nodes":[
        {"css":{"display":"grid","align_content":"start","columns":[{},{"fr":1}]}},
        {"parent":0,"css":{"row":[32,1],"column":[1,1]},"runs":[{"text":"1"}],"node":1,"line":22},
        {"parent":0,"css":{"row":[33,1],"column":[1,1]},"runs":[{"text":"2"}],"node":2,"line":22},
        {"parent":0,"css":{"row":[33,1],"column":[2,1]},"runs":[{"text":"Next story"}],"node":3,"line":22}
        ]}"#;
    let frame = render(source).unwrap();
    let page = Frame::parse(&frame).unwrap();
    assert_eq!(page.target(2, 1), Some((1, "")));
    assert_eq!(page.target(2, 24), Some((2, "")));
    assert_eq!(page.target(40, 24), Some((3, "")));
}

#[test]
fn alpha_masks_apply_color_on_the_output_only() {
    let mut images = crate::pictures::Pictures::default();
    let data = br#"<svg viewBox="0 0 2 1"><rect width="1" height="1" fill="red"/></svg>"#;
    images.vector(data, 1).unwrap();
    let scene=br#"{"width":120,"height":120,"nodes":[{},
        {"parent":0,"css":{"size":[2,1]},"textures":[{"image":1,"mask":2148676694,"natural":[2,1],"repeat":"no-repeat"}]},
        {"parent":0,"css":{"size":[2,1]},"textures":[{"image":1,"natural":[2,1]}]}]}"#;
    let bytes = Stream::default().finish(scene, &images).unwrap();
    let page = Frame::parse(&bytes).unwrap();
    let mut rasters = page.items().filter_map(|item| match item {
        Item::Raster { rgba, .. } => Some(rgba),
        _ => None,
    });
    let painted = rasters.next().unwrap();
    assert_eq!(&painted[..4], &[0x12, 0x34, 0x56, 0x80]);
    assert_eq!(painted[7], 0);
    assert_eq!(&rasters.next().unwrap()[..4], &[255, 0, 0, 255]);
}

#[test]
fn repeated_textures_straddle_a_gradient_in_css_paint_order() {
    let mut images = crate::pictures::Pictures::default();
    images
        .vector(
            br#"<svg width="2" height="2"><rect width="2" height="2" fill="blue"/></svg>"#,
            1,
        )
        .unwrap();
    let scene = br#"{"width":120,"height":120,"nodes":[{},{"parent":0,"css":{"size":[60,10]},
    "textures":[{"index":0,"image":1,"natural":[2,2],"position":[0,0],"repeat":"no-repeat"},
    {"index":2,"image":1,"natural":[2,2],"position":["100%",0],"repeat":"no-repeat"}],
    "gradients":[{"index":1,"angle":90,"stops":[[4294901760,null],[4294901760,null]]}]}]}"#;
    let bytes = Stream::default().finish(scene, &images).unwrap();
    let page = Frame::parse(&bytes).unwrap();
    let draws: Vec<_> = page
        .items()
        .filter_map(|item| match item {
            Item::Raster { area, rgba, .. } => Some((area.x, area.w, rgba[0], rgba[2])),
            _ => None,
        })
        .collect();
    assert_eq!(draws, [(58, 2, 0, 255), (0, 60, 255, 0), (0, 2, 0, 255)]);
}

#[test]
fn vector_text_uses_the_rendered_viewport_and_stays_inside_the_image() {
    let mut images = crate::pictures::Pictures::default();
    let data = br##"<svg width="100%" height="225" text-anchor="middle" fill="#eceeef">
        <rect width="100%" height="100%" fill="#55595c"/>
        <text x="50%" y="50%" dy=".3em">Center label</text>
        <text x="0%" y="90%">Overhang</text>
        <text x="60%" y="30%" display="none">Hidden</text>
        <script>Untrusted</script></svg>"##;
    images.vector(data, 4).unwrap();
    let scene = br#"{"width":400,"height":260,"nodes":[{},
        {"parent":0,"picture":1,"css":{"size":[300,225]}}]}"#;
    let bytes = Stream::default().finish(scene, &images).unwrap();
    let page = Frame::parse(&bytes).unwrap();
    let mut items = page.items();
    assert!(
        matches!(items.next(), Some(Item::Raster{rgba,..}) if rgba[0..4]==[0x55,0x59,0x5c,0xff])
    );
    let Some(Item::Text {
        area, label, color, ..
    }) = items.next()
    else {
        panic!("missing label")
    };
    assert_eq!(color, 0xffeceeef);
    assert_eq!(label, "Center label");
    assert!((149..=151).contains(&(area.x + area.w / 2)));
    assert!((108..=116).contains(&(area.y + area.h / 2)));
    assert!(items.next().is_none());
}

#[test]
fn selection_arrow_keeps_its_space_beside_long_labels() {
    let bytes=render(br#"{"width":400,"height":280,"nodes":[{},{"parent":0,"choice":1,
    "css":{"size":[108,32]},"node":13,"middle":true,"nowrap":true,
    "runs":[{"text":"An item that extends past the end of the field","color":4278190080,"font":5}]}]}"#).unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    let mut found = false;
    for item in frame.items() {
        if let Item::Text { area, label, .. } = item {
            if label == "▾" {
                assert_eq!(area.x, 89);
                found = true;
            } else {
                assert!(area.x + area.w <= 86);
            }
        }
    }
    assert!(found);
    assert_eq!(frame.target(96, 13), Some((13, "")));
}

#[test]
fn padded_link_covers_the_background_without_moving_the_next_row() {
    let output=render(br#"{
        "width":220,"height":120,"nodes":[
            {"line":21,"runs":[
             {"text":"See ","font":4},
             {"text":"APIs","font":4,"node":9,"url":"https://example.org/","background":4291559424,"left":7,"right":11,"radius":3,"underline":true},
             {"text":" then","font":4}
            ]}
        ]}"#).unwrap();
    let page = Frame::parse(&output).unwrap();
    let area = page
        .items()
        .find_map(|i| match i {
            Item::Hit { area, node: 9, .. } => Some(area),
            _ => None,
        })
        .unwrap();
    let label = page
        .items()
        .find_map(|i| match i {
            Item::Text {
                area,
                label: "APIs",
                ..
            } => Some(area),
            _ => None,
        })
        .unwrap();
    assert_eq!(area.x + 7, label.x);
    assert_eq!(area.w, label.w + 18);
    assert!(page
        .items()
        .any(|i| matches!(i,Item::Box{area:b,color:4291559424,radius:3}if b==area)));
    assert!(page.items().any(
        |i| matches!(i,Item::Text{area:b,label:"then",..}if b.y==area.y && b.x>=area.x+area.w)
    ));
}

#[test]
fn inline_sides_only_occupy_the_outer_fragments() {
    let output=render(br#"{
        "width":102,"height":160,"nodes":[
            {"line":20,"runs":[{"text":"start here again finish","font":4,"node":7,"left":31,"right":25}]}
        ]}"#).unwrap();
    let page = Frame::parse(&output).unwrap();
    let text = page
        .items()
        .filter_map(|i| match i {
            Item::Text { area, .. } => Some(area),
            _ => None,
        })
        .collect::<Vec<_>>();
    let hits = page
        .items()
        .filter_map(|i| match i {
            Item::Hit { area, .. } => Some(area),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(text.len(), hits.len());
    assert!(text.len() >= 2);
    for (i, (label, hit)) in text.iter().zip(hits.iter()).enumerate() {
        let left = if i == 0 { 31 } else { 0 };
        let right = if i == text.len() - 1 { 25 } else { 0 };
        assert_eq!(label.x, hit.x + left);
        assert_eq!(label.w + left + right, hit.w);
    }
}

#[test]
fn separate_icon_instances_can_use_the_same_alpha_channel() {
    let mut images = crate::pictures::Pictures::default();
    let data = br#"<svg fill="currentColor" viewBox="0 0 2 1"><rect width="1" height="1"/></svg>"#;
    images.vector(data, 1).unwrap();
    let scene = br#"{"width":120,"height":120,"nodes":[{},
        {"parent":0,"picture":1,"tint":2148676694,"css":{"size":[2,1]}},
        {"parent":0,"picture":1,"tint":4294901760,"css":{"size":[2,1]}}]}"#;
    let bytes = Stream::default().finish(scene, &images).unwrap();
    let page = Frame::parse(&bytes).unwrap();
    let instances = page
        .items()
        .filter_map(|item| match item {
            Item::Raster { rgba, .. } => Some(rgba),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(instances.len(), 2);
    assert_eq!(&instances[0][..4], &[0x12, 0x34, 0x56, 0x80]);
    assert_eq!(&instances[1][..4], &[0xff, 0, 0, 0xff]);
    assert!(instances.iter().all(|rgba| rgba[7] == 0));
}

#[test]
fn proportional_flex_panels_leave_room_for_the_caption() {
    let source=br#"{"width":840,"height":420,"nodes":[
        {},
        {"css":{"display":"flex","direction":"row-reverse","size":[514,null],"gap":[16,16]}},
        {"parent":1,"element":2,"css":{"display":"flex","direction":"column","grow":1,"shrink":1,"basis":"50%"}},
        {"parent":2,"runs":[{"text":"Read the latest news here."}]},
        {"parent":1,"element":4,"css":{"size":["100%","100%"],"max":["100%",null],"aspect":1.7778,"basis":"50%","position":"relative"}},
        {"parent":4,"element":5,"css":{"size":["100%","100%"],"max":["100%",null],"aspect":1.7778,"basis":"50%"},"runs":[{"text":"Image preview"}]}
    ]}"#;
    let mut stream = Stream::default();
    stream.finish(source, &Pictures::default()).unwrap();
    let media = stream.bounds(4).unwrap();
    let caption = stream.bounds(2).unwrap();
    assert_eq!((media.x, media.w, caption.x, caption.w), (0, 249, 265, 249));
    assert_eq!(stream.bounds(5).unwrap().w, 249);
    assert_eq!(media.h, 140);
    let constrained = core::str::from_utf8(source).unwrap().replace(
        r#""position":"relative""#,
        r#""position":"relative","min":[300,null]"#,
    );
    stream
        .finish(constrained.as_bytes(), &Pictures::default())
        .unwrap();
    assert_eq!(stream.bounds(4).unwrap().w, 300);
    assert_eq!(stream.bounds(2).unwrap().w, 198);
}

#[test]
fn popovers_measure_their_source_in_the_same_layout_pass() {
    let source = br#"{
        "width": 600, "height": 420, "nodes": [
            {"css":{"display":"flex","justify":"center","align":"center"}},
            {"parent":0,"css":{"size":[140,40]}},
            {"parent":0,"css":{"position":"fixed","inset":[0,0,0,0]}},
            {"parent":2,"css":{"position":"absolute","size":[200,70]},
             "placement":{"source":1,"x":{"from":1,"to":1,"shift":0},"y":{"from":0,"to":2,"shift":-20}}},
            {"parent":3,"node":9,"css":{"size":[100,40]},"runs":[{"text":"Open"}]},
            {"parent":2,"node":10,"css":{"position":"absolute","size":[80,30]},
             "placement":{"source":1,"x":{"from":1,"to":1,"shift":0},"y":{"from":2,"to":0,"shift":5}},
             "runs":[{"text":"Hint"}]}
        ]
    }"#;
    let data = render(source).unwrap();
    let page = Frame::parse(&data).unwrap();
    assert_eq!(page.target(199, 101), None);
    assert_eq!(page.target(201, 99), None);
    assert_eq!(page.target(201, 101), Some((9, "")));
    assert_eq!(page.target(261, 234), None);
    assert_eq!(page.target(261, 236), Some((10, "")));
}

#[test]
fn anchor_placement_rejects_forward_or_invalid_edges() {
    for data in [
        br#"{"width":400,"height":280,"nodes":[{},{"placement":{"source":1}}]}"#.as_slice(),
        br#"{"width":400,"height":280,"nodes":[{},{"placement":{"source":0,"x":{"from":3,"to":0,"shift":0}}}]}"#,
        br#"{"width":400,"height":280,"nodes":[{},{"placement":{"source":0,"y":{"from":1,"to":0,"shift":-2147483648}}}]}"#,
    ] {
        assert!(render(data).is_none());
    }
}

#[test]
fn stacking_changes_hit_order_without_changing_parent_clips() {
    let frame = render(br#"{
        "width": 320, "height": 240, "nodes": [
            {},
            {"parent":0,"css":{"size":[150,70],"position":"relative","overflow":[1,1]}},
            {"parent":1,"stack":5,"css":{"position":"absolute","size":[200,100],"inset":[0,null,null,0]},"node":4,"runs":[{"text":"Front"}]},
            {"parent":0,"stack":2,"css":{"position":"absolute","size":[220,110],"inset":[0,null,null,0]},"node":7,"runs":[{"text":"Behind"}]}
        ]
    }"#).unwrap();
    let page = Frame::parse(&frame).unwrap();
    assert_eq!(page.target(10, 10), Some((4, "")));
    assert_eq!(page.target(149, 69), Some((4, "")));
    assert_eq!(page.target(151, 71), Some((7, "")));
}

#[test]
fn column_flow_sizes_implicit_tracks_before_measuring_the_fixed_bar() {
    let source=br#"{"width":600,"height":420,"nodes":[
        {},
        {"parent":0,"css":{"position":"fixed","inset":[null,0,20,0],"display":"grid","implicit":{"column":true,"columns":[{"min":0,"fr":1}],"rows":[{"min":44,"max":44}]}}},
        {"parent":1,"node":1,"runs":[{"text":"Home"}]},
        {"parent":1,"node":2,"runs":[{"text":"News"}]},
        {"parent":1,"node":3,"runs":[{"text":"Live"}]}
    ]}"#;
    let data = render(source).unwrap();
    let page = Frame::parse(&data).unwrap();
    assert_eq!(page.target(199, 356), Some((1, "")));
    assert_eq!(page.target(200, 356), Some((2, "")));
    assert_eq!(page.target(401, 356), Some((3, "")));
    assert_eq!(page.target(200, 355), None);
    assert_eq!(page.target(200, 400), None);
}

#[test]
fn excessive_implicit_column_spans_fall_back_to_row_flow() {
    let list: Vec<Box<Node>> =
        serde_json::from_slice(br#"[{"css":{"implicit":{"column":true,"dense":true}}}]"#).unwrap();
    let settings = list[0].css.implicit.as_ref().unwrap();
    assert_eq!(settings.flow(32), (GridAutoFlow::ColumnDense, false));
    assert_eq!(settings.flow(33), (GridAutoFlow::Row, true));
    assert_eq!(settings.flow(255), (GridAutoFlow::Row, true));
}
