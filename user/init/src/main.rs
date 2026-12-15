#![no_std]
#![no_main]

use core::str::from_utf8;

use shared::obj::{Error, dir::Dir, open, text::Text};
use shared::sys::{reap_proc, spawn_mem};
use shared::{main, println};

fn test_files() {
    let root = open::<Dir>("/").unwrap();
    let dir = root.create_dir("tmp").unwrap();
    let file = dir.create_text("hello").unwrap();
    let written = file.write(0, b"hello").unwrap();
    assert_eq!(written, 5);
    println!("init: wrote {} bytes to /tmp/hello", written);
    let other = open::<Text>("/tmp/hello").unwrap();
    assert_eq!(other.len().unwrap(), 5);
    assert!(matches!(dir.open::<Dir>("hello"), Err(Error::InvalidCast)));
    let mut cursor = 0;
    assert_eq!(dir.read(&mut cursor).unwrap().unwrap().name(), b"hello");
    assert!(dir.read(&mut cursor).unwrap().is_none());
    dir.unlink("hello").unwrap();
    assert!(matches!(dir.open::<Text>("hello"), Err(Error::NotFound)));
    let mut buf = [0; 5];
    let n = other.read(0, &mut buf).unwrap();
    assert_eq!(&buf[..n], b"hello");
    println!("init: unlinked /tmp/hello");
    println!(
        "init: read through open handle: {}",
        from_utf8(&buf[..n]).unwrap()
    );
    file.truncate(2).unwrap();
    file.truncate(5).unwrap();
    assert_eq!(other.read(0, &mut buf).unwrap(), 5);
    assert_eq!(&buf, b"he\0\0\0");
    assert_eq!(file.write(1022, b"abcde").unwrap(), 5);
    file.truncate(1024).unwrap();
    file.truncate(1027).unwrap();
    assert_eq!(other.read(1022, &mut buf).unwrap(), 5);
    assert_eq!(&buf, b"ab\0\0\0");
    root.unlink("tmp").unwrap();
    println!("init: truncate and zero-fill checks passed");

    {
        let usr = root.create_dir("usr").unwrap();
        let file = usr.create_text("foo").unwrap();
        let data = b"Message from ramfs";
        assert_eq!(file.write(0, data).unwrap(), data.len());
    }
    let foo = open::<Text>("/usr/foo").unwrap();
    let mut buf = [0; 64];
    let n = foo.read(0, &mut buf).unwrap();
    println!("init: reopened /usr/foo: {}", from_utf8(&buf[..n]).unwrap());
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
    let args = [1, 2, 3, 4, 5];
    let sum = server.call(SUM, args).unwrap();
    assert_eq!(sum, 15);
    println!("init: SUM {:?} = {}", args, sum);
    assert_eq!(server.call(999, [0; 5]), Err(Error::InvalidOperation));
    let mut out = [0xaa; 8];
    assert_eq!(
        server.call_buffered(ECHO, [0; 5], b"packet", &mut out[..2]),
        Err(Error::Failed)
    );
    let n = server
        .call_buffered(ECHO, [0; 5], b"packet", &mut out)
        .unwrap();
    assert_eq!(n, 6);
    println!(
        "init: ECHO returned {} bytes: {}",
        n,
        from_utf8(&out[..n]).unwrap()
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
    println!("init: packet tests passed");
}

main! {
    println!("init: starting child");
    static CHILD: &[u8] = include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test");
    spawn_mem(CHILD).unwrap();
    assert_eq!(reap_proc(), 0);

    println!("\nFilesystem Check");
    test_files();

    println!("\nDynamic Object Registry Check");
    test_packets();

    loop { core::hint::spin_loop(); }
}
