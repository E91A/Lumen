use super::*;
use alloc::vec::Vec;

const R: Bounds = Bounds {
    x: 20,
    y: 60,
    w: 100,
    h: 20,
};

fn fixture() -> Vec<u8> {
    let mut list = Builder::new(700, 600, 0xffff_ffff, false, "Web").unwrap();
    list.push(Item::Box {
        area: R,
        color: 0xff338899,
        radius: 5,
    })
    .unwrap();
    list.push(Item::Text {
        area: R,
        color: 0x00112233,
        font: 3,
        label: "Open",
    })
    .unwrap();
    list.push(Item::Hit {
        area: R,
        node: 1,
        url: "https://example.org/",
    })
    .unwrap();
    list.finish().unwrap()
}

#[test]
fn rejects_partial_records_and_trailing_content() {
    let mut bytes = fixture();
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(frame.target(20, 60), Some((1, "https://example.org/")));
    assert_eq!(frame.target(120, 60), None);
    for n in 0..bytes.len() {
        assert!(Frame::parse(&bytes[..n]).is_none());
    }
    bytes.push(0);
    assert!(Frame::parse(&bytes).is_none());
}

#[test]
fn rejects_non_web_targets_and_bad_metrics() {
    for item in [
        Item::Hit {
            area: R,
            node: 1,
            url: "file:///system.ini",
        },
        Item::Hit {
            area: R,
            node: 0,
            url: "",
        },
        Item::Text {
            area: R,
            font: 255,
            color: 0,
            label: "wrong font",
        },
        Item::Box {
            area: Bounds { y: i32::MAX, ..R },
            color: 0,
            radius: 1,
        },
        Item::Box {
            area: R,
            color: 0,
            radius: 200,
        },
    ] {
        let mut b = Builder::new(900, 600, 0, false, "").unwrap();
        b.push(item).unwrap();
        assert!(b.finish().is_none());
    }
}

#[test]
fn byte_variations_are_bounded_and_total() {
    let mut bytes = fixture();
    for index in 0..bytes.len() {
        let old = bytes[index];
        for value in [0, 1, 7, 31, 127, 254, 255] {
            bytes[index] = value;
            if let Some(frame) = Frame::parse(&bytes) {
                assert_eq!(frame.items().count(), frame.count as usize);
                let _ = frame.target(i32::MAX, i32::MIN);
            }
        }
        bytes[index] = old;
    }
}

#[test]
fn raster_sizes_content_and_paint_cost_are_bounded() {
    let rgba = [255, 0, 20, 255, 1, 2, 3, 100];
    let image = Item::Raster {
        area: R,
        width: 2,
        height: 1,
        rgba: &rgba,
    };
    let mut list = Builder::new(700, 600, 0, false, "").unwrap();
    list.push(image).unwrap();
    let mut bytes = list.finish().unwrap();
    assert_eq!(Frame::parse(&bytes).unwrap().items().next(), Some(image));
    for n in 0..bytes.len() {
        assert!(Frame::parse(&bytes[..n]).is_none());
    }
    let offset = bytes.len() - rgba.len() - 4;
    for (w, h) in [(0u16, 1u16), (3, 1), (u16::MAX, u16::MAX), (2048, 2048)] {
        bytes[offset..offset + 2].copy_from_slice(&w.to_le_bytes());
        bytes[offset + 2..offset + 4].copy_from_slice(&h.to_le_bytes());
        assert!(Frame::parse(&bytes).is_none());
    }
    let mut cost = Builder::new(1920, 1080, 0, false, "").unwrap();
    for _ in 0..2 {
        cost.push(Item::Raster {
            area: Bounds {
                w: 1920,
                h: 1080,
                ..R
            },
            width: 2,
            height: 1,
            rgba: &rgba,
        })
        .unwrap();
    }
    assert!(cost.finish().is_none());
    let mut invalid = Builder::new(700, 600, 0, false, "").unwrap();
    assert!(invalid
        .push(Item::Raster {
            area: R,
            width: 1,
            height: 1,
            rgba: &rgba
        })
        .is_none());
}

#[test]
fn keyboard_focus_needs_a_hit_region_and_utf16_offsets_are_bounded() {
    let mut b = Builder::new(700, 600, 0, false, "").unwrap();
    b.set_focus(7);
    assert!(Frame::parse(&b.finish().unwrap())
        .unwrap()
        .focused()
        .is_none());
    for (start, valid) in [(4093, true), (4094, false), (u16::MAX, false)] {
        let mut b = Builder::new(700, 600, 0, true, "").unwrap();
        b.set_focus(7);
        b.push(Item::Hit {
            area: R,
            node: 7,
            url: "",
        })
        .unwrap();
        b.push(Item::Field {
            area: R,
            node: 7,
            start,
            color: 0xff112233,
            font: 0,
            label: "é🪴",
        })
        .unwrap();
        let data = b.finish();
        assert_eq!(data.is_some(), valid);
        if let Some(data) = data {
            let frame = Frame::parse(&data).unwrap();
            assert!(frame.editing);
            assert_eq!(frame.focused(), Some((R, "")));
            assert_eq!(frame.target(30, 65), Some((7, "")));
        }
    }
}

#[test]
fn edit_keeps_neighboring_raster_and_hit_order() {
    let mut list = Builder::new(700, 600, 0xffff_ffff, true, "Retained").unwrap();
    let behind = Item::Hit {
        area: R,
        node: 4,
        url: "",
    };
    let ahead = Item::Raster {
        area: R,
        width: 2,
        height: 1,
        rgba: &[1, 2, 3, 4, 5, 6, 7, 8],
    };
    list.push(behind).unwrap();
    let start = list.mark();
    let mut end = start;
    list.push(ahead).unwrap();
    for label in ["abc", "文字", "a much longer line", "z"] {
        let text = Item::Field {
            area: R,
            node: 4,
            start: 0,
            font: 5,
            color: 0xff111111,
            label,
        };
        list.replace(start, &mut end, |commands| commands.push(text))
            .unwrap();
        let data = list.checked().unwrap();
        assert!(Frame::parse(data)
            .unwrap()
            .items()
            .eq([behind, text, ahead]));
    }
    let before = list.checked().unwrap().to_vec();
    let mut past_image = list.mark();
    assert!(list.replace(start, &mut past_image, |_| Some(())).is_none());
    assert!(list.replace(start, &mut end, |c| c.push(ahead)).is_none());
    assert_eq!(list.checked().unwrap(), before);
    list.replace(start, &mut end, |_| Some(())).unwrap();
    assert!(Frame::parse(list.checked().unwrap())
        .unwrap()
        .items()
        .eq([behind, ahead]));
}

#[test]
fn raster_rows_exclude_padding_and_preserve_the_source() {
    let source = [12, 20, 40, 255, 0, 0, 0, 0, 18, 30, 60, 127];
    let mut list = Builder::new(700, 600, 0xffff_ffff, false, "Image").unwrap();
    for (width, height, stride) in [
        (0, 1, 0),
        (1, 0, 4),
        (1, 2, 3),
        (1, 2, 9),
        (1, 2, usize::MAX),
        (2, 2, 8),
    ] {
        assert!(list
            .raster_from(R, width, height, &source, stride)
            .is_none());
    }
    assert_eq!(list.raster_remaining(), MAX_RASTER_BYTES);
    let slice = list.raster_from(R, 1, 2, &source, 8).unwrap();
    assert_eq!(slice, [12, 20, 40, 255, 18, 30, 60, 127]);
    slice[0] = 201;
    assert_eq!(source[0], 12);
    assert_eq!(list.raster_remaining(), MAX_RASTER_BYTES - 8);
    let bytes = list.finish().unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(frame.items().count(), 1);
    let Some(Item::Raster { rgba, .. }) = frame.items().next() else {
        panic!("missing image")
    };
    assert_eq!(rgba, [201, 20, 40, 255, 18, 30, 60, 127]);
}

#[test]
fn in_place_rasters_use_the_same_budget_as_copied_images() {
    let mut list = Builder::new(700, 600, 0, false, "Image").unwrap();
    assert!(list.raster_mut(R, 0, 1).is_none());
    assert!(list.raster_mut(R, 2048, 2048).is_none());
    let first = list.raster_mut(R, 2, 1).unwrap();
    assert_eq!(first, [0; 8]);
    first[7] = 123;
    assert_eq!(list.raster_remaining(), MAX_RASTER_BYTES - 8);
    let bytes = list.finish().unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(frame.items().count(), 1);
    let Some(Item::Raster { rgba, .. }) = frame.items().next() else {
        panic!("missing raster")
    };
    assert_eq!(rgba[7], 123);
}

#[test]
fn scoped_hits_are_clipped_and_shields_clear_previous_targets() {
    let mut list = Builder::new(700, 600, 0, false, "View").unwrap();
    let behind = Item::Hit {
        area: R,
        node: 5,
        url: "https://example.org/",
    };
    let active = Item::Hit {
        area: R,
        node: 8,
        url: "",
    };
    list.push(behind).unwrap();
    list.push(Item::Shield { area: R }).unwrap();
    list.push(Item::Region {
        area: Bounds { w: 60, ..R },
        node: 21,
        width: 60,
        height: 500,
    })
    .unwrap();
    list.push(Item::View {
        layer: FIRST_REGION,
        clip: Some(Bounds { x: 40, ..R }),
    })
    .unwrap();
    list.push(active).unwrap();
    list.push(Item::View {
        layer: FIXED,
        clip: None,
    })
    .unwrap();
    list.push(Item::Outline {
        area: R,
        color: 0xff334455,
        radius: 12,
        width: 2,
    })
    .unwrap();
    let data = list.finish().unwrap();
    let f = Frame::parse(&data).unwrap();
    assert!(f.layered);
    assert_eq!(f.target(35, 65), None);
    assert_eq!(f.target(40, 65), Some((8, "")));
    assert_eq!(f.target(81, 65), None);
    for n in 0..data.len() {
        assert!(Frame::parse(&data[..n]).is_none());
    }
}

#[test]
fn invalid_scrollers_and_paint_commands_are_rejected() {
    let region = |node, width, height| Item::Region {
        area: R,
        node,
        width,
        height,
    };
    for item in [
        Item::View {
            layer: FIRST_REGION,
            clip: None,
        },
        Item::View {
            layer: 255,
            clip: Some(R),
        },
        region(0, 100, 30),
        region(2, 100, 20),
        region(2, 99, 30),
        region(2, 101, 19),
        region(2, 8200, 30),
        region(2, 110, MAX_HEIGHT + 1),
        Item::Outline {
            area: R,
            color: 0,
            radius: 65,
            width: 1,
        },
        Item::Outline {
            area: R,
            color: 0,
            radius: 0,
            width: 0,
        },
        Item::Outline {
            area: R,
            color: 0,
            radius: 0,
            width: 33,
        },
    ] {
        let mut list = Builder::new(700, 600, 0, false, "").unwrap();
        list.push(item).unwrap();
        assert!(list.finish().is_none());
    }
    for count in [1, MAX_REGIONS] {
        let mut list = Builder::new(700, 600, 0, false, "").unwrap();
        for n in 1..=count {
            list.push(region(n as u16, 100, 80)).unwrap();
        }
        list.push(region(if count == 1 { 1 } else { 80 }, 100, 80))
            .unwrap();
        assert!(list.finish().is_none());
    }
}

#[test]
fn truncated_content_is_distinct_from_password_and_focus_flags() {
    let mut list = Builder::new(700, 600, 0xffffffff, false, "Web").unwrap();
    list.mark_partial();
    let mut bytes = list.finish().unwrap();
    let frame = Frame::parse(&bytes).unwrap();
    assert!(frame.partial);
    assert!(!frame.password && !frame.editing);
    bytes[14] |= 8;
    assert!(Frame::parse(&bytes).is_none());
}

#[test]
fn a_scroll_anchor_belongs_to_its_view_and_cannot_capture_input() {
    let mut list = Builder::new(700, 600, 0xffffffff, false, "Page").unwrap();
    list.push(Item::View {
        layer: FIXED,
        clip: None,
    })
    .unwrap();
    list.push(Item::Anchor { area: R }).unwrap();
    let page = list.frame().unwrap();
    assert_eq!(page.anchor, Some((FIXED, R)));
    assert_eq!(page.target(R.x, R.y), None);
    list.push(Item::Anchor { area: R }).unwrap();
    assert!(list.frame().is_none());
}

#[test]
fn raster_work_is_verified_per_scroll_position_for_document_images_only() {
    let area = Bounds {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    };
    let below = Bounds { y: 2400, ..area };
    let mut list = Builder::new(1920, 4000, 0, false, "").unwrap();
    list.raster_mut(area, 1, 1).unwrap();
    assert!(list.raster_fits(below, 4));
    assert!(!list.raster_fits(area, 4));
    list.raster_mut(below, 1, 1).unwrap();
    let mut bytes = list.finish().unwrap();
    assert!(Frame::parse(&bytes).is_some());
    let last_y = bytes.len() - 19 + 3;
    bytes[last_y..last_y + 4].copy_from_slice(&0i32.to_le_bytes());
    assert!(Frame::parse(&bytes).is_none());
    let mut list = Builder::new(64, 4000, 0, false, "").unwrap();
    list.raster_mut(area, 1, 1).unwrap();
    list.push(Item::View {
        layer: FIXED,
        clip: None,
    })
    .unwrap();
    assert!(!list.raster_fits(below, 4));
    list.raster_mut(below, 1, 1).unwrap();
    assert!(list.finish().is_none());
}

#[test]
fn exhausted_segments_restore_work_and_layer() {
    let area = Bounds {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    };
    let below = Bounds { y: 2400, ..area };
    let mut list = Builder::new(1920, 4000, 0, false, "").unwrap();
    list.raster_mut(area, 1, 1).unwrap();
    let result = list.try_segment(|list| {
        list.raster_mut(below, 1, 1)?;
        for _ in 0..MAX_COMMANDS {
            list.push(Item::View {
                layer: FIXED,
                clip: None,
            })?;
        }
        Some(())
    });
    assert_eq!(result, Some(false));
    assert!(list.raster_fits(below, 4));
    assert!(!list.raster_fits(area, 4));
    list.raster_mut(below, 1, 1).unwrap();
    assert!(list.finish().is_some());
}
