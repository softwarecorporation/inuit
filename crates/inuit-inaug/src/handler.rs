//! Host-only calls into `inaug/input/handler.in`. Keep the table and bound
//! rows unchanged between bind and activate. Only bind borrows the event text.
pub struct HandlerApi {
    pub begin: extern "C" fn(&mut [usize; 4]) -> isize,
    pub bind: unsafe extern "C" fn(&mut [usize; 4], &[usize; 4], *mut [usize; 2], usize) -> isize,
    pub activate: unsafe extern "C" fn(&mut [usize; 4], *const [usize; 2], usize, isize, &mut [usize; 3]) -> isize,
    pub take: extern "C" fn(&mut [usize; 4], &[usize; 3]) -> isize,
}

/// Bind declarations in any order, keeping the caller's row offsets.
pub fn handler() -> Option<&'static HandlerApi> { handler_api(false) }

/// Both tables must be sorted by name byte length, then by unsigned bytes.
pub fn sorted_handler() -> Option<&'static HandlerApi> { handler_api(true) }

#[cfg(inauguration_handler)]
fn handler_api(sorted: bool) -> Option<&'static HandlerApi> {
    unsafe extern "C" {
        #[link_name = "inuit-handler-begin"]
        safe fn begin(state: &mut [usize; 4]) -> isize;
        #[link_name = "inuit-handler-bind"]
        fn bind(state: &mut [usize; 4], table: &[usize; 4], events: *mut [usize; 2], count: usize) -> isize;
        #[link_name = "inuit-handler-bind-sorted"]
        fn bind_sorted(state: &mut [usize; 4], table: &[usize; 4], events: *mut [usize; 2], count: usize) -> isize;
        #[link_name = "inuit-handler-activate"]
        fn activate(state: &mut [usize; 4], rows: *const [usize; 2], count: usize, hit: isize, ticket: &mut [usize; 3]) -> isize;
        #[link_name = "inuit-handler-take"]
        safe fn take(state: &mut [usize; 4], ticket: &[usize; 3]) -> isize;
    }
    if sorted {
        Some(&HandlerApi { begin, bind: bind_sorted, activate, take })
    } else {
        Some(&HandlerApi { begin, bind, activate, take })
    }
}

#[cfg(not(inauguration_handler))]
fn handler_api(_: bool) -> Option<&'static HandlerApi> { None }
