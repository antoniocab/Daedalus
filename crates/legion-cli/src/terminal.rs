//! Thin local PTY client. Only the controlling terminal supplies keystrokes.
//! The grant is read separately from stdin and is never sent to the shell.
use anyhow::{Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use legion_client::unix::Live;
use legion_protocol::{
    Command, Reply,
    terminal::{CHUNK, TerminalOp},
};
use rustix::termios::{self, OptionalActions, SpecialCodeIndex, Termios};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
};
struct Console {
    tty: File,
    original: Termios,
}
impl Drop for Console {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(&self.tty, OptionalActions::Now, &self.original);
    }
}
fn dimensions(tty: &File) -> Result<(u16, u16)> {
    let size = termios::tcgetwinsize(tty)?;
    Ok((size.ws_row.clamp(1, 1000), size.ws_col.clamp(1, 1000)))
}
pub fn run(mut client: Live, shell: Option<String>) -> Result<()> {
    use TerminalOp::*;
    let tty = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    let original = termios::tcgetattr(&tty)?;
    let mut console = Console { tty, original };
    let project = client.project();
    let mut call = |operation| client.call(Command::Terminal { project, operation });
    let (mut rows, mut cols) = dimensions(&console.tty)?;
    let Reply::TerminalOpened {
        project: p,
        id,
        cwd,
        branch,
        shell,
        ..
    } = call(Open { shell, rows, cols })?
    else {
        bail!("Respuesta de terminal incompatible")
    };
    ensure!(p == project, "Proyecto de terminal incorrecto");
    writeln!(
        console.tty,
        "{} · {} · {} · Ctrl+] para cerrar",
        cwd.escape_default(),
        branch.as_deref().unwrap_or("—"),
        shell
    )?;
    let mut raw = console.original.clone();
    raw.make_raw();
    raw.special_codes[SpecialCodeIndex::VMIN] = 0;
    raw.special_codes[SpecialCodeIndex::VTIME] = 0;
    termios::tcsetattr(&console.tty, OptionalActions::Now, &raw)?;
    let ack = |reply: Reply| -> Result<()> {
        ensure!(
            matches!(reply,Reply::TerminalAck{project:p,id:i} if p==project && i==id),
            "Sesión de terminal incorrecta"
        );
        Ok(())
    };
    let mut buf = [0; CHUNK];
    loop {
        let now = dimensions(&console.tty)?;
        if now != (rows, cols) {
            (rows, cols) = now;
            ack(call(Resize { id, rows, cols })?)?;
        }
        let count = console.tty.read(&mut buf)?;
        if buf[..count].contains(&0x1d) {
            break;
        }
        if count > 0 {
            ack(call(Write {
                id,
                bytes: STANDARD.encode(&buf[..count]),
            })?)?;
        }
        let Reply::TerminalData {
            project: p,
            id: i,
            bytes,
            exit,
        } = call(Read { id })?
        else {
            bail!("Respuesta de terminal incompatible")
        };
        ensure!(p == project && i == id, "Sesión de terminal incorrecta");
        console.tty.write_all(&STANDARD.decode(bytes)?)?;
        if let Some(code) = exit {
            write!(console.tty, "\r\nShell finalizada · {code}\r\n")?;
            break;
        }
    }
    ack(call(Close { id })?)
}
