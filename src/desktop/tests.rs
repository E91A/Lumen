mod redraw;

use super::{
    files::{Browse, Folder, Item},
    windows::Placement,
    *,
};
use crate::{
    compat,
    input::{Key, Stroke},
    ui::wallpaper,
};
use std::vec;

const APPS: &[compat::App] = &[
    compat::App::bundled("hello.exe", &[0; 2048], [0; 32]),
    compat::App::bundled("primes.exe", &[0; 3072], [0; 32]),
];

fn snapshot(clock: &Clock) -> Context<'_> {
    Context {
        web_frame: None,
        apps: APPS,
        media: MediaView::default(),
        details: &[Ok(compat::pe::Description {
            abi: compat::abi::Abi::X64,
            graphical: false,
            services: 3,
        }); 2],
        clock,
        ticks: 200,
        stats: Stats::default(),
        tasks: [Task::default(); TASK_LIMIT],
        terminal: None,
    }
}

fn key(d: &mut Desktop, ctx: &Context<'_>, k: Key, ctrl: bool) {
    d.keystroke(
        Stroke {
            press: Default::default(),
            key: k,
            ctrl,
            shift: false,
            alt: false,
        },
        ctx,
    );
}

#[test]
fn files_filter_preview_and_keyboard_open_share_the_same_selection() {
    let clock = Clock::default();
    let ctx = snapshot(&clock);
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    key(&mut d, &ctx, Key::Char('e'), true);
    key(&mut d, &ctx, Key::Char('f'), true);
    for c in "PRIM".chars() {
        key(&mut d, &ctx, Key::Char(c), false);
    }
    key(&mut d, &ctx, Key::Down, false);
    key(&mut d, &ctx, Key::Char(' '), false);
    assert!(matches!(d.overlay, Overlay::Preview(Item::Executable(1))));
    assert!(d.command().is_none());
    key(&mut d, &ctx, Key::Escape, false);
    key(&mut d, &ctx, Key::Enter, false);
    assert!(matches!(d.command(), Some(Command::Run(1, _))));
    assert_eq!(d.active(), Some(App::Terminal));
}

#[test]
fn double_click_opens_a_note_but_one_click_never_runs_an_executable() {
    let clock = Clock::default();
    let ctx = snapshot(&clock);
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    d.windows.show(App::Files);
    d.browse(Browse::Row(Item::Executable(0)), &ctx);
    assert!(d.command().is_none());
    d.browse(Browse::Folder(Folder::Documents), &ctx);
    d.browse(Browse::Row(Item::Note(1)), &ctx);
    assert_eq!(d.active(), Some(App::Files));
    d.browse(Browse::Row(Item::Note(1)), &ctx);
    assert_eq!(d.active(), Some(App::Notes));
    assert_eq!(d.editor.id, 1);
}

#[test]
fn typing_replaces_the_suggested_title_and_enter_edits_the_body() {
    let clock = Clock::default();
    let ctx = snapshot(&clock);
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    key(&mut d, &ctx, Key::Char('n'), true);
    for ch in "Fête".chars() {
        key(&mut d, &ctx, Key::Char(ch), false);
    }
    key(&mut d, &ctx, Key::Enter, false);
    key(&mut d, &ctx, Key::Char('é'), false);
    let note = d.profile.notes().last().unwrap();
    assert_eq!(note.title.as_str(), "Fête");
    assert_eq!(note.body.as_str(), "é");
    assert!(d.save_due(275));
}

#[test]
fn minimize_desktop_restores_only_previously_visible_windows() {
    let mut wm = Windows::new(Rect::new(0, 0, 1280, 800));
    wm.show(App::Files);
    wm.show(App::Terminal);
    wm.minimize(App::Terminal);
    wm.show(App::Notes);
    wm.toggle_desktop();
    assert!(wm.active().is_none());
    wm.switch(1);
    wm.show(App::Settings);
    wm.switch(0);
    wm.toggle_desktop();
    assert_eq!(wm.active(), Some(App::Notes));
    assert_eq!(wm.visible().count(), 2);
    wm.switch(1);
    assert_eq!(wm.active(), Some(App::Settings));
}

#[test]
fn partial_clock_redraw_matches_an_entire_fresh_frame() {
    let screen = Rect::new(0, 0, 1280, 800);
    let mut d = Desktop::new(screen, Profile::default());
    let mut regions = Regions::default();
    let mut pixels = vec![0u32; screen.pixels() as usize];
    let mut expected = pixels.clone();
    let old = Clock::from_local(2026, 12, 31, 23, 59).unwrap();
    let new = Clock::from_local(2027, 1, 1, 0, 0).unwrap();
    let render =
        |d: &Desktop, regions: &mut Regions, pixels: &mut [u32], damage: Rect, clock: &Clock| {
            let mut c = Canvas::new(pixels, 1280, 800, damage);
            wallpaper::draw(&mut c, screen, 0);
            d.draw(&mut c, regions, &snapshot(clock));
        };
    let initial = d.damage();
    for &r in initial.rectangles() {
        render(&d, &mut regions, &mut pixels, r, &old);
    }
    d.minute_changed();
    let area = d.damage();
    assert!(area.pixels() < screen.pixels() / 10);
    for &r in area.rectangles() {
        render(&d, &mut regions, &mut pixels, r, &new);
    }
    render(&d, &mut regions, &mut expected, screen, &new);
    assert!(
        pixels == expected,
        "old glyph pixels leaked into the next minute"
    );
}

#[test]
fn every_supported_mode_keeps_the_rail_and_window_buttons_clickable() {
    let clock = Clock::default();
    let ctx = snapshot(&clock);
    for (width, height) in [
        (1024, 768),
        (1280, 720),
        (1366, 768),
        (1280, 800),
        (1600, 900),
        (1920, 1080),
    ] {
        let screen = Rect::new(0, 0, width, height);
        let mut d = Desktop::new(screen, Profile::default());
        let mut regions = Regions::default();
        let mut pixels = vec![0u32; screen.pixels() as usize];
        for app in App::ALL {
            d.windows.show(app);
            for mode in [
                Placement::Left,
                Placement::Right,
                Placement::Maximized,
                Placement::Floating,
            ] {
                d.windows.place(app, mode);
                let r = d.windows.window(app).bounds;
                assert_eq!(r.intersect(screen), r);
                let close = Point::new(r.right() - 31, r.y + 27);

                let mut c = Canvas::new(
                    &mut pixels,
                    width as usize,
                    height as usize,
                    Rect::new(close.x, close.y, 1, 1),
                );
                d.draw(&mut c, &mut regions, &ctx);
                assert_eq!(regions.hit(close).map(|h| h.action), Some(Action::Close));
                let power = Point::new(windows::RAIL / 2, height - 42);
                assert_eq!(regions.hit(power).map(|h| h.action), Some(Action::Power));
            }
        }
    }
}

#[test]
fn a_failed_save_remains_pending_without_busy_retrying() {
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    d.new_note(10);
    assert!(d.save_due(100));
    d.saved(false, 100);
    assert!(d.save_pending());
    assert!(!d.save_due(1000));
    d.saved(true, 1001);
    assert!(!d.save_pending());
}

#[test]
fn unavailable_programs_get_an_explanation_without_a_run_request() {
    let clock = Clock::default();
    let mut ctx = snapshot(&clock);
    ctx.details = &[
        Err(compat::pe::Error::Driver),
        Err(compat::pe::Error::Import),
    ];
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    d.launch(1, Text::new(), &ctx);
    assert!(matches!(d.overlay, Overlay::Preview(Item::Executable(1))));
    key(&mut d, &ctx, Key::Enter, false);
    assert!(matches!(d.overlay, Overlay::None));
    assert!(d.command().is_none());
    d.launch(0, Text::new(), &ctx);
    key(&mut d, &ctx, Key::Enter, false);
    assert_eq!(d.active(), Some(App::Games));
    assert!(d.command().is_none());
}

#[test]
fn disk_program_requires_deliberate_approval() {
    use crate::{
        compat::abi::Abi,
        compat::pe::{Description, Error},
        storage::files::Kind,
    };
    let clock = Clock::default();
    let mut ctx = snapshot(&clock);
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    key(&mut d, &ctx, Key::Char('e'), true);
    key(&mut d, &ctx, Key::Char('d'), true);
    assert!(matches!(
        d.command(),
        Some(Command::Media(crate::storage::explorer::Request::Scan))
    ));
    ctx.media.inspected = Some((
        2,
        Ok(Description {
            abi: Abi::X86,
            graphical: false,
            services: 1,
        }),
    ));
    d.media_ready(2, Kind::Executable, true);
    key(&mut d, &ctx, Key::Enter, false);
    assert!(d.command().is_none());
    d.media_ready(2, Kind::Executable, true);
    key(&mut d, &ctx, Key::Tab, false);
    key(&mut d, &ctx, Key::Enter, false);
    assert!(matches!(d.command(), Some(Command::RunFile(2))));
    ctx.media.inspected = Some((2, Err(Error::Integrity)));
    d.media_ready(2, Kind::Executable, true);
    key(&mut d, &ctx, Key::Tab, false);
    key(&mut d, &ctx, Key::Enter, false);
    assert!(d.command().is_none());
}

#[test]
fn graphical_apps_do_not_open_a_console_or_take_over_the_shell() {
    let clock = Clock::default();
    let mut ctx = snapshot(&clock);
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    d.windows.show(App::Files);
    let details = [Ok(compat::pe::Description {
        abi: compat::abi::Abi::X64,
        graphical: true,
        services: 3,
    })];
    ctx.details = &details;
    d.launch(0, Text::new(), &ctx);
    assert!(matches!(d.command(), Some(Command::Run(0, _))));
    assert_eq!(d.active(), Some(App::Files));
    let surface = compat::broker::window::Surface {
        width: 480,
        height: 300,
        title: Text::from_str_lossy("Timer"),
        ..Default::default()
    };
    ctx.tasks[0].surface = Some(&surface);
    ctx.tasks[0].state = compat::State::Message;
    d.sync_program(&ctx);
    assert_eq!(d.active(), Some(App::Program(Slot::ALL[0])));
    assert_eq!(
        d.windows.window(App::Program(Slot::ALL[0])).bounds,
        Rect::new(438, 220, 480, 300)
    );
    d.close(App::Program(Slot::ALL[0]), &ctx);
    assert!(matches!(
        d.command(),
        Some(Command::Program(_, compat::broker::window::Input::Close))
    ));
    ctx.tasks[0].state = compat::State::Exited(0);
    ctx.tasks[0].surface = None;
    d.sync_program(&ctx);
    assert_eq!(d.active(), Some(App::Files));
    assert!(!d.windows.window(App::Terminal).open);
}

#[test]
fn independent_program_windows_and_console_admission() {
    let clock = Clock::default();
    let mut ctx = snapshot(&clock);
    ctx.stats.task_capacity = 3;
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    let surface = compat::broker::window::Surface {
        width: 480,
        height: 300,
        title: Text::from_str_lossy("Timer"),
        ..Default::default()
    };
    let [first, second, third] = Slot::ALL;
    ctx.tasks[0] = Task {
        pid: 1,
        state: compat::State::Message,
        surface: Some(&surface),
        ..Default::default()
    };
    ctx.tasks[1] = Task {
        pid: 2,
        state: compat::State::Message,
        surface: Some(&surface),
        ..Default::default()
    };
    d.sync_program(&ctx);
    assert_eq!(d.active(), Some(App::Program(second)));
    assert_ne!(ctx.label(first), ctx.label(second));
    ctx.tasks[1].abi = compat::abi::Abi::X86;
    assert_eq!(ctx.label(second).as_str(), "Timer · 32-bit");
    assert_ne!(
        d.windows.window(App::Program(first)).bounds,
        d.windows.window(App::Program(second)).bounds
    );
    key(&mut d, &ctx, Key::Char('b'), false);
    assert!(
        matches!(d.command(),Some(Command::Program(id,compat::broker::window::Input::Character('b'))) if id==second)
    );
    assert!(ctx.can_start(false));
    ctx.terminal = Some(third);
    ctx.tasks[2] = Task {
        pid: 3,
        state: compat::State::Running,
        ..Default::default()
    };
    assert!(!ctx.can_start(false));
    assert!(!ctx.can_start(true));
    ctx.tasks[1] = Task::default();
    d.sync_program(&ctx);
    assert_eq!(d.active(), Some(App::Program(first)));
    assert!(!ctx.can_start(false));
    assert!(ctx.can_start(true));
    d.close(App::Program(first), &ctx);
    assert!(
        matches!(d.command(),Some(Command::Program(id,compat::broker::window::Input::Close)) if id==first)
    );
    d.close(App::Terminal, &ctx);
    assert!(matches!(d.command(),Some(Command::Stop(id)) if id==third));
}

#[test]
fn interactive_damage() {
    let clock = Clock::default();
    let ctx = snapshot(&clock);
    let screen = Rect::new(0, 0, 1280, 800);
    let mut d = Desktop::new(screen, Profile::default());
    d.damage();
    let mut type_in = |app, input: &str| {
        d.perform(Action::Show(app), None, &ctx);
        if app == App::Browser {
            key(&mut d, &ctx, Key::Char('l'), true);
        }
        d.damage();
        let mut pixels = 0;
        for c in input.chars() {
            key(&mut d, &ctx, Key::Char(c), false);
            pixels += d.damage().pixels();
        }
        std::println!("{app:?} {} {pixels}", input.chars().count());
        pixels
    };
    let terminal = type_in(App::Terminal, "hello.exe");
    let browser = type_in(App::Browser, "www.iana.org");
    let notes = type_in(App::Notes, "A quick note for Wednesday");

    assert!((1..8_000).contains(&terminal));
    assert!((1..38_000).contains(&browser));
    assert!((1..660_000).contains(&notes));
}

#[test]
fn checking_a_file_cannot_start_a_program_or_open_html() {
    use crate::{
        compat::guard::Scan,
        storage::{explorer::Request, files::Kind},
    };
    let clock = Clock::default();
    let mut ctx = snapshot(&clock);
    let mut d = Desktop::new(Rect::new(0, 0, 1280, 800), Profile::default());
    key(&mut d, &ctx, Key::Char('e'), true);
    for kind in [Kind::Text, Kind::Html, Kind::Executable, Kind::Other] {
        let item = Item::Stored(2, kind);
        d.browse(Browse::Menu(item), &ctx);
        key(&mut d, &ctx, Key::Char('i'), true);
        assert!(matches!(
            d.command(),
            Some(Command::Media(Request::Check(2)))
        ));
        ctx.media.scan = Some((2, Scan::file(b"test")));
        d.media_ready(2, kind, false);
        assert_eq!(Desktop::preview_action(item, &ctx), Action::Dismiss);
        key(&mut d, &ctx, Key::Enter, false);
        assert!(matches!(d.overlay, Overlay::None));
        assert!(d.command().is_none());
        key(&mut d, &ctx, Key::Char('i'), true);
        assert!(matches!(
            d.command(),
            Some(Command::Media(Request::Check(2)))
        ));
        ctx.media.scan = None;
    }
    assert!(matches!(
        Desktop::preview_action(Item::Stored(2, Kind::Html), &ctx),
        Action::File(_)
    ));
    for item in [
        Item::Stored(0, Kind::Folder),
        Item::Stored(0, Kind::Volume),
        Item::Saved(0),
        Item::Note(0),
    ] {
        assert!(item.scan_index().is_none());
    }
}
