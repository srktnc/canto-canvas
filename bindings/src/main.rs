use std::io::{self, BufRead, Read, Write};
fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--session") {
        let mut session = canto_bridge::session::Session::default();
        let mut input = io::stdin().lock();
        let mut out = io::stdout().lock();
        loop {
            let mut line = String::new();
            let n = input.by_ref().take(1024 * 1024 + 2).read_line(&mut line)?;
            if n == 0 {
                return Ok(());
            }
            if line.trim_end_matches(['\r', '\n']).len() > 1024 * 1024 {
                return Err(io::Error::other("line exceeds 1 MiB"));
            }
            writeln!(
                out,
                "{}",
                session.request(line.trim_end_matches(['\r', '\n']))
            )?;
            out.flush()?;
        }
    }
    let mut input = String::new();
    io::stdin()
        .take(1024 * 1024 + 1)
        .read_to_string(&mut input)?;
    println!("{}", canto_bridge::request(&input));
    Ok(())
}
