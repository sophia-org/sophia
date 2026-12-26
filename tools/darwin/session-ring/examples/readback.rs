//! Report the answer only from the two private frames after child exit.
#[path = "../tests/support/display.rs"]
mod display;

use std::io::{self, Read};

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut frame = vec![0; display::FRAME];
    input.read_exact(&mut frame)?;
    let first = display::value(&frame)?;
    input.read_exact(&mut frame)?;
    let last = display::value(&frame)?;
    if input.read(&mut [0])? != 0 {
        return Err(io::Error::other("extra frame data"));
    }
    eprintln!("Display before reauthentication = {first}");
    println!("{last}");
    Ok(())
}
