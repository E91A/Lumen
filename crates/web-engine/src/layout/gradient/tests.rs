use super::*;
use crate::{layout::Stream, pictures::Pictures};
use lumen_page_wire::Frame;

fn brush(source: &str) -> Brush {
    let layer: Layer = serde_json::from_str(source).unwrap();
    Brush::new(&layer, 200., 100.).unwrap()
}

#[test]
fn stops_handle_implicit_offsets_hard_edges_and_premultiplied_alpha() {
    let ramp = Ramp::new(
        &[
            (0xffff0000, Length::Auto),
            (0xff00ff00, Length::Auto),
            (0xff0000ff, Length::Auto),
        ],
        100.,
    )
    .unwrap();
    assert_eq!(ramp.sample(0.5).bytes(), [0, 255, 0, 255]);
    assert_eq!(ramp.sample(0.75).bytes(), [0, 128, 128, 255]);
    let fade = Ramp::new(&[(0xffff0000, Length::Auto), (0, Length::Auto)], 100.).unwrap();
    assert_eq!(fade.sample(0.5).bytes(), [255, 0, 0, 128]);
    let cut = Ramp::new(
        &[
            (0xff000000, Length::Px(40.)),
            (0xffffffff, Length::Ratio(0.2)),
        ],
        100.,
    )
    .unwrap();
    assert_eq!(cut.sample(0.399).bytes(), [0, 0, 0, 255]);
    assert_eq!(cut.sample(0.4).bytes(), [255; 4]);
}

#[test]
fn direction_is_clockwise_from_the_top_and_strips_stay_small() {
    let up = brush(r#"{"angle":0,"stops":[[4278190080,null],[4294967295,null]]}"#);
    assert_eq!(up.geometry.at(100., 0.), 1.);
    assert_eq!(up.geometry.at(100., 100.), 0.);
    let right = brush(r#"{"angle":90,"stops":[[4278190080,null],[4294967295,null]]}"#);
    assert_eq!(right.geometry.at(200., 50.), 1.);
    let visible = Bounds {
        x: 0,
        y: 0,
        w: 640,
        h: 480,
    };
    assert_eq!(sampling(&[up], visible), [1, 256]);
    assert_eq!(sampling(&[right], visible), [256, 1]);
    let corner = brush(r#"{"corner":[1,-1],"stops":[[4278190080,null],[4294967295,null]]}"#);
    assert!((corner.geometry.at(200., 0.) - 1.).abs() < 0.0001);
    assert_eq!(sampling(&[corner], visible), [64, 64]);
}

#[test]
fn radial_layers_use_their_own_center_and_composite_in_source_order() {
    let glow = brush(
        r#"{"radial":{"position":["25%",0],"size":[100,40]},"stops":[[2164195328,0],[0,"100%"]]}"#,
    );
    let background = brush(r#"{"angle":90,"stops":[[4278190335,null],[4278190335,null]]}"#);
    let layers = [glow, background];
    assert_eq!(composite(&layers, 50., 0.).bytes(), [128, 0, 127, 255]);
    assert_eq!(composite(&layers, 50., 40.).bytes(), [0, 0, 255, 255]);
    assert_eq!(composite(&layers, 150., 0.).bytes(), [0, 0, 255, 255]);
}

#[test]
fn rounded_gradients_clip_at_display_resolution_without_baking_the_mask() {
    for (angle, expected) in [(0, (1, 194)), (90, (256, 1)), (135, (64, 64))] {
        let source = alloc::format!(
            r#"{{"width":720,"height":480,"nodes":[{{}},{{"radius":24,"css":{{"size":[512,194]}},"gradients":[{{"index":0,"angle":{angle},"stops":[[4294901760,null],[4278190335,null]]}}]}}]}}"#
        );
        let data = Stream::default()
            .finish(source.as_bytes(), &Pictures::default())
            .unwrap();
        let frame = Frame::parse(&data).unwrap();
        let Some(Item::Raster {
            area,
            width,
            height,
            radius,
            rgba,
        }) = frame.items().find(|i| matches!(i, Item::Raster { .. }))
        else {
            panic!("missing gradient")
        };
        assert_eq!((area.w, area.h), (512, 194));
        assert_eq!(radius, 24);
        assert_eq!((width, height), expected);
        assert!(rgba.chunks_exact(4).all(|p| p[3] == 255));
        if angle == 90 {
            assert!(rgba[0] > 245);
            assert!(rgba[rgba.len() - 2] > 245);
        }
    }
}

#[test]
fn degenerate_radii_and_oversized_stop_lists_do_not_allocate_pixels() {
    let invalid = serde_json::from_str::<Layer>(
        r#"{"radial":{"position":[0,0],"size":[0,22]},"stops":[[0,0],[0,1]]}"#,
    )
    .unwrap();
    assert!(Brush::new(&invalid, 800., 600.).is_none());
    let stops: Vec<_> = (0..9).map(|_| (0, Length::Auto)).collect();
    assert!(Ramp::new(&stops, 100.).is_none());
}
