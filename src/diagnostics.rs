use crate::{
    arch::{self, paging::KernelMap, timer},
    log,
    process::{Process, State, APPS},
};

pub fn run(process: &mut Process, kernel: &KernelMap, memory: &mut crate::hal::arena::Arena) {
    process.check_permissions(kernel, memory);
    for app in APPS.iter().filter(|app| !app.external()) {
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
                    let dialog = process.services.dialog.as_ref().unwrap();
                    log!("DIALOG {} | {}", dialog.title, dialog.message);
                    process.answer("");
                }
                State::Sleep(_) => arch::idle(),
                State::Message => process.event(lumen::compat::broker::window::Input::Close),
                _ => (),
            }
        }
        log!("OUTPUT {} {}", app.name, process.services.output.as_str());
        assert_eq!(process.state, State::Exited(0));
    }
    log!("TEST samples=pass");
}
