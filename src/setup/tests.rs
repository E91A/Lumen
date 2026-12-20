use super::*;

fn key(s: &mut Setup, key: Key) -> Option<Request> {
    s.key(Stroke {
        press: Default::default(),
        key,
        ctrl: false,
        shift: false,
        alt: false,
    })
}

fn type_in(s: &mut Setup, text: &str) {
    for ch in text.chars() {
        assert_eq!(key(s, Key::Char(ch)), None);
    }
}

#[test]
fn writing_requires_an_eligible_target_and_explicit_confirmation() {
    let mut setup = Setup::new(Page::Welcome);
    assert_eq!(key(&mut setup, Key::Enter), Some(Request::Probe));
    setup.drives(&[Choice::default()]);
    assert_eq!(key(&mut setup, Key::Enter), None);
    assert_eq!(setup.page(), Page::Choose);
    setup.drives(&[
        Choice::default(),
        Choice {
            eligible: true,
            slot: 4,
            ..Default::default()
        },
    ]);
    key(&mut setup, Key::Enter);
    assert_eq!(setup.page(), Page::Confirm);
    assert_eq!(key(&mut setup, Key::Enter), None);
    type_in(&mut setup, "ins");
    key(&mut setup, Key::Escape);
    key(&mut setup, Key::Enter);
    assert!(setup.secret().is_empty());
    type_in(&mut setup, "install");
    assert_eq!(key(&mut setup, Key::Enter), Some(Request::Install(4)));
    assert!(setup.secret().is_empty());
    assert_eq!(key(&mut setup, Key::Enter), None);
}

#[test]
fn incorrect_repeats_and_layout_changes_clear_input() {
    let mut s = Setup::new(Page::Create);
    type_in(&mut s, "too short");
    key(&mut s, Key::Enter);
    assert_eq!(s.page(), Page::Create);
    type_in(&mut s, " until now");
    key(&mut s, Key::Enter);
    assert_eq!(s.page(), Page::Repeat);
    type_in(&mut s, "different phrase");
    assert_eq!(key(&mut s, Key::Enter), None);
    assert!(s.secret().is_empty());
    key(&mut s, Key::Function(2));
    assert_eq!(s.page(), Page::Create);
    assert!(s.french());
    type_in(&mut s, "sample abcde");
    key(&mut s, Key::Enter);
    type_in(&mut s, "sample abcde");
    assert_eq!(key(&mut s, Key::Enter), Some(Request::Create));
    s.wipe();
    assert!(s.secret().is_empty());
}

#[test]
fn shutdown_defaults_to_cancel_and_locked_mode_cannot_open_a_live_session() {
    let mut s = Setup::new(Page::Unlock);
    type_in(&mut s, "test");
    key(&mut s, Key::Escape);
    assert!(s.secret().is_empty());
    assert_eq!(s.page(), Page::Power);
    assert_eq!(key(&mut s, Key::Enter), None);
    assert_eq!(s.page(), Page::Unlock);
    key(&mut s, Key::Escape);
    key(&mut s, Key::Tab);
    assert_eq!(key(&mut s, Key::Enter), Some(Request::Shutdown));
}
