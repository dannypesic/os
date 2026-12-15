//! One synchronous request per client. Lock order: process, RAMFS, bus.
//! No bus or filesystem guard survives a context switch.
use super::{FileSystem, InodeKind, RAMFS};
use crate::{
    klib::Handle,
    memory::PAGE_SIZE,
    process::{cpu::Cpu, spinlock::SpinCell, Process, NUM_PROC},
};
use shared::{
    obj::{daemon::*, dir::Dir, text::Text, Error, Object, Result, TypeIdBuf, TYPE_LEN},
    sys::*,
};
use Error::*;

const _: () = assert!(PAGE_SIZE == MAX_BYTES);

#[derive(Clone, Copy)]
pub struct Session {
    pub owner: usize,
    pub object: usize,
    pub token: usize,
}

struct Binding {
    ty: TypeIdBuf,
    major: usize,
    owner: usize,
}

enum State {
    Queued,
    Delivered,
    Done(Result<usize>, usize),
}

struct Pending {
    owner: usize,
    header: Header,
    // Input is consumed before reply, so both directions reuse one page.
    page: Option<Handle<[u8; PAGE_SIZE]>>,
    state: State,
}

struct Bus {
    types: [Option<Binding>; NUM_PROC],
    // First half indexed by waiting client. Second half holds bounded,
    // one-way CLOSE notices which outlive the exiting process's slot.
    calls: [Option<Pending>; NUM_PROC * 2],
    next: usize,
}
static BUS: SpinCell<Bus> = SpinCell::new(Bus {
    types: [const { None }; NUM_PROC],
    calls: [const { None }; NUM_PROC * 2],
    next: 1,
});

pub fn binding(id: usize) -> Result<(TypeIdBuf, u64, usize)> {
    let bus = BUS.get();
    let b = bus
        .types
        .get(id)
        .and_then(Option::as_ref)
        .filter(|b| b.owner != 0)
        .ok_or(UnsupportedType)?;
    Ok((b.ty, b.major as u64, b.owner))
}

// The scheduler tests the condition while holding the sleeping process's lock.
// A reply arriving before the switch remains visible, so no wakeup can be lost.
pub fn ready(idx: usize, pid: usize) -> bool {
    let Some(bus) = BUS.try_get() else {
        return false;
    };
    if let Some(p) = &bus.calls[idx] {
        return matches!(p.state, State::Done(..));
    }
    bus.calls
        .iter()
        .flatten()
        .any(|p| p.owner == pid && matches!(p.state, State::Queued))
}

pub fn disconnect(pid: usize) {
    let mut bus = BUS.get();
    for b in bus.types.iter_mut().flatten().filter(|b| b.owner == pid) {
        b.owner = 0;
    }
    for slot in &mut bus.calls[NUM_PROC..] {
        if slot.as_ref().is_some_and(|q| q.owner == pid) {
            *slot = None;
        }
    }
    for p in bus.calls[..NUM_PROC].iter_mut().flatten() {
        if p.owner == pid && !matches!(p.state, State::Done(..)) {
            p.state = State::Done(Err(UnsupportedType), 0);
        }
    }
}

/// Exit must never wait for a daemon. If the bounded queue is full, drop
/// the notification and let the kernel finish releasing the handle.
pub fn notify_exit(caller: usize, session: Session) {
    let mut bus = BUS.get();
    if !bus.types.iter().flatten().any(|b| b.owner == session.owner) {
        return;
    }
    let Some(next) = bus.next.checked_add(1) else {
        return;
    };
    let id = bus.next;
    let Some(slot) = bus.calls[NUM_PROC..].iter_mut().find(|s| s.is_none()) else {
        return;
    };
    *slot = Some(Pending {
        owner: session.owner,
        header: Header {
            id,
            kind: CLOSE,
            caller,
            object: session.object,
            session: session.token,
            ..Header::default()
        },
        page: None,
        state: State::Queued,
    });
    bus.next = next;
}

fn register(path: usize, len: usize, ty: usize, major: usize) -> Result<usize> {
    let mut p = Process::current().get();
    let mut name = [0; TYPE_LEN];
    let mut buf = [0; 256];
    let path_buf = buf.get_mut(..len).ok_or(Failed)?;
    p.pagetable().copy_in(path_buf, path).map_err(|_| Failed)?;
    p.pagetable().copy_in(&mut name, ty).map_err(|_| Failed)?;
    let ty = TypeIdBuf(name);
    let end = name.iter().position(|&x| x == 0).unwrap_or(TYPE_LEN);
    if end == 0 || name[end..].iter().any(|&x| x != 0) || ty == Text::TYPE_ID || ty == Dir::TYPE_ID
    {
        return Err(InvalidCast);
    }
    let mut mount = RAMFS.get();
    let fs = mount.as_mut().ok_or(Failed)?;
    let mut bus = BUS.get();
    // Reclaim on demand. The RAMFS lock keeps the inode snapshot stable
    // through publication, including unlinked inodes held by open handles.
    if bus.types.iter().flatten().any(|b| b.owner == 0) {
        let live = fs.external_types::<NUM_PROC>().map_err(|_| Failed)?;
        for (slot, used) in bus.types.iter_mut().zip(live) {
            if !used && slot.as_ref().is_some_and(|b| b.owner == 0) {
                *slot = None;
            }
        }
    }
    let index = if let Some(i) = bus
        .types
        .iter()
        .position(|b| matches!(b,Some(b) if b.ty==ty))
    {
        let b = bus.types[i].as_ref().unwrap();
        if b.major != major {
            return Err(InvalidAbi);
        }
        if b.owner != 0 && b.owner != p.pid {
            return Err(Failed);
        }
        i
    } else {
        bus.types.iter().position(Option::is_none).ok_or(Failed)?
    };
    let kind = InodeKind::External { type_id: index };
    let (mut parent, leaf) = fs.resolve_parent(path_buf).map_err(|_| Failed)?;
    let child = match fs.lookup(&parent, leaf) {
        Ok(None) => fs.create(&parent, leaf, kind),
        Ok(Some(i)) => Ok(i),
        Err(e) => Err(e),
    };
    fs.put_inode(&mut parent).map_err(|_| Failed)?;
    let mut inode = child.map_err(|_| Failed)?;
    let actual = fs.kind(&inode);
    fs.put_inode(&mut inode).map_err(|_| Failed)?;
    if actual != Ok(kind) {
        return Err(InvalidCast);
    }
    bus.types[index] = Some(Binding {
        ty,
        major,
        owner: p.pid,
    });
    Ok(0)
}

pub fn exchange(session: Session, kind: usize, regs: [usize; 8]) -> Result<usize> {
    let [_, op, a, b, c, d, e, num] = regs;
    let mut p = Process::current().get();
    let mut header = Header {
        kind,
        caller: p.pid,
        object: session.object,
        session: session.token,
        ..Header::default()
    };
    let mut page = None;
    if kind == CALL {
        header.op = op;
        if num == SYS_OBJ_CALL_BUFFERED {
            if c > MAX_BYTES || e > MAX_BYTES {
                return Err(Failed);
            }
            let mut args = [0u8; 5 * size_of::<usize>()];
            p.pagetable().copy_in(&mut args, a).map_err(|_| Failed)?;
            for (word, bytes) in header
                .args
                .iter_mut()
                .zip(args.chunks_exact(size_of::<usize>()))
            {
                *word = usize::from_ne_bytes(bytes.try_into().unwrap());
            }
            header.input_len = c;
            header.capacity = e;
            if c != 0 || e != 0 {
                // SAFETY: a byte page can be zero-initialized.
                let mut data =
                    unsafe { Handle::<[u8; PAGE_SIZE]>::new_zeroed() }.map_err(|_| Failed)?;
                p.pagetable()
                    .copy_in(&mut data[..c], b)
                    .map_err(|_| Failed)?;
                page = Some(data);
            }
        } else {
            header.args = [a, b, c, d, e];
        }
    }
    let idx = unsafe { (*Cpu::get_current_cpu()).proc_idx.unwrap() };
    {
        let mut bus = BUS.get();
        if !bus.types.iter().flatten().any(|t| t.owner == session.owner) {
            return Err(UnsupportedType);
        }
        // Every process can wait on at most one other process. Reject cycles.
        let mut target = session.owner;
        loop {
            if target == p.pid {
                return Err(Failed);
            }
            let Some(next) = bus.calls[..NUM_PROC]
                .iter()
                .flatten()
                .find(|q| q.header.caller == target && !matches!(q.state, State::Done(..)))
            else {
                break;
            };
            target = next.owner;
        }
        header.id = bus.next;
        bus.next = bus.next.checked_add(1).ok_or(Failed)?;
        bus.calls[idx] = Some(Pending {
            owner: session.owner,
            header,
            page,
            state: State::Queued,
        });
    }
    drop(p);
    crate::process::scheduler::wait_packet();
    let pending = BUS.get().calls[idx].take().unwrap();
    let State::Done(result, len) = pending.state else {
        unreachable!()
    };
    if len != 0 {
        Process::current()
            .get()
            .pagetable()
            .copy_out(d, &pending.page.unwrap()[..len])
            .map_err(|_| Failed)?;
    }
    result
}

fn receive(addr: usize, input: usize, cap: usize) -> Result<usize> {
    loop {
        let mut p = Process::current().get();
        let mut bus = BUS.get();
        if !bus.types.iter().flatten().any(|b| b.owner == p.pid) {
            return Err(UnsupportedType);
        }
        let next = bus
            .calls
            .iter_mut()
            .enumerate()
            .filter_map(|(i, slot)| slot.as_mut().map(|q| (i, q)))
            .filter(|(_, q)| q.owner == p.pid && matches!(q.state, State::Queued))
            .min_by_key(|(_, q)| q.header.id);
        if let Some((i, q)) = next {
            let mut header = q.header;
            if i >= NUM_PROC {
                // Preserve queue ordering internally, but signal no reply on the wire.
                header.id = 0;
            }
            let h = &header;
            if h.input_len > cap {
                return Err(Failed);
            }
            // SAFETY: Header is repr(C), entirely initialized native words, no padding.
            const {
                assert!(size_of::<Header>() == 13 * size_of::<usize>());
            }
            let bytes = unsafe {
                core::slice::from_raw_parts(
                    core::ptr::from_ref(h).cast::<u8>(),
                    size_of::<Header>(),
                )
            };
            p.pagetable().copy_out(addr, bytes).map_err(|_| Failed)?;
            if h.input_len != 0 {
                p.pagetable()
                    .copy_out(input, &q.page.as_ref().unwrap()[..h.input_len])
                    .map_err(|_| Failed)?;
            }
            if i >= NUM_PROC {
                bus.calls[i] = None;
            } else {
                q.state = State::Delivered;
            }
            return Ok(0);
        }
        drop(bus);
        drop(p);
        crate::process::scheduler::wait_packet();
    }
}

fn reply(id: usize, status: usize, value: usize, src: usize, len: usize) -> Result<usize> {
    let mut p = Process::current().get();
    let mut bus = BUS.get();
    let q = bus
        .calls
        .iter_mut()
        .flatten()
        .find(|q| q.owner == p.pid && q.header.id == id && matches!(q.state, State::Delivered))
        .ok_or(InvalidHandle)?;
    if len > q.header.capacity || (status != 0 && len != 0) {
        return Err(Failed);
    }
    if len != 0 {
        p.pagetable()
            .copy_in(&mut q.page.as_mut().unwrap()[..len], src)
            .map_err(|_| Failed)?;
    }
    let result = if status == 0 {
        Ok(value)
    } else {
        Err(Error::decode(status))
    };
    q.state = State::Done(result, len);
    Ok(0)
}

pub fn daemon([a, b, c, d, e, _, _, num]: [usize; 8]) -> Result<usize> {
    match num {
        SYS_DAEMON_REGISTER => register(a, b, c, d),
        SYS_DAEMON_RECEIVE => receive(a, b, c),
        SYS_DAEMON_REPLY => reply(a, b, c, d, e),
        _ => Err(InvalidOperation),
    }
}
