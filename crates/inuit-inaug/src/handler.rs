//! Host-only calls into `inaug/input/handler.in`. Keep the table and bound
//! rows unchanged between bind and activate. Only bind borrows the event text.
pub struct HandlerApi {
    pub begin: extern "C" fn(&mut [usize; 4]) -> isize,
    pub bind: unsafe extern "C" fn(&mut [usize; 4], &[usize; 4], *mut [usize; 2], usize) -> isize,
    pub activate: unsafe extern "C" fn(&mut [usize; 4], *const [usize; 2], usize, isize, &mut [usize; 3]) -> isize,
    pub take: extern "C" fn(&mut [usize; 4], &[usize; 3]) -> isize,
}

#[cfg(inauguration_handler)]
pub fn handler() -> Option<&'static HandlerApi> {
    unsafe extern "C" {
        #[link_name = "inuit-handler-begin"]
        safe fn begin(state: &mut [usize; 4]) -> isize;
        #[link_name = "inuit-handler-bind"]
        fn bind(state: &mut [usize; 4], table: &[usize; 4], events: *mut [usize; 2], count: usize) -> isize;
        #[link_name = "inuit-handler-activate"]
        fn activate(state: &mut [usize; 4], rows: *const [usize; 2], count: usize, hit: isize, ticket: &mut [usize; 3]) -> isize;
        #[link_name = "inuit-handler-take"]
        safe fn take(state: &mut [usize; 4], ticket: &[usize; 3]) -> isize;
    }
    Some(&HandlerApi { begin, bind, activate, take })
}

#[cfg(not(inauguration_handler))]
pub fn handler() -> Option<&'static HandlerApi> { None }
