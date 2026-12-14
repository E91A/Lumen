use core::ffi::c_char;

macro_rules! unary{
    ($($name:ident),*)=>{$(
        #[no_mangle]
        pub extern "C" fn $name(x:f64)->f64{libm::$name(x)}
    )*};
}
macro_rules! binary{
    ($($name:ident),*)=>{$(
        #[no_mangle]
        pub extern "C" fn $name(x:f64,y:f64)->f64{libm::$name(x,y)}
    )*};
}
unary!(
    acos, acosh, asin, asinh, atan, atanh, cbrt, ceil, cos, cosh, exp, expm1, fabs, floor, log,
    log10, log1p, log2, round, sin, sinh, sqrt, tan, tanh, trunc
);
binary!(atan2, copysign, fmod, hypot, pow);

#[no_mangle]
pub extern "C" fn abs(x: i32) -> i32 {
    x.wrapping_abs()
}

#[no_mangle]
pub extern "C" fn fmodf(x: f32, y: f32) -> f32 {
    libm::fmodf(x, y)
}

#[no_mangle]
pub extern "C" fn scalbn(x: f64, n: i32) -> f64 {
    libm::scalbn(x, n)
}

#[no_mangle]
pub extern "C" fn lrint(x: f64) -> i32 {
    libm::rint(x) as i32
}

#[no_mangle]
pub unsafe extern "C" fn frexp(x: f64, exp: *mut i32) -> f64 {
    let (mantissa, exponent) = libm::frexp(x);

    unsafe {
        exp.write(exponent);
    }
    mantissa
}

#[no_mangle]
pub unsafe extern "C" fn modf(x: f64, whole: *mut f64) -> f64 {
    let (fraction, integer) = libm::modf(x);

    unsafe {
        whole.write(integer);
    }
    fraction
}

#[no_mangle]
pub unsafe extern "C" fn strtod(text: *const c_char, end: *mut *const c_char) -> f64 {
    let bytes = unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes();
    let mut pos = bytes.iter().take_while(|c| c.is_ascii_whitespace()).count();
    let start = pos;
    if matches!(bytes.get(pos), Some(b'+' | b'-')) {
        pos += 1;
    }
    while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
        pos += 1;
    }
    if bytes.get(pos) == Some(&b'.') {
        pos += 1;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        let mark = pos;
        pos += 1;
        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
            pos += 1;
        }
        let first = pos;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        if first == pos {
            pos = mark;
        }
    }
    let value = core::str::from_utf8(&bytes[start..pos])
        .ok()
        .and_then(|s| s.parse().ok());
    if !end.is_null() {
        unsafe {
            end.write(text.add(if value.is_some() { pos } else { 0 }));
        }
    }
    value.unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn _dclass(x: f64) -> i16 {
    use core::num::FpCategory::*;
    match x.classify() {
        Nan => 2,
        Infinite => 1,
        Zero => 0,
        Subnormal => -2,
        Normal => -1,
    }
}

#[no_mangle]
pub extern "C" fn _dsign(x: f64) -> i32 {
    i32::from(x.is_sign_negative()) << 15
}
