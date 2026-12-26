use std::io::{self, Read};
fn main() -> io::Result<()> {
    let mut input = String::new();
    io::stdin()
        .take(1024 * 1024 + 1)
        .read_to_string(&mut input)?;
    println!("{}", canto_bridge::request(&input));
    Ok(())
}
