//! Small C ABI for the npm host. Buffers cross by ownership; no JS parser
//! or formatter stands in for the Rust language implementation.

use std::cell::RefCell;

thread_local! { static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) }; }

#[unsafe(no_mangle)]
pub extern "C" fn desen_cli_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0_u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr,len` are an unconsumed allocation from `desen_cli_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn desen_cli_execute(ptr: *mut u8, len: usize) -> usize {
    // SAFETY: the host transfers the live, uniquely owned allocation.
    let input = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    let output = crate::files::execute(&input);
    let len = output.len();
    OUTPUT.with(|slot| *slot.borrow_mut() = output);
    len
}

#[unsafe(no_mangle)]
pub extern "C" fn desen_cli_output_ptr() -> *const u8 {
    OUTPUT.with(|slot| slot.borrow().as_ptr())
}
