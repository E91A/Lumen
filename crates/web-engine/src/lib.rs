#![cfg_attr(not(test), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]
extern crate alloc;

pub mod channel;
mod integrity;
mod layout;
#[cfg(not(test))]
mod math;
mod packed;
mod pictures;
mod pool;
#[cfg(not(test))]
mod runtime;
mod stylesheet;
mod vector;

#[cfg(not(test))]
#[derive(Default)]
struct State {
    images: pictures::Pictures,
    scene: layout::Stream,
}

#[cfg(not(test))]
extern "C" {
    fn browser_main(seed: usize, epoch_ms: u64, images: *mut core::ffi::c_void) -> !;
}

#[cfg(not(test))]
#[panic_handler]
fn abort(_: &core::panic::PanicInfo<'_>) -> ! {
    channel::fail(9)
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_start(pool: *mut u8, len: usize, seed: usize, epoch_ms: u64) -> ! {
    unsafe {
        runtime::init(pool, len);
        let mut state = State::default();
        browser_main(seed, epoch_ms, core::ptr::from_mut(&mut state).cast())
    }
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_valid_utf8(data: *const u8, len: usize) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(data, len) };
    i32::from(core::str::from_utf8(bytes).is_ok())
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_render(state: *mut State, text: *const u8, len: usize, batch: i32) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(text, len) };

    let state = unsafe { &mut *state };
    if batch != 0 {
        return match state.scene.append(bytes) {
            Some(true) => 1,
            Some(false) => -1,
            None => 0,
        };
    }
    i32::from(
        state
            .scene
            .present(bytes, &state.images, channel::present)
            .unwrap_or(false),
    )
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_bounds(state: *const State, id: u32, dst: *mut i32, capacity: u32) -> u32 {
    let scene = unsafe { &(*state).scene };
    let Some(data) = u16::try_from(id).ok().and_then(|id| scene.metrics(id)) else {
        return 0;
    };
    if data.len() > capacity as usize {
        return 0;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
    }
    data.len() as u32
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_image_room(state: *mut State, batch: u32) -> u32 {
    let cache = unsafe { &mut (*state).images };
    cache.image_room(batch as usize) as u32
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_canvas(
    state: *mut State,
    slot: u32,
    width: u32,
    height: u32,
    data: *const u8,
    len: usize,
) -> u32 {
    let cache = unsafe { &mut (*state).images };
    let rgba = unsafe { core::slice::from_raw_parts(data, len) };
    cache
        .canvas(slot, width as usize, height as usize, rgba)
        .unwrap_or(0)
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_decode(
    state: *mut State,
    text: *const u8,
    len: usize,
    encoding: i32,
    count: u32,
    edge: u32,
) -> u32 {
    let cache = unsafe { &mut (*state).images };
    let encoded = unsafe { core::slice::from_raw_parts(text, len) };
    match encoding {
        0 => cache.insert(encoded, count as usize),
        1 => cache.vector(encoded, count as usize),
        2 if edge != 0 => cache.thumbnail(encoded, edge as usize),
        2 => cache.binary(encoded, count as usize),
        _ => None,
    }
    .unwrap_or(0)
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_css(
    text: *const u8,
    len: usize,
    keys: *const u8,
    key_len: usize,
    output: *mut u8,
) -> usize {
    let Ok(sheet) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(text, len) }) else {
        return usize::MAX;
    };
    let Ok(keys) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(keys, key_len) })
    else {
        return usize::MAX;
    };
    let Some(result) = stylesheet::filter(sheet, keys) else {
        return usize::MAX;
    };
    if result.len() > len {
        return usize::MAX;
    }

    unsafe {
        core::ptr::copy_nonoverlapping(result.as_ptr(), output, result.len());
    }
    result.len()
}

#[cfg(not(test))]
fn stylesheet_body(bytes: &[u8]) -> Option<&[u8]> {
    let end = bytes.iter().take(17).position(|&b| b == b'\n')?;
    let id = bytes[..end].strip_prefix(b"SHEET\t")?;
    if id.is_empty() || !id.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(&bytes[end + 1..])
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_module_digests(
    input: *const u8,
    size: usize,
    output: *mut u8,
    cap: usize,
) -> i32 {
    if input.is_null() || output.is_null() || cap != integrity::DIGEST_BYTES || size > 512 * 1024 {
        return 0;
    }
    let data = unsafe { core::slice::from_raw_parts(input, size) };
    let result = integrity::module_digests(data);
    unsafe { core::ptr::copy_nonoverlapping(result.as_ptr(), output, result.len()) };
    1
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_integrity(
    input: *const u8,
    size: usize,
    metadata: *const u8,
    len: usize,
    format: i32,
) -> i32 {
    if input.is_null() || metadata.is_null() || len > 4096 || size > packed::SCRIPT_LIMIT {
        return 0;
    }
    let bytes = unsafe { core::slice::from_raw_parts(input, size) };
    let meta = unsafe { core::slice::from_raw_parts(metadata, len) };
    let Ok(meta) = core::str::from_utf8(meta) else {
        return 0;
    };
    let verified = match format {
        0 => integrity::verify(bytes, false, meta),
        1 => stylesheet_body(bytes).is_some_and(|body| integrity::verify(body, true, meta)),
        2 => integrity::verify_module(bytes, meta),
        _ => false,
    };
    i32::from(verified)
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_packed_css(
    input: *const u8,
    len: usize,
    names: *const u8,
    name_len: usize,
    out: *mut u8,
    cap: usize,
    limited: *mut u8,
) -> usize {
    let bytes = unsafe { core::slice::from_raw_parts(input, len) };
    let keys = unsafe { core::slice::from_raw_parts(names, name_len) };
    let Some(body) = stylesheet_body(bytes) else {
        return usize::MAX;
    };
    let Some((result, truncated)) = core::str::from_utf8(keys)
        .ok()
        .and_then(|keys| packed::sheet(body, keys, cap))
        .filter(|(s, _)| s.len() <= cap)
    else {
        return usize::MAX;
    };

    unsafe {
        *limited = u8::from(truncated);
        core::ptr::copy_nonoverlapping(result.as_ptr(), out, result.len());
    }
    result.len()
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_packed_script(
    input: *const u8,
    len: usize,
    out: *mut u8,
    cap: usize,
) -> usize {
    let source = unsafe { core::slice::from_raw_parts(input, len) };
    let output = unsafe { core::slice::from_raw_parts_mut(out, cap) };
    packed::script(source, output).unwrap_or(0)
}

#[cfg(not(test))]
#[no_mangle]
unsafe extern "C" fn web_script_slice(
    input: *const u8,
    len: usize,
    offset: usize,
    output: *mut u8,
    size: usize,
) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(input, len) };
    let destination = unsafe { core::slice::from_raw_parts_mut(output, size) };
    i32::from(packed::script_slice(bytes, offset, destination).is_some())
}
