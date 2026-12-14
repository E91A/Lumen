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
