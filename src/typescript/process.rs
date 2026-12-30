//! TypeScript's own program, asked over its standard input and output the way its npm package does. Every message is
//! `MessagePack`'s list of three: the type of the message, the method's name, and JSON; files come back as bytes.

use crate::programs::quiet;
use anyhow::{Context as _, Result, bail};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cell::{Cell, RefCell};
use std::io::{BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::{Arc, Mutex};

const LIST_OF_THREE: u8 = 0x93;
const BYTES_8: u8 = 0xc4;
const BYTES_16: u8 = 0xc5;
const BYTES_32: u8 = 0xc6;

const REQUEST: u8 = 1;
const RESPONSE: u8 = 4;
const PROBLEM: u8 = 5;

pub struct Process {
    child: Arc<Mutex<Child>>,
    pipes: RefCell<(ChildStdin, BufReader<ChildStdout>)>,
    is_broken: Cell<bool>,
}

impl Process {
    pub fn start(program: &Path, root: &Path) -> Result<Self> {
        let mut child = quiet(program)
            .arg("--api")
            .arg("--cwd")
            .arg(root)
            .arg(format!("--useCaseSensitiveFileNames={}", is_case_sensitive(root)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("TypeScript can't be started: {}", program.display()))?;

        let input = child.stdin.take().context("TypeScript has no input")?;
        let output = child.stdout.take().context("TypeScript has no output")?;

        Ok(Self {
            child: Arc::new(Mutex::new(child)),
            pipes: RefCell::new((input, BufReader::with_capacity(1 << 16, output))),
            is_broken: Cell::new(false),
        })
    }

    /// Nothing more can be asked: it ended, or what it says makes no sense.
    pub fn is_broken(&self) -> bool {
        self.is_broken.get()
    }

    pub fn ask<T: DeserializeOwned>(&self, method: &str, question: &impl Serialize) -> Result<T> {
        let answer = self.ask_bytes(method, question)?;
        let answer = if answer.is_empty() { b"null" } else { answer.as_slice() };
        serde_json::from_slice(answer).with_context(|| format!("TypeScript's answer to {method}"))
    }

    pub fn ask_bytes(&self, method: &str, question: &impl Serialize) -> Result<Vec<u8>> {
        let question = serde_json::to_vec(question)?;

        let (kind, answer) = self.exchange(method, &question).inspect_err(|_| self.is_broken.set(true))?;

        if kind == PROBLEM {
            bail!("{}", String::from_utf8_lossy(&answer));
        }

        Ok(answer)
    }

    fn exchange(&self, method: &str, question: &[u8]) -> Result<(u8, Vec<u8>)> {
        let (input, output) = &mut *self.pipes.borrow_mut();
        let mut message = vec![LIST_OF_THREE, REQUEST];
        write_bytes(&mut message, method.as_bytes())?;
        write_bytes(&mut message, question)?;
        input.write_all(&message).context("TypeScript stopped")?;

        let [list, kind] = read(output)?;
        let answered = read_bytes(output)?;
        let answer = read_bytes(output)?;

        if list != LIST_OF_THREE || ![RESPONSE, PROBLEM].contains(&kind) || answered != method.as_bytes() {
            bail!("TypeScript answered something else than {method}");
        }

        Ok((kind, answer))
    }

    /// To end it from another thread.
    pub fn program(&self) -> Arc<Mutex<Child>> {
        self.child.clone()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap();

        if let Err(error) = child.kill().and_then(|()| child.wait()) {
            eprintln!("TypeScript can't be stopped: {error}");
        }
    }
}

fn write_bytes(message: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
    message.push(BYTES_32);
    message.extend(u32::try_from(bytes.len())?.to_be_bytes());
    message.extend(bytes);
    Ok(())
}

fn read<const LEN: usize>(output: &mut BufReader<ChildStdout>) -> Result<[u8; LEN]> {
    let mut bytes = [0; LEN];
    output.read_exact(&mut bytes).context("TypeScript stopped")?;
    Ok(bytes)
}

fn read_bytes(output: &mut BufReader<ChildStdout>) -> Result<Vec<u8>> {
    let [kind] = read(output)?;

    let len = match kind {
        BYTES_8 => u32::from(u8::from_be_bytes(read(output)?)),
        BYTES_16 => u32::from(u16::from_be_bytes(read(output)?)),
        BYTES_32 => u32::from_be_bytes(read(output)?),
        _ => bail!("TypeScript sent something else than bytes"),
    };

    let mut bytes = vec![0; len as usize];
    output.read_exact(&mut bytes).context("TypeScript stopped")?;
    Ok(bytes)
}

/// Whether the folder is another one, or none, with its letters in the other case.
fn is_case_sensitive(folder: &Path) -> bool {
    let path = folder.to_string_lossy();

    let swapped: String = path
        .chars()
        .map(|letter| {
            if letter.is_ascii_uppercase() {
                letter.to_ascii_lowercase()
            } else {
                letter.to_ascii_uppercase()
            }
        })
        .collect();

    !Path::new(&swapped).exists()
}
