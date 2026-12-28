//! Conventions shared by every module's C ABI.

use std::{
    ffi::{CStr, CString, c_char},
    panic::{UnwindSafe, catch_unwind},
    ptr, slice,
};

pub type Result<T> = std::result::Result<T, String>;

// Keep allocation and deallocation in Rust, including error strings. Replacing
// interior NULs preserves the complete diagnostic in a valid C string.
fn error_string(message: String) -> *mut c_char {
    CString::new(message.replace('\0', "\\0"))
        .expect("interior NULs were replaced")
        .into_raw()
}

/// Runs `body`, reporting errors and panics as a status and an owned message.
pub unsafe fn boundary(
    error: *mut *mut c_char,
    body: impl FnOnce() -> Result<()> + UnwindSafe,
) -> i32 {
    if !error.is_null() {
        unsafe { *error = ptr::null_mut() };
    }
    let result = catch_unwind(body).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown Rust panic");
        Err(format!("panicked: {message}"))
    });
    match result {
        Ok(()) => 0,
        Err(message) => {
            if !error.is_null() {
                unsafe { *error = error_string(message) };
            }
            1
        }
    }
}

pub unsafe fn free_error(error: *mut c_char) {
    if !error.is_null() {
        drop(unsafe { CString::from_raw(error) });
    }
}

pub unsafe fn buffer<'a, T>(data: *const T, len: usize) -> Result<&'a [T]> {
    if len == 0 {
        return Ok(&[]);
    }
    if data.is_null() || len > isize::MAX as usize / size_of::<T>() {
        return Err("invalid buffer".into());
    }
    Ok(unsafe { slice::from_raw_parts(data, len) })
}

pub unsafe fn string<'a>(value: *const c_char) -> Result<&'a str> {
    if value.is_null() {
        return Err("required string is NULL".into());
    }
    unsafe { CStr::from_ptr(value) }
        .to_str()
        .map_err(|e| format!("invalid UTF-8 string: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panics_do_not_cross_the_boundary() {
        let mut error = ptr::null_mut();
        unsafe {
            assert_eq!(boundary(&mut error, || panic!("test panic")), 1);
            assert!(
                CStr::from_ptr(error)
                    .to_str()
                    .unwrap()
                    .contains("test panic")
            );
            free_error(error);
        }
    }
}
