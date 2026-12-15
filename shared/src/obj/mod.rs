use core::marker::PhantomData;

pub mod daemon;
pub mod dir;
pub mod text;

pub const TYPE_LEN: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct TypeIdBuf(pub [u8; TYPE_LEN]);

impl TypeIdBuf {
    pub const fn from_byte_string(bytes: &'static [u8]) -> TypeIdBuf {
        assert!(
            !bytes.is_empty() && bytes.len() <= TYPE_LEN,
            concat!(
                "obj: registry: name exceeds ",
                stringify!(TYPE_LEN),
                " bytes"
            )
        );

        let mut out = [0u8; TYPE_LEN];
        let mut i = 0;

        while i < bytes.len() {
            assert!(bytes[i] != 0);
            out[i] = bytes[i];
            i += 1;
        }

        TypeIdBuf(out)
    }
}

pub trait Object {
    /// Name as a null-padded byte string.
    const TYPE_ID: TypeIdBuf;
    const ABI_MAJOR: u64;
}

type RawHandle = u64;

#[repr(transparent)]
pub struct Handle<T: Object> {
    raw: RawHandle,
    _marker: PhantomData<fn() -> T>,
}

use crate::sys::{SYS_OBJ_CALL, SYS_OBJ_CLOSE, SYS_OBJ_OPEN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Error {
    Failed = 1,
    NotFound = 2,
    InvalidCast = 3,
    InvalidAbi = 4,
    UnsupportedType = 5,
    InvalidHandle = 6,
    InvalidOperation = 7,
}

pub type Result<T> = core::result::Result<T, Error>;

// RV64 returns status in a0 and the result in a1.
unsafe fn request(num: usize, a: usize, b: usize, args: [usize; 5]) -> Result<usize> {
    let status: usize;
    let value: usize;
    core::arch::asm!("ecall",
        inlateout("a0") a => status, inlateout("a1") b => value,
        in("a2") args[0], in("a3") args[1], in("a4") args[2],
        in("a5") args[3], in("a6") args[4], in("a7") num);
    if status == 0 {
        Ok(value)
    } else {
        Err(Error::decode(status))
    }
}

impl Error {
    pub fn decode(code: usize) -> Self {
        use Error::*;
        match code {
            2 => NotFound,
            3 => InvalidCast,
            4 => InvalidAbi,
            5 => UnsupportedType,
            6 => InvalidHandle,
            7 => InvalidOperation,
            _ => Failed,
        }
    }
}

impl<T: Object> Handle<T> {
    fn new(raw: usize) -> Self {
        Self {
            raw: raw as u64,
            _marker: PhantomData,
        }
    }

    unsafe fn builtin(&self, op: usize, args: [usize; 5]) -> Result<usize> {
        request(SYS_OBJ_CALL, self.raw as usize, op, args)
    }
}

impl<T: Object> Drop for Handle<T> {
    fn drop(&mut self) {
        unsafe {
            let _ = request(SYS_OBJ_CLOSE, self.raw as usize, 0, [0; 5]);
        }
    }
}

pub fn open<T: Object>(path: &str) -> Result<Handle<T>> {
    unsafe {
        request(
            SYS_OBJ_OPEN,
            path.as_ptr() as usize,
            path.len(),
            [
                T::TYPE_ID.0.as_ptr() as usize,
                T::ABI_MAJOR as usize,
                0,
                0,
                0,
            ],
        )
        .map(Handle::new)
    }
}
