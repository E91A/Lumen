use super::{
    editor::lines::Lines,
    view::{Action, View},
    App, Command, Context, ProgramSource,
};
use crate::{
    compat::{broker::Transcript, State},
    fixed::Text,
    input::Key,
    profile::Profile,
    storage::files::Kind,
    text,
    ui::{Font, Rect, Symbol},
};

pub(super) struct Prompt {
    scroll: usize,
    area: Rect,
    text: Text<260>,
    cursor: usize,
}

impl Prompt {
    pub fn change(self, next: Self) -> Option<Rect> {
        if self.scroll != next.scroll {
            return None;
        }
        if self.area.h != 33 || next.area.h != 33 || self.area != next.area {
            return Some(self.area.union(next.area));
        }
        let ink = Font::Mono.edit_bounds(
            self.text.as_str(),
            next.text.as_str(),
            Some(self.cursor),
            Some(next.cursor),
        );
        Some(ink.move_by(self.area.x + 8, self.area.y + 6))
    }
}

fn invocation(line: &str) -> Option<(&str, &str, bool)> {
    let (line, drive) = strip_current(line.trim_start());
    let (name, args) = if let Some(quoted) = line.strip_prefix('"') {
        let (name, rest) = quoted.split_once('"')?;
        if !rest.is_empty() && !rest.starts_with(' ') {
            return None;
        }
        (name, rest.trim_start())
    } else {
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        (name, rest.trim_start())
    };
    let (name, inside) = strip_current(name);
    if name.is_empty() || name.contains(['"', ':', '\\', '/']) || (drive && inside) {
        return None;
    }
    Some((name, args, drive || inside))
}

fn strip_current(s: &str) -> (&str, bool) {
    if let Some(tail) = s.strip_prefix(".\\").or_else(|| s.strip_prefix("./")) {
        (tail, true)
    } else {
        (s, false)
    }
}

fn matches_name(filename: &str, needle: &str) -> bool {
    filename.eq_ignore_ascii_case(needle)
        || filename
            .get(..filename.len().saturating_sub(4))
            .is_some_and(|stem| stem.eq_ignore_ascii_case(needle))
            && filename
                .as_bytes()
                .last_chunk::<4>()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(b".exe"))
}

pub struct Terminal {
    history: [Text<256>; 8],
    position: usize,
    scroll: usize,
    log: Transcript,
    pub line: Text<256>,
    pub cursor: usize,
}

impl Default for Terminal {
    fn default() -> Self {
        let mut log = Transcript::default();
        log.append(
            "Lumen 0.1  /  x86-64\nType help for commands or apps for Windows programs.\n\n",
        );
        Self {
            history: [Text::new(); 8],
            position: 0,
            scroll: 0,
            log,
            line: Text::new(),
            cursor: 0,
        }
    }
}

impl Terminal {
    pub fn print(&mut self, s: &str) {
        self.scroll = 0;
        self.log.append(s);
    }

    pub fn finish(&mut self, task: super::Task<'_>) {
        self.print(task.output);
        if !task.output.ends_with('\n') && !task.output.is_empty() {
            self.print("\n");
        }
        match task.state {
            State::Exited(code) => {
                self.print(text!(96, "[{} exited with code {}]\n", task.name, code).as_str())
            }
            State::Unsupported(api) => self.print(
                text!(
                    196,
                    "[{} stopped. Lumen does not support {} yet.]\n",
                    task.name,
                    api.name()
                )
                .as_str(),
            ),
            State::Stopped => self.print("[Stopped]\n"),
            State::Fault(n) => {
                self.print(text!(96, "[App stopped by the kernel, exception {}]\n", n).as_str())
            }
            _ => (),
        }
        self.line.clear();
        self.cursor = 0;
    }

    pub fn scroll(&mut self, delta: i32, area: Rect, ctx: &Context<'_>) {
        let rows = ((area.h - 56) / 21).max(1) as usize;
        let width = (area.w - 40).max(1);
        let all = self.contents(ctx);
        let max = Lines::new(all.as_str(), width, Font::Mono)
            .count()
            .saturating_sub(rows);
        self.scroll = self
            .scroll
            .saturating_add_signed(-(delta as isize))
            .min(max);
    }

    pub(super) fn prompt(&self, area: Rect, ctx: &Context<'_>) -> Option<Prompt> {
        if self.scroll != 0 || ctx.console().state.active() {
            return None;
        }
        let log = self.log.as_str();
        if !log.is_empty() && !log.ends_with('\n') {
            return None;
        }
        let width = area.w - 40;
        let rows = ((area.h - 56) / 21).max(1) as usize;
        let completed = Lines::new(log, width, Font::Mono).count().saturating_sub(1);
        let input = text!(260, "> {}", self.line.as_str());
        let count = Lines::new(input.as_str(), width, Font::Mono).count();
        let scroll = (completed + count).saturating_sub(rows);
        let y = 16 + completed.saturating_sub(scroll) as i32 * 21;
        Some(Prompt {
            scroll,
            area: area.at(12, y - 6, area.w - 24, count.min(rows) as i32 * 21 + 12),
            text: input,
            cursor: self.cursor + 2,
        })
    }

    pub fn key(&mut self, key: Key, ctx: &Context<'_>, profile: &Profile) -> Option<Command> {
        self.scroll = 0;
        if ctx.console().state.active() && !matches!(ctx.console().state, State::Input(_)) {
            return None;
        }
        let max = if let State::Input(req) = ctx.console().state {
            req.limit()
        } else {
            255
        };
        match key {
            Key::Enter => {
                let input = self.line;
                self.line.clear();
                self.cursor = 0;
                self.position = 0;
                if matches!(ctx.console().state, State::Input(_)) {
                    return Some(Command::Answer(input));
                }
                if !input.is_empty() {
                    self.history.rotate_right(1);
                    self.history[0] = input;
                }
                self.print("> ");
                self.print(input.as_str());
                self.print("\n");
                return self.execute(input.as_str(), ctx, profile);
            }
            Key::Up | Key::Down if !ctx.console().state.active() => {
                if key == Key::Up && self.position < 8 && !self.history[self.position].is_empty() {
                    self.position += 1;
                } else if key == Key::Down {
                    self.position = self.position.saturating_sub(1);
                }
                self.line = if self.position == 0 {
                    Text::new()
                } else {
                    self.history[self.position - 1]
                };
                self.cursor = self.line.len();
            }
            Key::Char(c) if self.line.len() + c.len_utf8() <= max => {
                if self.line.insert(self.cursor, c) {
                    self.cursor += c.len_utf8();
                }
            }
            Key::Left | Key::Backspace if self.cursor > 0 => {
                self.cursor = self.line.as_str()[..self.cursor]
                    .char_indices()
                    .next_back()
                    .unwrap()
                    .0;
                if key == Key::Backspace {
                    self.line.remove(self.cursor);
                }
            }
            Key::Right if self.cursor < self.line.len() => {
                self.cursor += self.line.as_str()[self.cursor..]
                    .chars()
                    .next()
                    .unwrap()
                    .len_utf8();
            }
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.line.len(),
            Key::Delete => {
                self.line.remove(self.cursor);
            }
            Key::Tab if !ctx.console().state.active() => {
                let (prefix, drive) = strip_current(self.line.as_str());
                let prefix = prefix.trim_start_matches('"');
                let first = |s: &str| {
                    s.get(..prefix.len())
                        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
                };
                let name = if drive {
                    ctx.media
                        .entries()
                        .iter()
                        .filter(|e| e.kind == Kind::Executable)
                        .map(|e| e.name.as_str())
                        .find(|s| first(s))
                } else {
                    ctx.apps
                        .iter()
                        .map(|a| a.name)
                        .chain(profile.programs.entries().map(|(_, a)| a.name.as_str()))
                        .find(|s| first(s))
                };
                if let Some(name) = name {
                    let root = if drive { ".\\" } else { "" };
                    self.line = if name.contains(' ') {
                        text!(256, "\"{root}{name}\"")
                    } else {
                        text!(256, "{root}{name}")
                    };
                    self.cursor = self.line.len();
                }
            }
            _ => (),
        }
        None
    }

    fn execute(&mut self, raw: &str, ctx: &Context<'_>, profile: &Profile) -> Option<Command> {
        let input = raw.trim();
        let (cmd, args) = input.split_once(' ').unwrap_or((input, ""));
        match cmd {
            ""=>(),
            "help"=>self.print("apps          List installed programs\ndir .         Show files in the current drive folder\nhello.exe     Run a program by name, with optional arguments\n.\\app.exe     Run a file in the current drive folder\ninfo          Kernel and display counters\nmem           Live and peak memory, by app\ndate          Local clock\nfiles, notes, browser, settings, devices, security, games, activity, calc\nclear, echo, exit    Ctrl+C stops the current app\n"),
            "ls"|"dir" if args.trim()=="."=>{
                if ctx.media.entries().is_empty(){self.print("Open a folder in Files first.\n");}
                for entry in ctx.media.entries(){
                    self.print(text!(128,"  {:<26} {:>7} bytes\n",entry.name.as_str(),entry.size).as_str());
                }
            }
            "ls"|"apps"|"dir"=>{
                for app in ctx.apps {
                    self.print(text!(128,"  {:<26} {:>7} bytes\n",app.name,app.binary.len()).as_str());
                }
                for (_,app) in profile.programs.entries(){
                    self.print(text!(128,"  {:<26} {:>7} bytes\n",app.name.as_str(),app.bytes).as_str());
                }
            }
            "clear"|"cls"=>self.log=Transcript::default(),
            "echo"=>{self.print(args);self.print("\n");}
            "info"|"ver"=>self.print(text!(256,
                "Lumen x86-64  /  {} MiB RAM  /  {}s uptime\n{} repaints, {} pixels copied to the display\n",
                ctx.stats.memory_mib,ctx.ticks/100,ctx.stats.frames,ctx.stats.pixels).as_str()),
            "mem"=>{
                let [system,web,apps]=ctx.memory_groups();
                self.print(text!(220,
                    "Live {} KiB    Peak {} KiB    RAM detected {} MiB\nSystem {} KiB    Browser and web {} KiB    Apps {} KiB\n",
                    ctx.stats.committed_kib,ctx.stats.peak_kib,ctx.stats.memory_mib,system,web,apps).as_str());
                for task in ctx.tasks.iter().filter(|t|t.state.active()){
                    self.print(text!(180,"  PID {}  {:>6} KiB  {}\n",task.pid,task.backing_kib,task.name).as_str());
                }
            }
            "date"=>self.print(text!(56,"{}  {}\n",ctx.clock.date.as_str(),ctx.clock.time.as_str()).as_str()),
            "files"=>return Some(Command::Open(App::Files)),
            "notes"=>return Some(Command::Open(App::Notes)),
            "browser"=>return Some(Command::Open(App::Browser)),
            "games"=>return Some(Command::Open(App::Games)),
            "devices"=>return Some(Command::Open(App::Devices)),
            "security"=>return Some(Command::Open(App::Security)),
            "calc"=>return Some(Command::Open(App::Calculator)),
            "activity"=>return Some(Command::Open(App::Activity)),
            "settings"=>return Some(Command::Open(App::Settings)),
            "exit"=>return Some(Command::CloseTerminal),
            _=>{
                let line=if cmd=="run" {args.trim()}else{input};
                let Some((name,argv,drive))=invocation(line)else{
                    self.print("Use a program name. Quote names containing spaces.\n");
                    return None;
                };
                if drive{
                    let mut files=ctx.media.entries().iter().enumerate()
                        .filter(|(_,e)|e.kind==Kind::Executable && matches_name(e.name.as_str(),name));
                    if let Some((id,_))=files.next(){
                        if files.next().is_some(){
                            self.print("Ambiguous name. Select the program in Files.\n");
                            return None;
                        }
                        return Some(Command::Prepare(ProgramSource::Drive(id),Text::from_str_lossy(argv)));
                    }
                    self.print("Program not found. Use dir . to list the current drive folder.\n");
                    return None;
                }
                if let Some(id)=ctx.apps.iter().position(|a|matches_name(a.name,name)) {
                    return Some(Command::Run(id,Text::from_str_lossy(line)));
                }
                if let Some((slot,_))=profile.programs.entries().find(|(_,a)|matches_name(a.name.as_str(),name)){
                    return Some(Command::Prepare(ProgramSource::Saved(slot),Text::from_str_lossy(argv)));
                }
                self.print("Unknown command or program. Type help.\n");
            }
        }
        None
    }

    pub fn draw(&self, v: &mut View<'_, '_>, area: Rect, ctx: &Context<'_>) {
        if !v.c.visible(area) {
            if let Some(slot) = ctx.terminal.filter(|_| ctx.console().state.active()) {
                v.bind(
                    area.at(area.w - 94, area.h - 33, 77, 27),
                    Action::Stop(slot),
                );
            }
            return;
        }
        v.c.round(area, 10, 0x101011);
        v.c.fill(area.at(0, 0, area.w, 20), 0x101011);
        let x = area.x + 20;
        let width = area.w - 40;
        let font = Font::Mono;
        let all = self.contents(ctx);
        let waiting =
            ctx.console().state.active() && !matches!(ctx.console().state, State::Input(_));
        let cursor = all
            .len()
            .saturating_sub(self.line.len())
            .saturating_add(self.cursor);
        let content = all.as_str();
        let rows = ((area.h - 56) / 21).max(1) as usize;
        let lines = || Lines::new(content, width, font);
        let last = lines().count().saturating_sub(rows);
        let first = last.saturating_sub(self.scroll);
        for (i, line) in lines().skip(first).take(rows).enumerate() {
            let y = area.y + 16 + i as i32 * 21;
            let color = if line.text.starts_with("> ") {
                0xff9662
            } else {
                0xe2e1e3
            };
            v.c.text(x, y, line.text, font, color);
            if !waiting && line.contains(cursor) {
                let left = x + font.width(&content[line.start..cursor]);
                v.c.fill(Rect::new(left, y - 1, 2, 20), 0xff793e);
            }
        }
        if last > 0 {
            let track = area.h - 62;
            let thumb = (track * rows as i32 / (last + rows) as i32).max(12);
            let top = 12 + (track - thumb) * first as i32 / last as i32;
            v.c.round(area.at(area.w - 10, top, 4, thumb), 2, 0x53535a);
        }
        self.status(v, area, ctx, last - first);
    }

    fn contents(&self, ctx: &Context<'_>) -> Text<9000> {
        let mut all = Text::new();
        use core::fmt::Write as _;
        let waiting =
            ctx.console().state.active() && !matches!(ctx.console().state, State::Input(_));
        let _ = all.write_str(self.log.as_str());
        if ctx.console().state.active() {
            let _ = all.write_str(ctx.console().output);
        }
        if !ctx.console().state.active() {
            let _ = all.write_str("> ");
        }
        if !waiting {
            let _ = all.write_str(self.line.as_str());
        }
        all
    }

    fn status(&self, v: &mut View<'_, '_>, area: Rect, ctx: &Context<'_>, offset: usize) {
        let status = area.at(0, area.h - 36, area.w, 34);
        v.c.fill(status.at(14, 0, status.w - 28, 1), 0x313134);
        v.c.symbol(Symbol::Shield, status.at(15, 0, 22, 34), 16, 0x7be6bc);
        let label = if offset > 0 {
            text!(80, "{} lines above end   ·   Page Down to return", offset)
        } else if ctx.console().state.active() {
            text!(80, "{}   ·   isolated process", ctx.console().name)
        } else {
            Text::from_str_lossy("Local console")
        };
        v.c.text(
            status.x + 43,
            status.y + 9,
            label.as_str(),
            Font::Small,
            0xbdbdc0,
        );
        if ctx.console().state.active() {
            let r = status.at(status.w - 94, 3, 77, 27);
            if ctx
                .terminal
                .is_some_and(|slot| v.bind(r, Action::Stop(slot)))
            {
                v.c.round(r, 8, 0x50334a);
            }
            v.c.label(r, "Stop", Font::SmallBold, 0xff9ead);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_program_selection_leaves_arguments_intact() {
        for text in [
            r#"".\Totals 2.EXE"  -v "two words""#,
            r#".\"Totals 2.EXE" -v "two words""#,
        ] {
            assert_eq!(
                invocation(text),
                Some(("Totals 2.EXE", r#"-v "two words""#, true))
            );
        }
        assert_eq!(invocation("tool -abc"), Some(("tool", "-abc", false)));
        assert_eq!(invocation(r#"C:\tool"#), None);
        assert_eq!(invocation(r#"..\tool.exe"#), None);
        assert_eq!(invocation(r#""one.exe"two"#), None);
        assert!(matches_name("MEASURE.EXE", "measure"));
        assert!(!matches_name("MEASURE.EXE", "MEAS"));
    }
}
