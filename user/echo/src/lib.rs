#![no_std]
use shared::obj::{Object, TypeIdBuf};

pub struct Echo;
impl Object for Echo {
    const TYPE_ID: TypeIdBuf = TypeIdBuf::from_byte_string(b"test_echo");
    const ABI_MAJOR: u64 = 0;
}
pub const PATH: &str = "/echo";
pub const SUM: usize = 0;
pub const ECHO: usize = 1;
pub const STOP: usize = 2;
