use core::cell::UnsafeCell;
use core::ptr::copy_nonoverlapping;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::{
    klib::{AlignedBuffer, FromBytes, Handle, KResult},
    obj::{check_name, DirEntry, FileSystem, Inode, InodeKind, DIR_NAME_LEN, RAMFS},
};

struct BootDisk {
    data: UnsafeCell<[u8; Ramfs::DISK_SIZE]>,
    taken: AtomicBool,
}

// SAFETY: init claims the disk atomically before creating its sole mutable
// reference. The claim is never reset, even if formatting fails or RAMFS is
// later removed. Subsequent disk access goes through the owning Ramfs.
unsafe impl Sync for BootDisk {}

static BOOT_DISK: BootDisk = BootDisk {
    data: UnsafeCell::new([0; Ramfs::DISK_SIZE]),
    taken: AtomicBool::new(false),
};

/// Formats and mounts the boot disk with an empty root directory.
/// Call once after memory initialization and before starting the scheduler.
#[inline(never)] // I don't like overflows :(
pub fn init() -> KResult<()> {
    let mut mounted = RAMFS.get();
    if mounted.is_some() {
        return Err("ramfs: already initialized");
    }
    if BOOT_DISK.taken.swap(true, Ordering::Relaxed) {
        return Err("ramfs: boot disk already claimed");
    }
    // SAFETY: the successful claim above grants exclusive access for the
    // lifetime of this static buffer. No later call can create another borrow.
    let backing = unsafe { &mut *BOOT_DISK.data.get() };
    match Ramfs::format(backing) {
        Ok(fs) => *mounted = Some(fs),
        Err(err) => return Err(err),
    }
    Ok(())
}

#[repr(C)]
struct RamfsPage {
    data: AlignedBuffer<{ Ramfs::BLOCK_SIZE }>,
}

impl RamfsPage {
    fn new() -> KResult<Handle<RamfsPage>> {
        // SAFETY: RamfsPage contains only bytes, so being zeroed is valid.
        unsafe { Handle::<RamfsPage>::new_zeroed() }
    }
}

#[derive(Clone)]
#[repr(C)]
struct RamfsInode {
    inum: usize,
    eof: usize,
    dbp: usize,
    kind_tag: usize,
    external_type: usize,
    links: usize,
}

// All fields are usize, so every initialized bit pattern is valid.
unsafe impl FromBytes for RamfsInode {}

impl RamfsInode {
    fn new(inum: usize, kind: InodeKind) -> RamfsInode {
        let (kind_tag, external_type) = match kind {
            InodeKind::File => (1, 0),
            InodeKind::Directory => (2, 0),
            InodeKind::External { type_id } => (3, type_id),
        };
        RamfsInode {
            inum,
            eof: 0,
            dbp: 0,
            kind_tag,
            external_type,
            links: 0,
        }
    }

    fn kind(&self) -> KResult<InodeKind> {
        match (self.kind_tag, self.external_type) {
            (1, 0) => Ok(InodeKind::File),
            (2, 0) => Ok(InodeKind::Directory),
            (3, type_id) => Ok(InodeKind::External { type_id }),
            _ => Err("ramfs: invalid inode kind"),
        }
    }
}

pub struct Ramfs {
    data: &'static mut [u8],
    ref_counts: [usize; Ramfs::INODE_COUNT],
    pending_free: [bool; Ramfs::INODE_COUNT],
}

impl FileSystem for Ramfs {
    fn root(&mut self) -> KResult<Inode> {
        if self.get_inode(Ramfs::ROOT_INUM)?.kind()? != InodeKind::Directory {
            return Err("ramfs: root is not a directory");
        }
        self.acquire_inode(Ramfs::ROOT_INUM)
    }

    fn dup_inode(&mut self, inode: &Inode) -> KResult<Inode> {
        self.check_inode_ref(inode)?;
        self.acquire_inode(inode.inum)
    }

    fn put_inode(&mut self, inode: &mut Inode) -> KResult<()> {
        self.release_inode(inode)
    }

    fn kind(&self, inode: &Inode) -> KResult<InodeKind> {
        self.check_inode_ref(inode)?;
        self.get_inode(inode.inum)?.kind()
    }

    fn read(&self, inode: &Inode, offset: usize, buf: &mut [u8]) -> KResult<usize> {
        if self.kind(inode)? != InodeKind::File {
            return Err("ramfs: read: inode is not an ordinary file");
        }
        self.read_data(inode, offset, buf)
    }

    fn write(&mut self, inode: &Inode, offset: usize, buf: &[u8]) -> KResult<usize> {
        if self.kind(inode)? != InodeKind::File {
            return Err("ramfs: write: inode is not an ordinary file");
        }
        self.write_data(inode, offset, buf)
    }

    fn len(&self, inode: &Inode) -> KResult<usize> {
        if self.kind(inode)? != InodeKind::File {
            return Err("ramfs: expected file");
        }
        Ok(self.get_inode(inode.inum)?.eof)
    }

    fn truncate(&mut self, inode: &Inode, len: usize) -> KResult<()> {
        let old = self.len(inode)?;
        if len > Self::BLOCK_SIZE / size_of::<usize>() * Self::BLOCK_SIZE {
            return Err("ramfs: file too large");
        }
        let mut ind = self.get_inode(inode.inum)?;
        if len < old && ind.dbp != 0 {
            let mut page = RamfsPage::new()?;
            self.read_raw(ind.dbp, page.data.as_mut())?;
            let blocks = page.data.as_usize_mut();
            // Clear the retained tail so growing again cannot reveal old data.
            let tail = len % Self::BLOCK_SIZE;
            if tail != 0 {
                let addr = blocks[len / Self::BLOCK_SIZE];
                if addr != 0 {
                    self.data
                        .get_mut(addr..)
                        .and_then(|b| b.get_mut(tail..Self::BLOCK_SIZE))
                        .ok_or("ramfs: invalid block")?
                        .fill(0);
                }
            }
            for i in len.div_ceil(Self::BLOCK_SIZE)..blocks.len() {
                if blocks[i] != 0 {
                    self.write_raw(ind.dbp + i * size_of::<usize>(), &0usize.to_ne_bytes())?;
                    self.free_data_block(blocks[i])?;
                }
            }
            if len == 0 {
                let dbp = core::mem::take(&mut ind.dbp);
                ind.eof = 0;
                self.set_inode(inode.inum, &ind)?;
                self.free_data_block(dbp)?;
            }
        }
        ind.eof = len;
        self.set_inode(inode.inum, &ind)
    }

    fn alloc_inode(&mut self, kind: InodeKind) -> KResult<Inode> {
        let mut buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Ramfs::SUPERBLOCK_IDX, buf.as_mut())?;
        let sb = RamDiskSuperBlock::from_bytes_mut(buf.as_mut())?;

        let mut bitmap_buf = [0u8; Ramfs::INODE_COUNT / 8];
        self.read_raw(sb.inode_bitmap, &mut bitmap_buf)?;
        for (i, byte) in bitmap_buf.iter_mut().enumerate() {
            // root inum is 2
            let used = if i == 0 {
                *byte | ((1u8 << (Ramfs::ROOT_INUM + 1)) - 1)
            } else {
                *byte
            };
            if used != u8::MAX {
                let bit = 7 - (!used).leading_zeros() as usize;
                let inum = i * 8 + bit;
                sb.free_inode_count = sb
                    .free_inode_count
                    .checked_sub(1)
                    .filter(|&count| count < Ramfs::INODE_COUNT - Ramfs::ROOT_INUM - 1)
                    .ok_or("ramfs: alloc_inode: inconsistent free inode count")?;
                let bitmap_offset = sb.inode_bitmap;
                *byte |= 1u8 << bit;

                // initialize reused slots before publishing them in the bitmap.
                self.set_inode(inum, &RamfsInode::new(inum, kind))?;
                self.write_raw(bitmap_offset, &bitmap_buf)?;
                self.write_raw(Ramfs::SUPERBLOCK_IDX, buf.as_slice())?;
                self.ref_counts[inum] = 1;
                self.pending_free[inum] = false;
                return Ok(Inode {
                    inum,
                    fs_id: self.data.as_ptr() as usize,
                });
            }
        }
        Err("ramfs: no empty inodes")
    }

    fn free_inode(&mut self, inode: &Inode) -> KResult<()> {
        self.check_inode_ref(inode)?;
        if inode.inum == Ramfs::ROOT_INUM {
            return Err("ramfs: free_inode: cannot free root");
        }
        if self.pending_free[inode.inum] {
            return Err("ramfs: free_inode: inode already marked for deletion");
        }
        let ind = self.get_inode(inode.inum)?;
        if ind.links != 0 {
            return Err("ramfs: free_inode: inode still has a directory link");
        }
        self.check_empty_directory(inode)?;
        self.pending_free[inode.inum] = true;
        Ok(())
    }

    fn lookup(&mut self, dir: &Inode, name: &[u8]) -> KResult<Option<Inode>> {
        check_name(name)?;
        match self.find_entry(dir, name)? {
            Some((_, entry)) => {
                self.linked_inode(entry.inum)?;
                Ok(Some(self.acquire_inode(entry.inum)?))
            }
            None => Ok(None),
        }
    }

    fn create(&mut self, dir: &Inode, name: &[u8], kind: InodeKind) -> KResult<Inode> {
        check_name(name)?;
        let eof = self.check_directory_write(dir)?;
        if self.find_entry(dir, name)?.is_some() {
            return Err("ramfs: create: name already exists");
        }
        let mut offset = 0;
        while offset < eof {
            if self.read_entry(dir, offset)?.inum == 0 {
                break;
            }
            offset += size_of::<DirEntry>();
        }
        let mut inode = self.alloc_inode(kind)?;
        let mut entry = DirEntry {
            name: [0; DIR_NAME_LEN],
            inum: inode.inum,
        };
        entry.name[..name.len()].copy_from_slice(name);
        let mut ind = RamfsInode::new(inode.inum, kind);
        ind.links = 1;
        let result = self
            .set_inode(inode.inum, &ind)
            .and_then(|()| self.write_entry(dir, offset, &entry));
        if let Err(err) = result {
            ind.links = 0;
            self.set_inode(inode.inum, &ind)?;
            self.free_inode(&inode)?;
            self.put_inode(&mut inode)?;
            return Err(err);
        }
        Ok(inode)
    }

    fn unlink(&mut self, dir: &Inode, name: &[u8]) -> KResult<()> {
        check_name(name)?;
        self.check_directory_write(dir)?;
        let (offset, entry) = self
            .find_entry(dir, name)?
            .ok_or("ramfs: unlink: name not found")?;
        let mut inode = self.acquire_inode(entry.inum)?;
        let result = (|| {
            let mut ind = self.get_inode(inode.inum)?;
            if inode.inum == Ramfs::ROOT_INUM || ind.links != 1 || self.pending_free[inode.inum] {
                return Err("ramfs: unlink: invalid directory link");
            }
            self.check_empty_directory(&inode)?;
            ind.links = 0;
            self.set_inode(inode.inum, &ind)?;
            let empty = DirEntry {
                name: [0; DIR_NAME_LEN],
                inum: 0,
            };
            if let Err(err) = self.write_entry(dir, offset, &empty) {
                ind.links = 1;
                self.set_inode(inode.inum, &ind)?;
                return Err(err);
            }
            self.pending_free[inode.inum] = true;
            Ok(())
        })();
        match result {
            Ok(()) => self.put_inode(&mut inode),
            Err(err) => {
                self.put_inode(&mut inode)?;
                Err(err)
            }
        }
    }

    fn read_dir(&self, dir: &Inode, cursor: &mut usize) -> KResult<Option<(DirEntry, InodeKind)>> {
        let Some(entry) = self.next_entry(dir, cursor)? else {
            return Ok(None);
        };
        let kind = self.linked_inode(entry.inum)?.kind()?;
        Ok(Some((entry, kind)))
    }
}

impl Ramfs {
    fn linked_inode(&self, inum: usize) -> KResult<RamfsInode> {
        let ind = self.get_inode(inum)?;
        if ind.links != 1 || self.pending_free[inum] {
            return Err("ramfs: invalid directory link");
        }
        Ok(ind)
    }

    fn next_entry(&self, dir: &Inode, cursor: &mut usize) -> KResult<Option<DirEntry>> {
        let eof = self.check_directory(dir)?;
        if *cursor > eof || *cursor % size_of::<DirEntry>() != 0 {
            return Err("ramfs: read_dir: invalid cursor");
        }
        while *cursor < eof {
            let entry = self.read_entry(dir, *cursor)?;
            *cursor += size_of::<DirEntry>();
            if entry.inum != 0 {
                check_name(entry.name())?;
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }

    fn check_directory(&self, dir: &Inode) -> KResult<usize> {
        self.check_inode_ref(dir)?;
        let ind = self.get_inode(dir.inum)?;
        if ind.kind()? != InodeKind::Directory {
            return Err("ramfs: inode is not a directory");
        }
        let max_size = (Ramfs::BLOCK_SIZE / size_of::<usize>()) * Ramfs::BLOCK_SIZE;
        if ind.eof % size_of::<DirEntry>() != 0 || ind.eof > max_size {
            return Err("ramfs: invalid directory size");
        }
        Ok(ind.eof)
    }

    fn check_directory_write(&self, dir: &Inode) -> KResult<usize> {
        let eof = self.check_directory(dir)?;
        if self.pending_free[dir.inum] {
            return Err("ramfs: directory is marked for deletion");
        }
        Ok(eof)
    }

    fn check_empty_directory(&self, inode: &Inode) -> KResult<()> {
        if self.kind(inode)? == InodeKind::Directory {
            let mut cursor = 0;
            if self.next_entry(inode, &mut cursor)?.is_some() {
                return Err("ramfs: directory is not empty");
            }
        }
        Ok(())
    }

    fn read_entry(&self, dir: &Inode, offset: usize) -> KResult<DirEntry> {
        let mut buf = AlignedBuffer::<{ size_of::<DirEntry>() }>::new_zeroed();
        if self.read_data(dir, offset, buf.as_mut())? != size_of::<DirEntry>() {
            return Err("ramfs: incomplete directory entry");
        }
        Ok(DirEntry::from_bytes(buf.as_slice())?.clone())
    }

    fn write_entry(&mut self, dir: &Inode, offset: usize, entry: &DirEntry) -> KResult<()> {
        let eof = self.check_directory_write(dir)?;
        if offset > eof || offset % size_of::<DirEntry>() != 0 {
            return Err("ramfs: invalid directory entry offset");
        }
        // A slot never crosses a block boundary, so allocation failure cannot
        // publish half an entry through write_data's partial-write behavior.
        const {
            assert!(Ramfs::BLOCK_SIZE % size_of::<DirEntry>() == 0);
        }
        let mut buf = AlignedBuffer::<{ size_of::<DirEntry>() }>::new_zeroed();
        *DirEntry::from_bytes_mut(buf.as_mut())? = entry.clone();
        if self.write_data(dir, offset, buf.as_slice())? != size_of::<DirEntry>() {
            return Err("ramfs: incomplete directory entry write");
        }
        Ok(())
    }

    fn find_entry(&self, dir: &Inode, name: &[u8]) -> KResult<Option<(usize, DirEntry)>> {
        let mut cursor = 0;
        while let Some(entry) = self.next_entry(dir, &mut cursor)? {
            if entry.name() == name {
                return Ok(Some((cursor - size_of::<DirEntry>(), entry)));
            }
        }
        Ok(None)
    }

    fn release_inode(&mut self, inode: &mut Inode) -> KResult<()> {
        self.check_inode_ref(inode)?;
        let count = self.ref_counts[inode.inum]
            .checked_sub(1)
            .ok_or("ramfs: put_inode: reference count underflow")?;
        if count == 0 && self.pending_free[inode.inum] {
            // Keep the last reference alive if reclamation fails.
            self.reclaim_inode(inode)?;
            self.pending_free[inode.inum] = false;
        }
        self.ref_counts[inode.inum] = count;
        inode.inum = 0;
        Ok(())
    }

    fn read_data(&self, inode: &Inode, offset: usize, buf: &mut [u8]) -> KResult<usize> {
        self.check_inode_ref(inode)?;
        let ind = self.get_inode(inode.inum)?;
        if offset >= ind.eof || buf.is_empty() {
            return Ok(0);
        }

        let count = buf.len().min(ind.eof - offset);
        let max_size = (Ramfs::BLOCK_SIZE / size_of::<usize>()) * Ramfs::BLOCK_SIZE;
        if offset >= max_size || count > max_size - offset {
            return Err("ramfs: read: outside of valid region");
        }

        if ind.dbp == 0 {
            buf[..count].fill(0);
            return Ok(count);
        }
        let mut pg = RamfsPage::new()?;
        self.read_raw(ind.dbp, pg.data.as_mut())?;
        let blocks = pg.data.as_usize();

        let mut copied = 0;
        while copied < count {
            let pos = offset + copied;
            let block = pos / Ramfs::BLOCK_SIZE;
            let block_off = pos % Ramfs::BLOCK_SIZE;
            let len = (Ramfs::BLOCK_SIZE - block_off).min(count - copied);
            let dst = &mut buf[copied..copied + len];

            // entries are byte offsets into the disk; zero denotes a hole
            if blocks[block] == 0 {
                dst.fill(0);
            } else {
                let addr = blocks[block]
                    .checked_add(block_off)
                    .ok_or("ramfs: read: block offset overflow")?;
                self.read_raw(addr, dst)?;
            }
            copied += len;
        }
        Ok(copied)
    }

    // Publish a new pointer block only after the first data block exists.
    // The caller releases that data block if this fails.
    fn store_pointers(&mut self, ind: &mut RamfsInode, page: &RamfsPage) -> KResult<()> {
        if ind.dbp != 0 {
            return self.write_raw(ind.dbp, page.data.as_slice());
        }
        ind.dbp = self.alloc_data_block()?;
        if let Err(err) = self
            .write_raw(ind.dbp, page.data.as_slice())
            .and_then(|()| self.set_inode(ind.inum, ind))
        {
            self.free_data_block(ind.dbp)?;
            return Err(err);
        }
        Ok(())
    }

    fn write_data(&mut self, inode: &Inode, offset: usize, buf: &[u8]) -> KResult<usize> {
        self.check_inode_ref(inode)?;
        let mut ind = self.get_inode(inode.inum)?;
        if buf.is_empty() {
            return Ok(0);
        }

        let max_size = (Ramfs::BLOCK_SIZE / size_of::<usize>()) * Ramfs::BLOCK_SIZE;
        if offset >= max_size || buf.len() > max_size - offset {
            return Err("ramfs: write: outside of valid region");
        }

        let mut pg = RamfsPage::new()?;
        let zeros = RamfsPage::new()?;
        if ind.dbp != 0 {
            self.read_raw(ind.dbp, pg.data.as_mut())?;
        }

        // a seek past EOF must not expose old bytes in the last allocated block.
        // keep whole unallocated blocks as holes.
        if offset > ind.eof && ind.eof % Ramfs::BLOCK_SIZE != 0 {
            let block = pg.data.as_usize()[ind.eof / Ramfs::BLOCK_SIZE];
            if block != 0 {
                let block_off = ind.eof % Ramfs::BLOCK_SIZE;
                let len = (Ramfs::BLOCK_SIZE - block_off).min(offset - ind.eof);
                let addr = block
                    .checked_add(block_off)
                    .ok_or("ramfs: write: block offset overflow")?;
                self.write_raw(addr, &zeros.data.as_slice()[..len])?;
            }
        }

        let mut copied = 0;
        while copied < buf.len() {
            let pos = offset + copied;
            let block = pos / Ramfs::BLOCK_SIZE;
            let block_off = pos % Ramfs::BLOCK_SIZE;
            let len = (Ramfs::BLOCK_SIZE - block_off).min(buf.len() - copied);
            let mut addr = pg.data.as_usize()[block];

            if addr == 0 {
                addr = match self.alloc_zeroed_block(&zeros) {
                    Ok(addr) => addr,
                    // Earlier chunks are already linked and their EOF is saved.
                    Err(_) if copied > 0 => return Ok(copied),
                    Err(err) => return Err(err),
                };
                pg.data.as_usize_mut()[block] = addr;
                if let Err(err) = self.store_pointers(&mut ind, &pg) {
                    self.free_data_block(addr)?;
                    return Err(err);
                }
            }

            let addr = addr
                .checked_add(block_off)
                .ok_or("ramfs: write: block offset overflow")?;
            self.write_raw(addr, &buf[copied..copied + len])?;
            copied += len;
            if offset + copied > ind.eof {
                ind.eof = offset + copied;
                self.set_inode(inode.inum, &ind)?;
            }
        }
        Ok(copied)
    }

    /// Attaches to an already formatted disk with no live inode references.
    /// Reference counts are runtime state and are not stored in the disk image.
    pub fn new(data: &'static mut [u8]) -> Ramfs {
        Ramfs {
            data,
            ref_counts: [0; Ramfs::INODE_COUNT],
            pending_free: [false; Ramfs::INODE_COUNT],
        }
    }

    /// Formats a fresh filesystem, replacing the contents of the disk region.
    /// The backing buffer must contain at least DISK_SIZE bytes.
    pub fn format(data: &'static mut [u8]) -> KResult<Ramfs> {
        if data.len() < Ramfs::DISK_SIZE {
            return Err("ramfs: format: backing buffer too small");
        }
        data[..Ramfs::DISK_SIZE].fill(0);
        let mut fs = Ramfs::new(data);
        let mut buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        let sb = RamDiskSuperBlock::from_bytes_mut(buf.as_mut())?;
        *sb = RamDiskSuperBlock {
            free_inode_count: Ramfs::INODE_COUNT - Ramfs::ROOT_INUM - 1,
            free_block_count: Ramfs::BLOCK_COUNT,
            inode_bitmap: 2 * Ramfs::BLOCK_SIZE,
            block_bitmap: 3 * Ramfs::BLOCK_SIZE,
            inode_table: 4 * Ramfs::BLOCK_SIZE,
            block_table: Ramfs::BLOCK_TABLE_IDX,
        };
        let bitmap_offset = sb.inode_bitmap;
        fs.write_raw(Ramfs::SUPERBLOCK_IDX, buf.as_slice())?;
        fs.write_raw(bitmap_offset, &[(1u8 << (Ramfs::ROOT_INUM + 1)) - 1])?;
        let mut root = RamfsInode::new(Ramfs::ROOT_INUM, InodeKind::Directory);
        root.links = 1;
        fs.set_inode(Ramfs::ROOT_INUM, &root)?;
        Ok(fs)
    }

    fn check_inode_ref(&self, inode: &Inode) -> KResult<()> {
        if inode.fs_id != self.data.as_ptr() as usize {
            return Err("ramfs: inode belongs to another filesystem");
        }
        if inode.inum < Ramfs::ROOT_INUM
            || inode.inum >= Ramfs::INODE_COUNT
            || self.ref_counts[inode.inum] == 0
        {
            return Err("ramfs: invalid inode reference");
        }
        Ok(())
    }

    fn acquire_inode(&mut self, inum: usize) -> KResult<Inode> {
        self.get_inode(inum)?;
        self.ref_counts[inum] = self.ref_counts[inum]
            .checked_add(1)
            .ok_or("ramfs: acquire_inode: reference count overflow")?;
        Ok(Inode {
            inum,
            fs_id: self.data.as_ptr() as usize,
        })
    }

    // Called only when releasing the last reference to an unlinked inode.
    fn reclaim_inode(&mut self, inode: &Inode) -> KResult<()> {
        if inode.inum <= Ramfs::ROOT_INUM || inode.inum >= Ramfs::INODE_COUNT {
            return Err("ramfs: free_inode: reserved or invalid inode number");
        }
        let mut buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Ramfs::SUPERBLOCK_IDX, buf.as_mut())?;
        let sb = RamDiskSuperBlock::from_bytes_mut(buf.as_mut())?;

        let mut bitmap_buf = [0u8; Ramfs::INODE_COUNT / 8];
        self.read_raw(sb.inode_bitmap, &mut bitmap_buf)?;
        let byte = &mut bitmap_buf[inode.inum / 8];
        let mask = 1u8 << (inode.inum % 8);
        if *byte & mask == 0 {
            return Err("ramfs: free_inode: inode already free");
        }
        let free_inode_count = sb
            .free_inode_count
            .checked_add(1)
            .filter(|&count| count <= Ramfs::INODE_COUNT - Ramfs::ROOT_INUM - 1)
            .ok_or("ramfs: free_inode: inconsistent free inode count")?;
        let bitmap_offset = sb.inode_bitmap;
        *byte &= !mask;

        let ind = self.get_inode(inode.inum)?;
        if ind.links != 0 {
            return Err("ramfs: free_inode: inode still has a directory link");
        }
        if ind.dbp != 0 {
            // Closing the last handle must also work under memory pressure.
            let pointers = self
                .data
                .get(ind.dbp..)
                .and_then(|b| b.get(..Self::BLOCK_SIZE))
                .ok_or("ramfs: invalid block table")?
                .chunks_exact(size_of::<usize>())
                .map(|b| usize::from_ne_bytes(b.try_into().unwrap()));
            let mut block_bitmap = [0u8; Ramfs::BLOCK_COUNT / 8];
            self.read_raw(sb.block_bitmap, &mut block_bitmap)?;

            // Validate every owned block before freeing anything. Clearing this
            // local bitmap also detects duplicate pointers, including dbp itself.
            let mut free_block_count = sb.free_block_count;
            for addr in core::iter::once(ind.dbp).chain(pointers) {
                if addr == 0 {
                    continue;
                }
                let relative_offset = addr
                    .checked_sub(sb.block_table)
                    .ok_or("ramfs: free_inode: not in block table")?;
                let block_idx = relative_offset / Ramfs::BLOCK_SIZE;
                let block_end = addr
                    .checked_add(Ramfs::BLOCK_SIZE)
                    .ok_or("ramfs: free_inode: block offset overflow")?;
                if relative_offset % Ramfs::BLOCK_SIZE != 0
                    || block_idx >= Ramfs::BLOCK_COUNT
                    || addr < Ramfs::SUPERBLOCK_IDX
                    || block_end > self.data.len()
                {
                    return Err("ramfs: free_inode: invalid block address");
                }
                let byte = &mut block_bitmap[block_idx / 8];
                let mask = 1u8 << (block_idx % 8);
                if *byte & mask == 0 {
                    return Err("ramfs: free_inode: duplicate or already free block");
                }
                *byte &= !mask;
                free_block_count = free_block_count
                    .checked_add(1)
                    .filter(|&count| count <= Ramfs::BLOCK_COUNT)
                    .ok_or("ramfs: free_inode: inconsistent free block count")?;
            }

            // Commit the validated bitmap once, including the pointer block.
            sb.free_block_count = free_block_count;
            self.write_raw(sb.block_bitmap, &block_bitmap)?;
        }

        self.set_inode(
            inode.inum,
            &RamfsInode {
                inum: 0,
                eof: 0,
                dbp: 0,
                kind_tag: 0,
                external_type: 0,
                links: 0,
            },
        )?;
        sb.free_inode_count = free_inode_count;
        self.write_raw(bitmap_offset, &bitmap_buf)?;
        self.write_raw(Ramfs::SUPERBLOCK_IDX, buf.as_slice())?;
        Ok(())
    }
    const SUPERBLOCK_IDX: usize = 1024;
    const BLOCK_SIZE: usize = 1024;
    const INODE_COUNT: usize = 256;
    const BLOCK_COUNT: usize = 1024;
    const ROOT_INUM: usize = 2;
    const BLOCK_TABLE_IDX: usize = 4 * Ramfs::BLOCK_SIZE
        + (Ramfs::INODE_COUNT * size_of::<RamfsInode>()).div_ceil(Ramfs::BLOCK_SIZE)
            * Ramfs::BLOCK_SIZE;

    /// Required backing storage, including metadata and all data blocks.
    pub const DISK_SIZE: usize = Ramfs::BLOCK_TABLE_IDX + Ramfs::BLOCK_COUNT * Ramfs::BLOCK_SIZE;

    fn read_raw(&self, idx: usize, buf: &mut [u8]) -> KResult<()> {
        if idx < Ramfs::SUPERBLOCK_IDX {
            return Err("ramdisk: accessed invalid address (below SUPERBLOCK)");
        }
        let end = idx
            .checked_add(buf.len())
            .ok_or("ramdisk: read offset overflow")?;
        if end > self.data.len() {
            return Err("ramdisk: read past end of disk");
        }
        unsafe {
            copy_nonoverlapping(self.data.as_ptr().add(idx), buf.as_mut_ptr(), buf.len());
        }
        Ok(())
    }

    fn write_raw(&mut self, idx: usize, buf: &[u8]) -> KResult<()> {
        if idx < Ramfs::SUPERBLOCK_IDX {
            return Err("ramdisk: accessed invalid address (below SUPERBLOCK)");
        }
        let end = idx
            .checked_add(buf.len())
            .ok_or("ramdisk: write offset overflow")?;
        if end > self.data.len() {
            return Err("ramdisk: write past end of disk");
        }
        unsafe { copy_nonoverlapping(buf.as_ptr(), self.data.as_mut_ptr().add(idx), buf.len()) }
        Ok(())
    }

    /// Returns the byte offset of the allocated data block in the disk.
    fn alloc_data_block(&mut self) -> KResult<usize> {
        let mut buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Ramfs::SUPERBLOCK_IDX, buf.as_mut())?;
        let sb = RamDiskSuperBlock::from_bytes_mut(buf.as_mut())?;

        let mut byte_buf = [0u8; Ramfs::BLOCK_COUNT / 8];
        self.read_raw(sb.block_bitmap, &mut byte_buf)?;
        for (i, byte) in byte_buf.iter_mut().enumerate() {
            if *byte != u8::MAX {
                let bit = 7 - (!*byte).leading_zeros() as usize;
                let block_offset = sb
                    .block_table
                    .checked_add(Ramfs::BLOCK_SIZE * (i * 8 + bit))
                    .ok_or("ramfs: alloc_data_block: block offset overflow")?;
                let block_end = block_offset
                    .checked_add(Ramfs::BLOCK_SIZE)
                    .ok_or("ramfs: block offset overflow")?;
                if block_offset < Ramfs::SUPERBLOCK_IDX || block_end > self.data.len() {
                    return Err("ramfs: alloc_data_block: data block outside disk");
                }
                sb.free_block_count = sb
                    .free_block_count
                    .checked_sub(1)
                    .ok_or("ramfs: alloc_data_block: inconsistent free block count")?;
                let bitmap_offset = sb.block_bitmap;
                *byte |= 1u8 << bit;

                self.write_raw(Ramfs::SUPERBLOCK_IDX, buf.as_slice())?;
                self.write_raw(bitmap_offset, &byte_buf)?;
                return Ok(block_offset);
            }
        }
        Err("ramfs: no empty data blocks")
    }

    /// Frees a data block at its byte offset in the disk. Must be invalidated
    /// in the deferred pointer page before freeing.
    fn free_data_block(&mut self, block_offset: usize) -> KResult<()> {
        let mut buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Ramfs::SUPERBLOCK_IDX, buf.as_mut())?;
        let sb = RamDiskSuperBlock::from_bytes_mut(buf.as_mut())?;

        let relative_offset = block_offset
            .checked_sub(sb.block_table)
            .ok_or("ramfs: free_data_block: not in block table")?;
        if relative_offset % Ramfs::BLOCK_SIZE != 0 {
            return Err("ramfs: free_data_block: not block aligned");
        }
        let block_idx = relative_offset / Ramfs::BLOCK_SIZE;
        if block_idx >= Ramfs::BLOCK_COUNT {
            return Err("ramfs: free_data_block: bad idx");
        }
        let block_end = block_offset
            .checked_add(Ramfs::BLOCK_SIZE)
            .ok_or("ramfs: free_data_block: block offset overflow")?;
        if block_offset < Ramfs::SUPERBLOCK_IDX || block_end > self.data.len() {
            return Err("ramfs: free_data_block: outside valid range");
        }

        let mut bitmap_buf = [0u8; Ramfs::BLOCK_COUNT / 8];
        self.read_raw(sb.block_bitmap, &mut bitmap_buf)?;
        let byte = bitmap_buf
            .get_mut(block_idx / 8)
            .ok_or("ramfs: free_data_block: bad idx")?;
        let mask = 1u8 << (block_idx % 8);
        if *byte & mask == 0 {
            return Err("ramfs: free_data_block: block already free");
        }
        sb.free_block_count = sb
            .free_block_count
            .checked_add(1)
            .filter(|&count| count <= Ramfs::BLOCK_COUNT)
            .ok_or("ramfs: free_data_block: inconsistent block count")?;
        let bitmap_offset = sb.block_bitmap;
        *byte &= !mask;

        self.write_raw(bitmap_offset, &bitmap_buf)?;
        self.write_raw(Ramfs::SUPERBLOCK_IDX, buf.as_slice())?;
        Ok(())
    }

    fn inode_offset(&self, inum: usize) -> KResult<usize> {
        if inum >= Ramfs::INODE_COUNT {
            return Err("ramfs: invalid inode number");
        }
        let mut sb_buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Ramfs::SUPERBLOCK_IDX, sb_buf.as_mut())?;

        let itable = RamDiskSuperBlock::from_bytes(sb_buf.as_slice())?.inode_table;
        itable
            .checked_add(size_of::<RamfsInode>() * inum)
            .ok_or("ramfs: inode offset overflow")
    }

    /// Include every allocated external inode, even after unlink until the last put.
    pub(super) fn external_types<const N: usize>(&self) -> KResult<[bool; N]> {
        let mut buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Self::SUPERBLOCK_IDX, buf.as_mut())?;
        let sb = RamDiskSuperBlock::from_bytes(buf.as_slice())?;
        let mut bitmap = [0; Self::INODE_COUNT / 8];
        self.read_raw(sb.inode_bitmap, &mut bitmap)?;
        let mut live = [false; N];
        for inum in Self::ROOT_INUM + 1..Self::INODE_COUNT {
            if bitmap[inum / 8] & (1 << (inum % 8)) == 0 {
                continue;
            }
            if let InodeKind::External { type_id } = self.get_inode(inum)?.kind()? {
                *live
                    .get_mut(type_id)
                    .ok_or("ramfs: invalid external type")? = true;
            }
        }
        Ok(live)
    }

    fn get_inode(&self, inum: usize) -> KResult<RamfsInode> {
        let addr = self.inode_offset(inum)?;
        let mut sb_buf = AlignedBuffer::<{ size_of::<RamDiskSuperBlock>() }>::new_zeroed();
        self.read_raw(Ramfs::SUPERBLOCK_IDX, sb_buf.as_mut())?;
        let sb = RamDiskSuperBlock::from_bytes(sb_buf.as_slice())?;
        let mut bitmap_buf = [0u8; Ramfs::INODE_COUNT / 8];
        self.read_raw(sb.inode_bitmap, &mut bitmap_buf)?;
        if inum < Ramfs::ROOT_INUM || bitmap_buf[inum / 8] & (1u8 << (inum % 8)) == 0 {
            return Err("ramfs: inode is not allocated");
        }
        let mut ibuf = AlignedBuffer::<{ size_of::<RamfsInode>() }>::new_zeroed();
        self.read_raw(addr, ibuf.as_mut())?;
        let ret = (*RamfsInode::from_bytes(ibuf.as_slice())?).clone();
        if ret.inum != inum {
            return Err("ramfs: inode number mismatch");
        }
        let kind = ret.kind()?;
        if ret.links > 1 {
            return Err("ramfs: hard links are not supported");
        }
        if matches!(kind, InodeKind::External { .. }) && (ret.eof != 0 || ret.dbp != 0) {
            return Err("ramfs: external inode owns file data");
        }
        Ok(ret)
    }

    fn set_inode(&mut self, inum: usize, inode: &RamfsInode) -> KResult<()> {
        let addr = self.inode_offset(inum)?;
        let mut ibuf = AlignedBuffer::<{ size_of::<RamfsInode>() }>::new_zeroed();
        *RamfsInode::from_bytes_mut(ibuf.as_mut())? = inode.clone();
        self.write_raw(addr, ibuf.as_slice())
    }

    fn alloc_zeroed_block(&mut self, zeros: &RamfsPage) -> KResult<usize> {
        let addr = self.alloc_data_block()?;
        // Reused blocks must not expose old contents through a partial write.
        if let Err(err) = self.write_raw(addr, zeros.data.as_slice()) {
            self.free_data_block(addr)?;
            return Err(err);
        }
        Ok(addr)
    }
}

#[repr(C)]
struct RamDiskSuperBlock {
    free_inode_count: usize,
    free_block_count: usize,
    inode_bitmap: usize,
    inode_table: usize,
    block_bitmap: usize,
    block_table: usize,
}

unsafe impl FromBytes for RamDiskSuperBlock {}
