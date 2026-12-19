use crate::{
    arch::{self, paging::KernelMap, timer},
    log,
    process::{Process, State, APPS},
};

pub fn run(process: &mut Process, kernel: &KernelMap, memory: &mut crate::hal::arena::Arena) {
    process.check_permissions(kernel, memory);
    process.reclaim(memory);
    let idle = memory.allocated();
    for app in APPS.iter().filter(|app| !app.external()) {
        assert!(process.prepare(memory));
        process
            .start(kernel, *app, app.name)
            .expect("sample must load");
        let deadline = timer::ticks() + timer::HZ * 10;
        while process.active() {
            assert!(timer::ticks() < deadline, "sample timed out");
            process.slice(kernel, memory, |_| false);
            match process.state {
                State::Input(_) => process.answer("Ada"),
                State::Dialog => {
                    let dialog = process.dialog().unwrap();
                    log!("DIALOG {} | {}", dialog.title, dialog.message);
                    process.answer("");
                }
                State::Sleep(_) => arch::idle(),
                State::Message => process.event(lumen::compat::broker::window::Input::Close),
                _ => (),
            }
        }
        assert_eq!(process.state, State::Exited(0));
        let output = process.output().len();
        process.reclaim(memory);
        assert_eq!(memory.allocated(), idle);
        assert_eq!(process.backing_kib(), 0);
        assert_eq!(process.output().len(), output);
        log!("OUTPUT {} {}", app.name, process.output());
    }
    log!(
        "TEST process-reclaim=pass slot_bytes={}",
        core::mem::size_of::<Process>()
    );
    log!("TEST samples=pass");
}
