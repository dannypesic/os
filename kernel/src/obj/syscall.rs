use super::{FileSystem, Inode, InodeKind, DIR_NAME_LEN, RAMFS};
use crate::{
    klib::Handle,
    memory::{virtual_mem::Pagetable, PAGE_SIZE},
    process::Process,
};
use shared::{
    obj::{
        dir::{op as dir, Dir, EntryKind},
        text::{op as text, Text},
        Error, Object, Result, TYPE_LEN,
    },
    sys,
};
use Error::*;

const LIMIT: usize = 32;

pub struct Handles {
    slots: [Option<(usize, Inode)>; LIMIT],
    next: usize,
}

impl Handles {
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; LIMIT],
            next: 1,
        }
    }
    fn index(&self, id: usize) -> Result<usize> {
        self.slots
            .iter()
            .position(|slot| matches!(slot,Some((n,_)) if *n==id))
            .ok_or(InvalidHandle)
    }
    fn close(&mut self, fs: &mut impl FileSystem, i: usize) -> Result<()> {
        let (_, inode) = self.slots[i].as_mut().ok_or(InvalidHandle)?;
        fs.put_inode(inode).map_err(|_| Failed)?;
        self.slots[i] = None;
        Ok(())
    }
    pub fn close_all(&mut self) {
        let mut mount = RAMFS.get();
        let fs = mount.as_mut().unwrap();
        for i in 0..LIMIT {
            if self.slots[i].is_some() {
                self.close(fs, i).expect("invalid inode at exit");
            }
        }
    }
}

pub fn run() {
    let mut p = Process::current().get();
    let t = p.trapframe();
    let args = [t.a0, t.a1, t.a2, t.a3, t.a4, t.a5, t.a6, t.a7];
    let p = &mut *p;
    let result = dispatch(&mut p.objects, p.pagetable.as_mut().unwrap(), args);
    let t = p.trapframe();
    (t.a0, t.a1) = match result {
        Ok(value) => (0, value),
        Err(e) => (e as usize, 0),
    };
}

fn dispatch(
    handles: &mut Handles,
    pt: &mut Pagetable,
    [id, op, a, b, c, d, _, num]: [usize; 8],
) -> Result<usize> {
    let mut mount = RAMFS.get();
    let fs = mount.as_mut().ok_or(Failed)?;
    let mut name = [0; DIR_NAME_LEN];
    let (mut inode, type_ptr, major) = if num == sys::SYS_OBJ_OPEN {
        let mut path = [0; 256];
        let path = path.get_mut(..op).ok_or(Failed)?;
        pt.copy_in(path, id).map_err(|_| Failed)?;
        if !path.starts_with(b"/") {
            return Err(Failed);
        }
        let inode = fs.resolve(path).map_err(|e| {
            if e == "filesystem: path not found" {
                NotFound
            } else {
                Failed
            }
        })?;
        (inode, a, b)
    } else {
        let i = handles.index(id)?;
        if num == sys::SYS_OBJ_CLOSE {
            handles.close(fs, i)?;
            return Ok(0);
        }
        let (_, inode) = handles.slots[i].as_ref().unwrap();
        match fs.kind(inode).map_err(|_| Failed)? {
            InodeKind::File => return file(fs, pt, inode, op, a, b, c),
            InodeKind::External { .. } => return Err(UnsupportedType), // Future daemon dispatch.
            InodeKind::Directory => {}
        }
        if op == dir::READ {
            let mut cursor = a;
            let Some((entry, kind)) = fs.read_dir(inode, &mut cursor).map_err(|_| Failed)? else {
                return Ok(0);
            };
            let mut out = [0; DIR_NAME_LEN + 1];
            out[..DIR_NAME_LEN].copy_from_slice(&entry.name);
            out[DIR_NAME_LEN] = match kind {
                InodeKind::Directory => EntryKind::Dir,
                InodeKind::File => EntryKind::Text,
                InodeKind::External { .. } => EntryKind::External,
            } as u8;
            pt.copy_out(b, &out).map_err(|_| Failed)?;
            return Ok(cursor);
        }
        if !matches!(
            op,
            dir::OPEN | dir::CREATE_DIR | dir::CREATE_TEXT | dir::UNLINK
        ) {
            return Err(InvalidOperation);
        }
        let name = name.get_mut(..b).ok_or(Failed)?;
        pt.copy_in(name, a).map_err(|_| Failed)?;
        if op == dir::UNLINK {
            fs.unlink(inode, name).map_err(|_| Failed)?;
            return Ok(0);
        }
        if op == dir::OPEN {
            (
                fs.lookup(inode, name)
                    .map_err(|_| Failed)?
                    .ok_or(NotFound)?,
                c,
                d,
            )
        } else {
            let slot = handles
                .slots
                .iter()
                .position(Option::is_none)
                .ok_or(Failed)?;
            let next = handles.next.checked_add(1).ok_or(Failed)?;
            let kind = if op == dir::CREATE_DIR {
                InodeKind::Directory
            } else {
                InodeKind::File
            };
            let child = fs.create(inode, name, kind).map_err(|_| Failed)?;
            handles.slots[slot] = Some((handles.next, child));
            handles.next = next;
            return Ok(next - 1);
        }
    };
    let result = (|| {
        let (ty, abi) = match fs.kind(&inode).map_err(|_| Failed)? {
            InodeKind::File => (Text::TYPE_ID, Text::ABI_MAJOR),
            InodeKind::Directory => (Dir::TYPE_ID, Dir::ABI_MAJOR),
            InodeKind::External { .. } => return Err(UnsupportedType),
        };
        let mut requested = [0; TYPE_LEN];
        pt.copy_in(&mut requested, type_ptr).map_err(|_| Failed)?;
        if requested != ty.0 {
            return Err(InvalidCast);
        }
        if major as u64 != abi {
            return Err(InvalidAbi);
        }
        let slot = handles
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(Failed)?;
        let next = handles.next.checked_add(1).ok_or(Failed)?;
        Ok((slot, next))
    })();
    match result {
        Ok((slot, next)) => {
            handles.slots[slot] = Some((handles.next, inode));
            handles.next = next;
            Ok(next - 1)
        }
        Err(e) => {
            fs.put_inode(&mut inode).map_err(|_| Failed)?;
            Err(e)
        }
    }
}

fn file(
    fs: &mut impl FileSystem,
    pt: &mut Pagetable,
    inode: &Inode,
    op: usize,
    off: usize,
    ptr: usize,
    len: usize,
) -> Result<usize> {
    match op {
        text::LEN => fs.len(inode).map_err(|_| Failed),
        text::TRUNCATE => fs.truncate(inode, off).map(|_| 0).map_err(|_| Failed),
        text::READ | text::WRITE => {
            // SAFETY: a zeroed byte array is valid. Keep it off the kernel stack.
            let mut page =
                unsafe { Handle::<[u8; PAGE_SIZE]>::new_zeroed() }.map_err(|_| Failed)?;
            let buf = &mut page[..len.min(PAGE_SIZE)];
            if op == text::READ {
                let n = fs.read(inode, off, buf).map_err(|_| Failed)?;
                pt.copy_out(ptr, &buf[..n]).map_err(|_| Failed)?;
                Ok(n)
            } else {
                pt.copy_in(buf, ptr).map_err(|_| Failed)?;
                fs.write(inode, off, buf).map_err(|_| Failed)
            }
        }
        _ => Err(InvalidOperation),
    }
}
