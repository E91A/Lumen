use super::*;
use crate::compat::memory::{Access, PAGE, SIZE};
use std::vec;

#[test]
fn message_width_wait_and_unicode_translation() {
    for abi in [Abi::X86, Abi::X64] {
        let mut bytes = vec![0; SIZE];
        let mut mem = Space::new(&mut bytes);
        mem.reset(if abi == Abi::X64 {
            0x140000000
        } else {
            0x400000
        });
        assert!(mem.map(0, PAGE, Access::Data));
        let p = mem.base();
        let size = if abi == Abi::X64 { 48 } else { 28 };
        let mut w = Window {
            visible: true,
            created: true,
            ..Default::default()
        };
        let mut callbacks = Callbacks::default();
        let args = Arguments {
            registers: [p, 0, 0, 0],
            sp: 0,
            abi,
        };
        mem.write(p + size, &[0x55]).unwrap();
        assert_eq!(
            w.call(&mut mem, Api::GetMessageW, args, 1, &mut callbacks),
            Ok(Effect::WaitMessage)
        );
        assert_eq!(w.wake(&mut mem, 2).unwrap(), None);
        w.input(Input::Character('a'));
        assert_eq!(w.wake(&mut mem, 3).unwrap(), Some(1));
        assert_eq!(mem.read(p + size, 1).unwrap(), [0x55]);
        assert_eq!(
            Message::read(&mem, abi, p).unwrap(),
            Message::new(WM_KEYDOWN, 65, 1)
        );
        assert_eq!(
            w.call(&mut mem, Api::TranslateMessage, args, 4, &mut callbacks),
            Ok(Effect::Return(1))
        );
        assert_eq!(
            w.call(&mut mem, Api::GetMessageA, args, 5, &mut callbacks),
            Ok(Effect::Return(1))
        );
        assert_eq!(
            Message::read(&mem, abi, p).unwrap(),
            Message::new(WM_CHAR, 97, 1)
        );
        w.messages.enqueue(Message::new(WM_QUIT, 42, 0));
        assert_eq!(
            w.call(&mut mem, Api::GetMessageA, args, 6, &mut callbacks),
            Ok(Effect::Return(0))
        );
        assert_eq!(
            Message::read(&mem, abi, p).unwrap(),
            Message::new(WM_QUIT, 42, 0)
        );
        assert!(w
            .messages
            .receive(&mut mem, p + PAGE as u64 - size + 1, abi, 7)
            .is_err());
    }
}

#[test]
fn rejects_fake_handles_kernel_addresses_and_writable_callbacks() {
    let mut bytes = vec![0; SIZE];
    let mut mem = Space::new(&mut bytes);
    mem.reset(0x140000000);
    assert!(mem.map(0, PAGE, Access::Data));
    assert!(mem.map(PAGE, PAGE, Access::Code));
    let p = mem.base();
    let mut w = Window::default();
    let mut cb = Callbacks::default();
    let mut args = Arguments {
        registers: [p, 0, 0, 0],
        ..Default::default()
    };
    mem.write(p + 8, &p.to_le_bytes()).unwrap();
    mem.write(p + 64, &(p + 128).to_le_bytes()).unwrap();
    mem.write(p + 128, b"Test\0").unwrap();
    assert_eq!(
        w.call(&mut mem, Api::RegisterClassA, args, 0, &mut cb),
        Err(WinError::BadPointer)
    );
    mem.write(p + 8, &(p + PAGE as u64).to_le_bytes()).unwrap();
    assert_eq!(
        w.call(&mut mem, Api::RegisterClassA, args, 0, &mut cb),
        Ok(Effect::Return(ATOM))
    );
    args.registers = [u64::MAX, u64::MAX, 0, 0];
    assert!(w
        .call(&mut mem, Api::SetWindowTextW, args, 0, &mut cb)
        .is_err());
    assert!(w
        .call(&mut mem, Api::DispatchMessageW, args, 0, &mut cb)
        .is_err());
    assert!(w.call(&mut mem, Api::DrawTextA, args, 0, &mut cb).is_err());
    assert!(w.call(&mut mem, Api::BeginPaint, args, 0, &mut cb).is_err());
}

#[test]
fn critical_messages_survive_bounded_input_backlog() {
    let mut w = Window {
        created: true,
        visible: true,
        ..Default::default()
    };
    for _ in 0..1000 {
        w.input(Input::Character('z'));
        w.input(Input::Click(usize::MAX));
    }
    w.input(Input::Close);
    w.input(Input::Close);
    let mut bytes = vec![0; SIZE];
    let mut mem = Space::new(&mut bytes);
    mem.reset(0x400000);
    assert!(mem.map(0, PAGE, Access::Data));
    let address = mem.base();
    for _ in 0..30 {
        assert_eq!(
            w.messages.receive(&mut mem, address, Abi::X86, 0),
            Ok(Effect::Return(1))
        );
    }
    assert_eq!(Message::read(&mem, Abi::X86, address).unwrap().id, WM_CLOSE);
    assert_eq!(
        w.messages.receive(&mut mem, address, Abi::X86, 0),
        Ok(Effect::WaitMessage)
    );
}

fn form() -> Window {
    let mut window = Window {
        visible: true,
        created: true,
        ..Default::default()
    };
    window.surface.focus = HWND;
    for (i, kind) in [
        ControlKind::Edit(Edit::new(true)),
        ControlKind::Label,
        ControlKind::Edit(Edit::new(false)),
        ControlKind::Button,
    ]
    .into_iter()
    .enumerate()
    {
        window.surface.controls[i] = Some(Control {
            id: 10 + i as u32,
            kind,
            style: 0x10000 | u32::from(i == 3),
            text: Text::new(),
            visible: true,
            rect: Rect::new(0, 35 * i as i32, 200, 30),
        });
    }
    window
}

fn control(window: &mut Window, mem: &mut Space<'_>, api: Api, registers: [u64; 4]) -> Result<u64> {
    window.control(
        mem,
        api,
        Arguments {
            registers,
            ..Default::default()
        },
    )
}

#[test]
fn child_focus_changes_select_only_visible_enabled_controls() {
    let mut w = form();
    w.input(Input::Place(usize::MAX, 0));
    w.input(Input::Key(Key::Tab, false));
    assert!(w.surface.focused(0));
    let before = w.surface.revision;
    w.input(Input::Character('é'));
    assert_eq!(w.text(CHILD).unwrap(), "é");
    assert_eq!(
        w.surface.changes_since(before),
        Some(w.child(CHILD).unwrap().rect)
    );
    w.input(Input::Place(0, 1));
    w.input(Input::Character('!'));
    assert_eq!(w.text(CHILD).unwrap(), "é!");
    w.input(Input::SelectAll);
    w.input(Input::Character('y'));
    assert_eq!(w.text(CHILD).unwrap(), "y");
    w.input(Input::Key(Key::Tab, false));
    assert!(w.surface.focused(2));
    w.input(Input::Key(Key::Tab, true));
    assert!(w.surface.focused(0));
    w.child(CHILD + 2).unwrap().style |= WS_DISABLED;
    w.input(Input::Key(Key::Tab, false));
    assert!(w.surface.focused(3));
    w.input(Input::Key(Key::Tab, false));
    assert!(w.surface.focused(0));
    w.child(CHILD + 3).unwrap().visible = false;
    assert_eq!(w.focus(CHILD + 1), Err(WinError::Denied));
    assert_eq!(w.focus(CHILD + 2), Err(WinError::Denied));
    assert_eq!(w.focus(CHILD + 3), Err(WinError::Denied));
    assert_eq!(w.focus(u64::MAX), Err(WinError::Handle));
    assert!(w.surface.focused(0));
}

#[test]
fn command_notifications_use_the_control_id_and_real_handle() {
    let mut w = form();
    let mut bytes = vec![0; SIZE];
    let mut mem = Space::new(&mut bytes);
    mem.reset(0x400000);
    assert!(mem.map(0, PAGE, Access::Data));
    let p = mem.base();
    w.child(CHILD).unwrap().id = 0x44aa_000a;
    assert_eq!(
        control(&mut w, &mut mem, Api::GetDlgItem, [HWND, 0x44aa_000a, 0, 0]),
        Ok(CHILD)
    );
    assert_eq!(
        control(&mut w, &mut mem, Api::GetDlgItem, [CHILD, 10, 0, 0]),
        Err(WinError::Handle)
    );
    assert_eq!(
        control(&mut w, &mut mem, Api::GetParent, [CHILD, 0, 0, 0]),
        Ok(HWND)
    );
    assert_eq!(
        control(&mut w, &mut mem, Api::SetFocus, [CHILD, 0, 0, 0]),
        Ok(HWND)
    );
    w.input(Input::Character('x'));
    w.input(Input::Character('\r'));
    assert_eq!(control(&mut w, &mut mem, Api::GetFocus, [0; 4]), Ok(CHILD));
    assert_eq!(
        control(&mut w, &mut mem, Api::EnableWindow, [CHILD, 0, 0, 0]),
        Ok(0)
    );
    assert_eq!(control(&mut w, &mut mem, Api::GetFocus, [0; 4]), Ok(HWND));
    w.input(Input::Place(0, 0));
    assert_eq!(
        control(&mut w, &mut mem, Api::EnableWindow, [CHILD, 1, 0, 0]),
        Ok(1)
    );
    for (code, child) in [
        (0x100_000a, CHILD),
        (0x300_000a, CHILD),
        (13, CHILD + 3),
        (0x200_000a, CHILD),
    ] {
        assert_eq!(
            w.messages.receive(&mut mem, p, Abi::X86, 0),
            Ok(Effect::Return(1))
        );
        assert_eq!(
            Message::read(&mem, Abi::X86, p).unwrap(),
            Message::new(WM_COMMAND, code, child)
        );
    }
    assert_eq!(
        w.messages.receive(&mut mem, p, Abi::X86, 0),
        Ok(Effect::WaitMessage)
    );
}

#[test]
fn text_and_selection_calls_bound_every_guest_write() {
    for abi in [Abi::X64, Abi::X86] {
        let mut bytes = vec![0; SIZE];
        let mut mem = Space::new(&mut bytes);
        mem.reset(if abi == Abi::X64 {
            0x140000000
        } else {
            0x400000
        });
        assert!(mem.map(0, PAGE, Access::Data));
        assert!(mem.map(PAGE, PAGE, Access::Code));
        let p = mem.base();
        let end = p + PAGE as u64;
        let mut w = form();
        let value = "aé🐾b";
        let data: std::vec::Vec<_> = value
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        mem.write(p, &data).unwrap();
        assert_eq!(
            control(&mut w, &mut mem, Api::SetDlgItemTextW, [HWND, 10, p, 0]),
            Ok(1)
        );
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::GetWindowTextLengthA,
                [CHILD, 0, 0, 0]
            ),
            Ok(8)
        );
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::GetWindowTextLengthW,
                [CHILD, 0, 0, 0]
            ),
            Ok(5)
        );
        mem.write(p + 20, &[0x5a; 16]).unwrap();
        assert_eq!(
            control(&mut w, &mut mem, Api::GetWindowTextW, [CHILD, p + 20, 4, 0]),
            Ok(2)
        );
        assert_eq!(mem.read(p + 20, 7).unwrap(), [97, 0, 233, 0, 0, 0, 0x5a]);
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::GetDlgItemTextA,
                [HWND, 10, p + 28, 3]
            ),
            Ok(1)
        );
        assert_eq!(mem.read(p + 28, 3).unwrap(), [97, 0, 0x5a]);
        assert_eq!(
            control(&mut w, &mut mem, Api::GetWindowTextW, [CHILD, 0, 0, 0]),
            Ok(0)
        );
        mem.write(end - 4, &[0x55; 4]).unwrap();
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::GetWindowTextW,
                [CHILD, end - 4, 9, 0]
            ),
            Err(WinError::BadPointer)
        );
        assert_eq!(mem.read(end - 4, 4).unwrap(), [0x55; 4]);
        let sp = p + 256;
        let index = sp + 5 * abi.width() as u64;
        mem.write(index, &4u64.to_le_bytes()[..abi.width()])
            .unwrap();
        assert_eq!(
            w.control(
                &mut mem,
                Api::SendDlgItemMessageW,
                Arguments {
                    abi,
                    sp,
                    registers: [HWND, 10, 0xb1, 2]
                }
            ),
            Ok(0)
        );
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::SendMessageW,
                [CHILD, 0xb0, p + 32, end]
            ),
            Err(WinError::BadPointer)
        );
        assert_eq!(mem.read_u32(p + 32), Some(0x5a5a5a5a));
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::SendMessageW,
                [CHILD, 0xb0, p + 32, p + 36]
            ),
            Ok(0x40002)
        );
        assert_eq!(
            (mem.read_u32(p + 32), mem.read_u32(p + 36)),
            (Some(2), Some(4))
        );
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::SendMessageA,
                [CHILD, 0xc2, 1, u64::MAX]
            ),
            Err(WinError::BadPointer)
        );
        assert_eq!(w.text(CHILD).unwrap(), value);
        mem.write(p + 60, b"x\0").unwrap();
        assert_eq!(
            control(
                &mut w,
                &mut mem,
                Api::SendMessageA,
                [CHILD, 0xc2, 1, p + 60]
            ),
            Ok(0)
        );
        assert_eq!(w.text(CHILD).unwrap(), "aéxb");
        assert_eq!(
            control(&mut w, &mut mem, Api::SendMessageA, [CHILD, 0xb8, 0, 0]),
            Ok(1)
        );
        assert_eq!(
            control(&mut w, &mut mem, Api::SendMessageW, [CHILD, 0xcf, 1, 0]),
            Ok(1)
        );
        w.input(Input::Place(0, 0));
        w.input(Input::Character('o'));
        assert_eq!(w.text(CHILD).unwrap(), "aéxb");
        assert_eq!(
            control(&mut w, &mut mem, Api::SendMessageW, [CHILD, 0x111, 0, 0]),
            Err(WinError::Parameter)
        );
        assert_eq!(
            control(&mut w, &mut mem, Api::SendMessageW, [u64::MAX, 0xd, 4, p]),
            Err(WinError::Handle)
        );
    }
}
