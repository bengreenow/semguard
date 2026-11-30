//! A module declared in a macro call.

pub fn orders_written_elsewhere() -> u32 {
    unsafe { crate::ORDERS }
}
