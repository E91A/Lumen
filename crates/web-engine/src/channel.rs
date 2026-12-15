#[cfg(not(test))]
fn call(operation: u64, address: u64, length: u64, extra: u64) -> u64 {
    let result: u64;

    unsafe {
        core::arch::asm!("int 0x80",inlateout("rax") operation=>result,
            in("rcx") address,in("rdx") length,in("r8") extra,options(nostack));
    }
    result
}

#[cfg(not(test))]
pub fn fail(code: u64) -> ! {
    call(0, code, 0, 0);

    unsafe {
        core::arch::asm!("ud2", options(noreturn));
    }
}

#[cfg(not(test))]
#[no_mangle]
extern "C" fn web_receive(destination: *mut u8, limit: usize) -> usize {
    call(1, destination as u64, limit as u64, 0) as usize
}

#[cfg(not(test))]
pub fn present(data: &[u8]) -> bool {
    call(2, data.as_ptr() as u64, data.len() as u64, 0) == 1
}

#[cfg(not(test))]
#[no_mangle]
extern "C" fn web_milliseconds() -> u64 {
    call(3, 0, 0, 0)
}

#[cfg(not(test))]
#[no_mangle]
extern "C" fn web_schedule(delay: u32) {
    call(4, u64::from(delay), 0, 0);
}

#[cfg(not(test))]
#[no_mangle]
extern "C" fn web_resource(data: *const u8, len: usize, id: u32) -> i32 {
    call(5, data as u64, len as u64, u64::from(id)) as i32
}

#[cfg(not(test))]
#[no_mangle]
extern "C" fn web_stop(reason: u32) -> ! {
    fail(u64::from(reason))
}

#[cfg(not(test))]
pub fn grow(minimum: usize) -> usize {
    call(6, minimum as u64, 0, 0) as usize
}

#[cfg(not(test))]
pub fn trim(retained: usize) -> bool {
    call(7, retained as u64, 0, 0) == retained as u64
}

#[cfg(not(test))]
#[no_mangle]
extern "C" fn web_heap_limit() -> usize {
    call(6, 0, 0, 0) as usize
}
