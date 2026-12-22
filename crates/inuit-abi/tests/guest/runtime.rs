#![no_std]

#[path = "../../../inuit-inaug/utf8.rs"]
mod utf8;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
