#![no_std]
#![no_main]

use echo::{ECHO, Echo, PATH, STOP, SUM};
use shared::{daemon, println};

daemon! {
    Echo, PATH, |req| {
        open => { Ok(req.header.object) }
        close => {
            assert_eq!(req.header.session, req.header.object);
            println!("echo: closed");
            Ok(0)
        }
        SUM => {
            assert_eq!(req.header.session, req.header.object);
            Ok(req.header.args.iter().copied().fold(0,usize::wrapping_add))
        }
        ECHO => {
            req.write(req.input)?;
            Ok(req.input.len())
        }
        STOP => { shared::sys::exit(0) }
    }
}
