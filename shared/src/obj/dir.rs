use super::{text::Text, Error, Handle, Object, Result, TypeIdBuf};

pub struct Dir;
impl Object for Dir {
    const TYPE_ID: TypeIdBuf = TypeIdBuf::from_byte_string(b"sys_dirfile");
    const ABI_MAJOR: u64 = 0;
}

pub mod op {
    pub const READ: usize = 0;
    pub const OPEN: usize = 1;
    pub const CREATE_TEXT: usize = 2;
    pub const CREATE_DIR: usize = 3;
    pub const UNLINK: usize = 4;
}

pub const NAME_LEN: usize = 56;
#[derive(Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EntryKind {
    Text = 1,
    Dir = 2,
    External = 3,
}

pub struct Entry {
    name: [u8; NAME_LEN],
    pub kind: EntryKind,
}

impl Entry {
    pub fn name(&self) -> &[u8] {
        &self.name[..self.name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN)]
    }
}

impl Handle<Dir> {
    /// Start with cursor zero. The kernel returns a padded name and one kind byte.
    pub fn read(&self, cursor: &mut usize) -> Result<Option<Entry>> {
        let mut buf = [0; NAME_LEN + 1];
        let next =
            unsafe { self.builtin(op::READ, [*cursor, buf.as_mut_ptr() as usize, 0, 0, 0])? };
        if next == 0 {
            return Ok(None);
        }
        let kind = match buf[NAME_LEN] {
            1 => EntryKind::Text,
            2 => EntryKind::Dir,
            3 => EntryKind::External,
            _ => return Err(Error::Failed),
        };
        *cursor = next;
        Ok(Some(Entry {
            name: buf[..NAME_LEN].try_into().unwrap(),
            kind,
        }))
    }

    /// Looks up one component relative to this directory.
    pub fn open<T: Object>(&self, name: &str) -> Result<Handle<T>> {
        unsafe {
            self.builtin(
                op::OPEN,
                [
                    name.as_ptr() as usize,
                    name.len(),
                    T::TYPE_ID.0.as_ptr() as usize,
                    T::ABI_MAJOR as usize,
                    0,
                ],
            )
            .map(Handle::new)
        }
    }

    fn named(&self, op: usize, name: &str) -> Result<usize> {
        unsafe { self.builtin(op, [name.as_ptr() as usize, name.len(), 0, 0, 0]) }
    }
    pub fn create_text(&self, name: &str) -> Result<Handle<Text>> {
        self.named(op::CREATE_TEXT, name).map(Handle::new)
    }
    pub fn create_dir(&self, name: &str) -> Result<Handle<Dir>> {
        self.named(op::CREATE_DIR, name).map(Handle::new)
    }
    pub fn unlink(&self, name: &str) -> Result<()> {
        self.named(op::UNLINK, name).map(|_| ())
    }
}
