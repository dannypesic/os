//! Synchronous external objects. Only scalar words cross the register ABI.
//! Payloads are copied by the kernel and never contain transport pointers.
use super::{request, Error, Handle, Object, Result};
use crate::sys::*;
use core::sync::atomic::{AtomicBool, Ordering};

pub const MAX_BYTES: usize = 4096;
pub const OPEN: usize = 0;
pub const CALL: usize = 1;
pub const CLOSE: usize = 2;

#[derive(Default, Clone, Copy)]
#[repr(C)]
pub struct Header {
    /// Zero denotes a one-way close notification during process exit.
    pub id: usize,
    pub kind: usize,
    pub object: usize,
    pub caller: usize,
    pub session: usize,
    pub op: usize,
    pub args: [usize; 5],
    pub input_len: usize,
    pub capacity: usize,
}

impl<T: Object> Handle<T> {
    pub fn call(&self, op: usize, args: [usize; 5]) -> Result<usize> {
        // Built-ins interpret some words as pointers. Only external handles
        // accept arbitrary scalar arguments through this safe API.
        if T::TYPE_ID == super::dir::Dir::TYPE_ID || T::TYPE_ID == super::text::Text::TYPE_ID {
            return Err(Error::InvalidOperation);
        }
        unsafe { request(SYS_OBJ_CALL, self.raw as usize, op, args) }
    }

    /// External handles only. The interface defines the meaning of the return word.
    pub fn call_buffered(
        &self,
        op: usize,
        args: [usize; 5],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<usize> {
        unsafe {
            request(
                SYS_OBJ_CALL_BUFFERED,
                self.raw as usize,
                op,
                [
                    args.as_ptr() as usize,
                    input.as_ptr() as usize,
                    input.len(),
                    output.as_mut_ptr() as usize,
                    output.len(),
                ],
            )
        }
    }
}

pub fn register<T: Object>(path: &str) -> Result<()> {
    unsafe {
        request(
            SYS_DAEMON_REGISTER,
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
        .map(|_| ())
    }
}

pub struct Request<'a> {
    pub header: Header,
    pub input: &'a [u8],
    output: &'a mut [u8],
    written: usize,
}

impl Request<'_> {
    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let end = self.written.checked_add(bytes.len()).ok_or(Error::Failed)?;
        self.output
            .get_mut(self.written..end)
            .ok_or(Error::Failed)?
            .copy_from_slice(bytes);
        self.written = end;
        Ok(())
    }
}

pub fn serve(mut handle: impl FnMut(&mut Request<'_>) -> Result<usize>) -> Result<()> {
    // User stacks are one page. Claim process-local storage once for the receive loop.
    static TAKEN: AtomicBool = AtomicBool::new(false);
    static mut BUFFERS: [[u8; MAX_BYTES]; 2] = [[0; MAX_BYTES]; 2];
    if TAKEN.swap(true, Ordering::Relaxed) {
        return Err(Error::Failed);
    }
    // SAFETY: TAKEN grants exclusive access for the process lifetime.
    let [input, output] = unsafe { &mut *(&raw mut BUFFERS) };
    loop {
        let mut header = Header::default();
        unsafe {
            request(
                SYS_DAEMON_RECEIVE,
                &raw mut header as usize,
                input.as_mut_ptr() as usize,
                [input.len(), 0, 0, 0, 0],
            )?;
        }
        let mut req = Request {
            header,
            input: &input[..header.input_len],
            output: &mut output[..header.capacity],
            written: 0,
        };
        let (status, value, len) = match handle(&mut req) {
            Ok(value) => (0, value, req.written),
            Err(e) => (e as usize, 0, 0),
        };
        if header.id == 0 {
            continue;
        }
        unsafe {
            request(
                SYS_DAEMON_REPLY,
                header.id,
                status,
                [value, output.as_ptr() as usize, len, 0, 0],
            )?;
        }
    }
}

/// Register a path and dispatch open, close and interface-specific call handlers.
#[macro_export]
macro_rules! daemon {
    ($ty:ty, $path:expr, |$req:ident| {
        open => $open:block
        close => $close:block
        $($op:pat => $body:block)*
    }) => {
        $crate::main! {
            use $crate::obj::daemon as ipc;
            ipc::register::<$ty>($path).expect("daemon registration");
            ipc::serve(|$req| match $req.header.kind {
                ipc::OPEN => $open,
                ipc::CLOSE => $close,
                ipc::CALL => match $req.header.op {
                    $($op => $body,)*
                    _ => Err($crate::obj::Error::InvalidOperation),
                },
                _ => Err($crate::obj::Error::InvalidOperation),
            }).expect("daemon loop");
        }
    };
}
