use crate::klib::{FromBytes, KResult};
use crate::process::spinlock::SpinCell;

use self::ramfs::Ramfs;

pub mod packet;
pub mod ramfs;
pub mod syscall;

/// The boot filesystem. Initialized by hart 0 before the scheduler starts.
pub static RAMFS: SpinCell<Option<Ramfs>> = SpinCell::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InodeKind {
    File,
    Directory,
    External { type_id: usize },
}

pub const DIR_NAME_LEN: usize = shared::obj::dir::NAME_LEN;

/// A directory slot. An inode number of zero marks an unused slot.
#[derive(Clone)]
#[repr(C)]
pub struct DirEntry {
    name: [u8; DIR_NAME_LEN],
    pub inum: usize,
}

// Byte arrays and usize accept every initialized bit pattern.
unsafe impl FromBytes for DirEntry {}

impl DirEntry {
    pub fn name(&self) -> &[u8] {
        let len = self
            .name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(DIR_NAME_LEN);
        &self.name[..len]
    }
}

fn check_name(name: &[u8]) -> KResult<()> {
    if name.is_empty()
        || name.len() > DIR_NAME_LEN
        || name.contains(&0)
        || name.contains(&b'/')
        || name == b"."
        || name == b".."
    {
        return Err("filesystem: invalid name");
    }
    Ok(())
}

/// One live reference to an inode. Release it explicitly with `put_inode`.
#[must_use = "inode references must be released with FileSystem::put_inode"]
pub struct Inode {
    inum: usize,
    fs_id: usize,
}

pub trait FileSystem {
    fn kind(&self, inode: &Inode) -> KResult<InodeKind>;

    /// Gets a new reference to the root inode.
    fn root(&mut self) -> KResult<Inode>;

    /// Gets another reference to the same inode.
    fn dup_inode(&mut self, inode: &Inode) -> KResult<Inode>;

    /// Releases a reference and invalidates it on success. On error, the
    /// reference remains live so the caller can retry. The last reference
    /// reclaims the inode's blocks if `free_inode` has marked it for deletion.
    fn put_inode(&mut self, inode: &mut Inode) -> KResult<()>;

    /// Reads an ordinary file, returning the number
    /// of bytes successfully read.
    fn read(&self, inode: &Inode, offset: usize, buf: &mut [u8]) -> KResult<usize>;

    /// Writes to an ordinary file, returning the number
    /// of bytes successfully written.
    fn write(&mut self, inode: &Inode, offset: usize, buf: &[u8]) -> KResult<usize>;

    fn len(&self, inode: &Inode) -> KResult<usize>;
    fn truncate(&mut self, inode: &Inode, len: usize) -> KResult<()>;

    /// Allocates an empty inode and returns its first reference.
    fn alloc_inode(&mut self, kind: InodeKind) -> KResult<Inode>;

    /// Marks an inode for deletion after the last `put_inode`. Existing
    /// references remain usable. The caller must first remove all directory
    /// links. Root and non-empty directories cannot be freed.
    fn free_inode(&mut self, inode: &Inode) -> KResult<()>;

    /// Looks up one name and returns a new inode reference, if found.
    fn lookup(&mut self, dir: &Inode, name: &[u8]) -> KResult<Option<Inode>>;

    /// Creates a named inode and returns its first reference. No hard links.
    fn create(&mut self, dir: &Inode, name: &[u8], kind: InodeKind) -> KResult<Inode>;

    /// Removes a name. Open references remain usable until their last put.
    fn unlink(&mut self, dir: &Inode, name: &[u8]) -> KResult<()>;

    /// Lists the next occupied slot and its inode kind. Start cursor at zero; it advances in bytes.
    /// Entries describe names and do not acquire inode references.
    fn read_dir(&self, dir: &Inode, cursor: &mut usize) -> KResult<Option<(DirEntry, InodeKind)>>;

    /// Resolves an absolute byte-string path. Repeated slashes are accepted;
    /// a trailing slash requires a directory. Dot components are unsupported.
    fn resolve(&mut self, path: &[u8]) -> KResult<Inode> {
        if path.first() != Some(&b'/') {
            return Err("filesystem: expected an absolute path");
        }
        let mut inode = self.root()?;
        let result = (|| {
            for name in path.split(|&b| b == b'/').filter(|name| !name.is_empty()) {
                let mut next = self
                    .lookup(&inode, name)?
                    .ok_or("filesystem: path not found")?;
                if let Err(err) = self.put_inode(&mut inode) {
                    self.put_inode(&mut next)?;
                    return Err(err);
                }
                inode = next;
            }
            if path.last() == Some(&b'/') && self.kind(&inode)? != InodeKind::Directory {
                return Err("filesystem: trailing slash on non-directory");
            }
            Ok(())
        })();
        if let Err(err) = result {
            self.put_inode(&mut inode)?;
            return Err(err);
        }
        Ok(inode)
    }

    /// Returns a counted parent reference and the final name for create/unlink.
    /// The path must be absolute and must not end in a slash.
    fn resolve_parent<'a>(&mut self, path: &'a [u8]) -> KResult<(Inode, &'a [u8])> {
        if path.first() != Some(&b'/') {
            return Err("filesystem: expected an absolute path");
        }
        let split = path.iter().rposition(|&b| b == b'/').unwrap();
        let name = &path[split + 1..];
        check_name(name)?;
        let mut parent = self.resolve(&path[..split + 1])?;
        match self.kind(&parent) {
            Ok(InodeKind::Directory) => Ok((parent, name)),
            result => {
                self.put_inode(&mut parent)?;
                Err(result
                    .err()
                    .unwrap_or("filesystem: parent is not a directory"))
            }
        }
    }
}
