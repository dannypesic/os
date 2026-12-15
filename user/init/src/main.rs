#![no_std]
#![no_main]

use core::str::from_utf8;

use shared::mem::AlignedBuffer;
use shared::obj::{Error, dir::Dir, open, text::Text};
use shared::sys::{reap_proc, spawn_mem};
use shared::{main, println};

fn test_files() {
    let root = open::<Dir>("/").unwrap();
    let dir = root.create_dir("tmp").unwrap();
    let file = dir.create_text("hello").unwrap();
    assert_eq!(file.write(0, b"hello").unwrap(), 5);
    let other = open::<Text>("/tmp/hello").unwrap();
    assert_eq!(other.len().unwrap(), 5);
    assert!(matches!(dir.open::<Dir>("hello"), Err(Error::InvalidCast)));
    let mut cursor = 0;
    assert_eq!(dir.read(&mut cursor).unwrap().unwrap().name(), b"hello");
    assert!(dir.read(&mut cursor).unwrap().is_none());
    dir.unlink("hello").unwrap();
    assert!(matches!(dir.open::<Text>("hello"), Err(Error::NotFound)));
    file.truncate(2).unwrap();
    file.truncate(5).unwrap();
    let mut buf = [0; 5];
    assert_eq!(other.read(0, &mut buf).unwrap(), 5);
    assert_eq!(&buf, b"he\0\0\0");
    assert_eq!(file.write(1022, b"abcde").unwrap(), 5);
    file.truncate(1024).unwrap();
    file.truncate(1027).unwrap();
    assert_eq!(other.read(1022, &mut buf).unwrap(), 5);
    assert_eq!(&buf, b"ab\0\0\0");
    root.unlink("tmp").unwrap();
}

fn test_packets() {
    use echo::{ECHO, Echo, PATH, STOP, SUM};
    static IMAGE: &[u8] = include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/echo");
    spawn_mem(IMAGE).unwrap();
    // The child publishes the path when it registers.
    let server = loop {
        match open::<Echo>(PATH) {
            Err(Error::NotFound) => continue,
            other => break other.unwrap(),
        }
    };
    assert!(matches!(open::<Text>(PATH), Err(Error::InvalidCast)));
    assert_eq!(server.call(SUM, [1, 2, 3, 4, 5]), Ok(15));
    assert_eq!(server.call(999, [0; 5]), Err(Error::InvalidOperation));
    let mut out = [0xaa; 8];
    assert_eq!(
        server.call_buffered(ECHO, [0; 5], b"packet", &mut out[..2]),
        Err(Error::Failed)
    );
    assert_eq!(
        server.call_buffered(ECHO, [0; 5], b"packet", &mut out),
        Ok(6)
    );
    assert_eq!(&out, b"packet\xaa\xaa");
    static BIG: [u8; shared::obj::daemon::MAX_BYTES + 1] = [7; shared::obj::daemon::MAX_BYTES + 1];
    assert_eq!(
        server.call_buffered(ECHO, [0; 5], &BIG, &mut out),
        Err(Error::Failed)
    );
    drop(server);
    let second = open::<Dir>("/").unwrap().open::<Echo>("echo").unwrap();
    assert_eq!(second.call(STOP, [0; 5]), Err(Error::UnsupportedType));
    assert_eq!(reap_proc(), 0);
    assert!(matches!(open::<Echo>(PATH), Err(Error::UnsupportedType)));
    println!("packet tests passed");
}

main! {
    test_files();
    println!("file tests passed");
    println!("this is coming from userland init");
    static CHILD_IMG: AlignedBuffer<{include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test").len()}> = AlignedBuffer(*include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test"));
    match spawn_mem(CHILD_IMG.as_slice()) {
    Ok(()) => { reap_proc(); }
    Err(msg) => { panic!("{}", msg); }
    }

    test_packets();
    println!("lets check this");
    {
    let root = open::<Dir>("/").unwrap();
    let usr = root.create_dir("usr").unwrap();
    let fi = usr.create_text("foo").unwrap();
    fi.write(0, b"hello there from /usr/foo! this is a test\n").unwrap();
    }

    let foo = open::<Text>("/usr/foo").unwrap();
    let mut buf = [0u8; 64];
    let num_b = foo.read(0, &mut buf).unwrap();
    let s = from_utf8(&buf[0..num_b]).unwrap();
    println!("{}", s);

    loop {};
}
