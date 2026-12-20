use super::*;

struct Scene {
    pixels: std::vec::Vec<u32>,
    expected: std::vec::Vec<u32>,
    background: std::vec::Vec<u32>,
    hits: Regions,
}

impl Scene {
    fn new(screen: Rect) -> Self {
        let n = screen.pixels() as usize;
        let background = (0..n)
            .map(|i| (i as u32 * 7 + 0x11223) & 0xff_ffff)
            .collect();
        Self {
            pixels: vec![0; n],
            expected: vec![0; n],
            background,
            hits: Regions::default(),
        }
    }

    fn check(&mut self, desktop: &mut Desktop, ctx: &Context<'_>, event: &str) {
        let s = desktop.screen;
        let w = s.w as usize;
        let h = s.h as usize;
        let damage = desktop.damage();
        for &rect in damage.rectangles() {
            let clip = rect.intersect(s);
            if clip.empty() {
                continue;
            }
            for clip in clip.outside(desktop.wallpaper_cover(rect)) {
                for y in clip.y..clip.bottom() {
                    let from = y as usize * w + clip.x as usize;
                    let range = from..from + clip.w as usize;
                    self.pixels[range.clone()].copy_from_slice(&self.background[range]);
                }
            }
            desktop.draw(
                &mut Canvas::new(&mut self.pixels, w, h, clip),
                &mut self.hits,
                ctx,
            );
        }

        self.expected.copy_from_slice(&self.background);
        let mut complete = Regions::default();
        desktop.draw(
            &mut Canvas::new(&mut self.expected, w, h, s),
            &mut complete,
            ctx,
        );
        if self.pixels != self.expected {
            let at = self
                .pixels
                .iter()
                .zip(&self.expected)
                .position(|(a, b)| a != b)
                .unwrap();
            std::panic!(
                "Repaint after {event} differs at ({},{}): {:x} != {:x}. Damage {damage:?}",
                at % w,
                at / w,
                self.pixels[at],
                self.expected[at]
            );
        }
        assert_eq!(
            self.hits.controls(),
            complete.controls(),
            "Stale input targets after {event}"
        );
    }
}

#[test]
fn text_focus_and_scrolling_match_fresh_composition() {
    let clock = Clock::default();
    let ctx = snapshot(&clock);
    let s = Rect::new(0, 0, 1024, 768);
    let mut scene = Scene::new(s);
    let mut d = Desktop::new(s, Profile::default());
    scene.check(&mut d, &ctx, "boot");
    key(&mut d, &ctx, Key::Char('e'), true);
    scene.check(&mut d, &ctx, "Files");
    key(&mut d, &ctx, Key::Char('t'), true);
    scene.check(&mut d, &ctx, "Terminal");
    for i in 0..15 {
        d.terminal.print(crate::text!(40, "row {i}\n").as_str());
    }
    d.invalidate(App::Terminal);
    scene.check(&mut d, &ctx, "transcript");
    for chunk in [
        "h",
        "ello.exe ",
        "deuxième essai ",
        "a long command which extends over the right hand side",
        " by even more",
    ] {
        for ch in chunk.chars() {
            key(&mut d, &ctx, Key::Char(ch), false);
        }
        scene.check(&mut d, &ctx, chunk);
    }
    for k in [
        Key::Home,
        Key::Delete,
        Key::End,
        Key::Backspace,
        Key::PageUp,
        Key::Left,
        Key::Enter,
        Key::Up,
    ] {
        key(&mut d, &ctx, k, false);
        scene.check(&mut d, &ctx, "console edit");
    }
    key(&mut d, &ctx, Key::Char('b'), true);
    scene.check(&mut d, &ctx, "Browser");
    key(&mut d, &ctx, Key::Char('l'), true);
    scene.check(&mut d, &ctx, "focus");
    for chunk in [
        "w",
        "ww.iana.org/",
        "long-address/characters-which-make-the-field-scroll-past-the-left-edge",
    ] {
        for ch in chunk.chars() {
            key(&mut d, &ctx, Key::Char(ch), false);
        }
        scene.check(&mut d, &ctx, chunk);
    }
    for k in [Key::Backspace, Key::Delete, Key::Escape] {
        key(&mut d, &ctx, k, false);
        scene.check(&mut d, &ctx, "address");
    }
    key(&mut d, &ctx, Key::Char('n'), true);
    scene.check(&mut d, &ctx, "new note");
    key(&mut d, &ctx, Key::Char('É'), false);
    scene.check(&mut d, &ctx, "replace title");
    key(&mut d, &ctx, Key::Enter, false);
    scene.check(&mut d, &ctx, "body");
    for chunk in ["This is a new note.", "\n", "A paragraph long enough to show how multiple soft wraps can occur when editing a single line of text in a note. ", "more words\n", "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\nm\nn\no\np\nq\nr"] {
        for c in chunk.chars(){key(&mut d,&ctx,if c=='\n'{Key::Enter}else{Key::Char(c)},false);}
        scene.check(&mut d,&ctx,chunk);
    }
    for k in [
        Key::PageUp,
        Key::Up,
        Key::Left,
        Key::Backspace,
        Key::Enter,
        Key::Down,
        Key::End,
    ] {
        key(&mut d, &ctx, k, false);
        scene.check(&mut d, &ctx, "reflow");
    }
    for action in [
        Action::Tile(Placement::Left),
        Action::Show(App::Calculator),
        Action::Calc('7'),
        Action::Minimize,
        Action::Close,
        Action::Desktop,
        Action::Desktop,
        Action::Workspace(1),
        Action::Show(App::Settings),
        Action::Theme,
        Action::Workspace(0),
        Action::Show(App::Files),
        Action::Browse(Browse::Search),
        Action::Browse(Browse::Folder(Folder::Documents)),
        Action::Browse(Browse::Row(Item::Note(1))),
        Action::Show(App::Terminal),
        Action::Close,
    ] {
        d.perform(action, None, &ctx);
        scene.check(&mut d, &ctx, std::format!("{action:?}").as_str());
    }
}

#[test]
fn web_content_changes_and_offscreen_nodes_only_touch_their_visible_pixels() {
    use lumen_page_wire::{Bounds, Builder, Frame, Item};
    let clock = Clock::default();
    let mut ctx = snapshot(&clock);
    let s = Rect::new(0, 0, 1024, 768);
    let mut scene = Scene::new(s);
    let mut d = Desktop::new(s, Profile::default());
    key(&mut d, &ctx, Key::Char('b'), true);
    let page = |label: &str, x: i32, below: &str, height: u32, footer: &str| {
        let mut p = Builder::new(880, height, 0xffffff, false, footer).unwrap();
        p.push(Item::Text {
            area: Bounds {
                x,
                y: 10,
                w: 120,
                h: 24,
            },
            color: 0xff254587,
            font: 6,
            spacing: 0,
            label,
        })
        .unwrap();
        p.push(Item::Text {
            area: Bounds {
                x: 20,
                y: 950,
                w: 72,
                h: 18,
            },
            color: 0xff101010,
            font: 3,
            spacing: 0,
            label: below,
        })
        .unwrap();
        p.finish().unwrap()
    };
    let states = [
        page("First", 32, "A", 1200, "Page"),
        page("First", 32, "B", 1200, "Page"),
        page("Next", 96, "B", 1200, "Page"),
        page("Next", 96, "B", 1200, "New title"),
        page("Next", 96, "B", 1300, "New title"),
    ];
    let mut before = None;
    for (i, p) in states.iter().enumerate() {
        let frame = Frame::parse(p).unwrap();
        d.web_frame(frame, before);
        ctx.web_frame = Some(frame);
        if i == 1 {
            assert!(d.damage.empty());
        }
        if i == 2 {
            assert!(d.damage.pixels() <= 120 * 24 * 2);
        }
        scene.check(&mut d, &ctx, "web frame");
        before = Some(frame);
    }
    let wide = |color| {
        let mut page = Builder::new(1800, 1200, 0xffffff, false, "Wide").unwrap();
        page.push(Item::Box {
            area: Bounds {
                x: 820,
                y: 66,
                w: 96,
                h: 24,
            },
            color,
            radius: 5,
        })
        .unwrap();
        page.finish().unwrap()
    };
    let a = wide(0xff3d5599);
    let b = wide(0xff554433);
    let first = Frame::parse(&a).unwrap();
    d.web_frame(first, before);
    ctx.web_frame = Some(first);
    scene.check(&mut d, &ctx, "wide page");
    key(&mut d, &ctx, Key::Right, false);
    scene.check(&mut d, &ctx, "horizontal scroll");
    let second = Frame::parse(&b).unwrap();
    d.web_frame(second, Some(first));
    ctx.web_frame = Some(second);
    scene.check(&mut d, &ctx, "scrolled repaint");
    key(&mut d, &ctx, Key::Char('l'), true);
    scene.check(&mut d, &ctx, "address focus");
    key(&mut d, &ctx, Key::Char('t'), false);
    scene.check(&mut d, &ctx, "address edit");
}
