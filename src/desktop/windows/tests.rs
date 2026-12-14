use super::*;

#[test]
fn windows_are_unique_and_restore_across_spaces() {
    let mut wm = Windows::new(Rect::new(0, 0, 1280, 800));
    assert!(wm.active().is_none());
    wm.show(App::Files);
    wm.show(App::Terminal);
    wm.show(App::Terminal);
    assert_eq!(wm.visible().count(), 2);
    wm.minimize(App::Terminal);
    assert_eq!(wm.active(), Some(App::Files));
    wm.switch(1);
    assert!(wm.active().is_none());
    wm.show(App::Terminal);
    wm.switch(0);
    assert_eq!(wm.active(), Some(App::Files));
}

#[test]
fn snapping_and_maximization_preserve_float_bounds() {
    let mut wm = Windows::new(Rect::new(0, 0, 1024, 768));
    let old = wm.window(App::Files).bounds;
    wm.place(App::Files, Placement::Left);
    wm.maximize(App::Files);
    wm.maximize(App::Files);
    assert_eq!(wm.window(App::Files).bounds, old);
}
