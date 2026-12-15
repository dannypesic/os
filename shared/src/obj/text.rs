use super::{Handle, Object, Result, TypeIdBuf};

pub struct Text;

impl Object for Text {
    const TYPE_ID: TypeIdBuf = TypeIdBuf::from_byte_string(b"sys_textfile");
    const ABI_MAJOR: u64 = 0;
}

pub mod op {
    pub const READ: usize = 0;
    pub const WRITE: usize = 1;
    pub const LEN: usize = 2;
    pub const TRUNCATE: usize = 3;
}

impl Handle<Text> {
    /// Reads at most one page. Zero bytes indicates EOF or an empty buffer.
    pub fn read(&self, off: usize, buf: &mut [u8]) -> Result<usize> {
        unsafe { self.builtin(op::READ, [off, buf.as_mut_ptr() as usize, buf.len(), 0, 0]) }
    }
    /// May return a short write. Advance by the returned byte count.
    pub fn write(&self, off: usize, buf: &[u8]) -> Result<usize> {
        unsafe { self.builtin(op::WRITE, [off, buf.as_ptr() as usize, buf.len(), 0, 0]) }
    }
    pub fn len(&self) -> Result<usize> {
        unsafe { self.builtin(op::LEN, [0; 5]) }
    }
    pub fn truncate(&self, len: usize) -> Result<()> {
        unsafe { self.builtin(op::TRUNCATE, [len, 0, 0, 0, 0]).map(|_| ()) }
    }
}
