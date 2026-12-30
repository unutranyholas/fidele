//! The little of HTTP that programs of this computer need: one request on each connection, and its answer.
//!
//! Heads are read by `httparse`, which `ureq` brings anyway. A framework would bring a runtime, and `tiny_http` keeps
//! threads waiting on connections that stay open, also after its server is dropped.

use anyhow::{Context as _, Result, ensure};
use httparse::Status;
use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const LONGEST_HEAD: u64 = 64 * 1024;

const MOST_HEADERS: usize = 64;

/// For one read or write: a program of this computer is never that slow.
const PATIENCE: Duration = Duration::from_secs(5);

/// Between tries to take a connection when the system has none to give.
const PAUSE: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub host: Option<String>,
    pub origin: Option<String>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    pub fn empty(status: u16) -> Self {
        Self { status, content_type: "text/plain", body: Vec::new() }
    }
}

/// Answers until it is dropped, which waits for answers that were begun and for nothing else.
pub struct Listening {
    port: u16,
    is_stopping: Arc<AtomicBool>,
    accepting: Vec<(SocketAddr, JoinHandle<()>)>,
}

/// On a free port.
pub fn listen(answer: impl Fn(&Request) -> Response + Send + Sync + 'static) -> Result<Listening> {
    let listeners = on_one_port()?;
    let port = listeners.first().context("nothing listens")?.local_addr()?.port();
    let is_stopping = Arc::new(AtomicBool::new(false));
    let answer = Arc::new(answer);
    let mut accepting = Vec::new();

    for listener in listeners {
        let (is_over, answer) = (is_stopping.clone(), answer.clone());
        let address = listener.local_addr()?;
        accepting.push((address, std::thread::spawn(move || accept(&listener, &is_over, &*answer))));
    }

    Ok(Listening { port, is_stopping, accepting })
}

/// `localhost` is two addresses, and programs try them in their own order: a port taken at one of them only could be
/// another server's at the other.
fn on_one_port() -> std::io::Result<Vec<TcpListener>> {
    loop {
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;

        match TcpListener::bind((Ipv6Addr::LOCALHOST, first.local_addr()?.port())) {
            Ok(second) => return Ok(vec![first, second]),
            Err(error) if error.kind() == ErrorKind::AddrInUse => {}
            // A computer without IPv6.
            Err(_) => return Ok(vec![first]),
        }
    }
}

impl Listening {
    pub fn url(&self) -> String {
        format!("http://localhost:{}", self.port)
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.is_stopping.store(true, Ordering::Release);

        for (address, accepting) in self.accepting.drain(..) {
            // The thread waits for a connection: this one wakes it up.
            let is_woken = TcpStream::connect_timeout(&address, PATIENCE).is_ok();

            if is_woken && accepting.join().is_err() {
                eprintln!("An answer to a local program failed");
            }
        }
    }
}

fn accept(listener: &TcpListener, is_stopping: &AtomicBool, answer: &(impl Fn(&Request) -> Response + Sync)) {
    let open: Mutex<BTreeMap<SocketAddr, TcpStream>> = Mutex::default();

    std::thread::scope(|scope| {
        for connection in listener.incoming() {
            if is_stopping.load(Ordering::Acquire) {
                break;
            }

            let begun = connection.and_then(|stream| {
                let from = stream.peer_addr()?;
                open.lock().unwrap().insert(from, stream.try_clone()?);
                Ok((stream, from))
            });

            match begun {
                Ok((stream, from)) => {
                    let open = &open;

                    scope.spawn(move || {
                        if let Err(error) = converse(&stream, answer) {
                            eprintln!("A local program wasn't answered: {error:#}");
                        }

                        open.lock().unwrap().remove(&from);
                    });
                }
                Err(error) => {
                    eprintln!("A connection wasn't taken: {error}");
                    std::thread::park_timeout(PAUSE);
                }
            }
        }

        // A connection that says nothing would hold its thread, and the drop with it.
        for stream in open.lock().unwrap().values() {
            // korsai-ignore[silent-error]: one that is closed already holds nobody
            _ = stream.shutdown(Shutdown::Read);
        }
    });
}

fn converse(stream: &TcpStream, answer: impl Fn(&Request) -> Response) -> Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut reader = BufReader::new(stream);
    let head = head_in(&mut reader)?;

    if head.is_empty() {
        return Ok(());
    }

    let response = match request_in(&head, &mut reader, stream) {
        Ok(request) => answer(&request),
        Err(error) => {
            eprintln!("A local program asked wrongly: {error:#}");
            Response::empty(400)
        }
    };

    send(stream, &response)
}

/// Everything before the body; nothing when the other side only connected.
fn head_in(reader: &mut BufReader<&TcpStream>) -> Result<Vec<u8>> {
    let mut head = Vec::new();
    let mut limited = reader.take(LONGEST_HEAD);

    while !head.ends_with(b"\r\n\r\n") {
        if limited.read_until(b'\n', &mut head)? == 0 {
            ensure!(head.is_empty(), "the request has no end");
            break;
        }
    }

    Ok(head)
}

fn request_in(head: &[u8], reader: &mut BufReader<&TcpStream>, mut stream: &TcpStream) -> Result<Request> {
    let mut headers = [httparse::EMPTY_HEADER; MOST_HEADERS];
    let mut parsed = httparse::Request::new(&mut headers);
    ensure!(matches!(parsed.parse(head)?, Status::Complete(_)), "the request has no end");

    let header = |name: &str| {
        let found = parsed.headers.iter().find(|header| header.name.eq_ignore_ascii_case(name));
        found.map(|header| String::from_utf8_lossy(header.value).into_owned())
    };

    ensure!(header("transfer-encoding").is_none(), "a body has to come with its length");
    let length: u64 = header("content-length").map_or(Ok(0), |length| length.parse())?;

    // curl asks before it sends a long body, and waits a second for this.
    if header("expect").is_some() {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }

    let mut body = Vec::new();
    reader.take(length).read_to_end(&mut body)?;
    ensure!(body.len() as u64 == length, "the body ended early");

    Ok(Request {
        method: parsed.method.context("no method")?.to_owned(),
        path: parsed.path.context("no path")?.split('?').next().unwrap_or_default().to_owned(),
        host: header("host"),
        origin: header("origin"),
        body,
    })
}

fn send(mut stream: &TcpStream, Response { status, content_type, body }: &Response) -> Result<()> {
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Bad Request",
    };

    let length = body.len();

    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    );

    stream.write_all(&[head.as_bytes(), body].concat())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{PATIENCE, Response, listen};
    use std::io::{ErrorKind, Read as _, Write as _};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::Instant;

    fn connect(url: &str) -> anyhow::Result<TcpStream> {
        Ok(TcpStream::connect(url.trim_start_matches("http://"))?)
    }

    #[test]
    fn a_drop_ends_connections_that_say_nothing_and_lets_go_of_what_answers() -> anyhow::Result<()> {
        let service = Arc::new(());
        let held = service.clone();

        let listening = listen(move |_| {
            assert!(Arc::strong_count(&held) > 1);
            Response::empty(200)
        })?;

        let url = listening.url();
        let mut silent = connect(&url)?;
        let mut halfway = connect(&url)?;
        halfway.write_all(b"POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\n")?;
        // An answer to a later connection says that the earlier ones were taken.
        assert_eq!(ureq::get(&url).call()?.status(), 200);

        // Windows doesn't wake a read when its connection is shut: there it ends with its own patience.
        let longest = if cfg!(windows) { PATIENCE * 2 } else { PATIENCE };
        // korsai-ignore[time-in-test]: tells a drop at once from one that waits until patience is over
        let start = Instant::now();
        drop(listening);
        assert!(start.elapsed() < longest, "{:?}", start.elapsed());
        let ended = silent.read(&mut [0]);
        // Windows resets a connection that is closed while something waits on it.
        let is_reset = ended.as_ref().is_err_and(|error| error.kind() == ErrorKind::ConnectionReset);
        assert!(is_reset || matches!(ended, Ok(0)), "{ended:?}");
        assert_eq!(Arc::strong_count(&service), 1);
        Ok(())
    }

    #[test]
    fn a_long_body_is_asked_for_before_it_is_sent() -> anyhow::Result<()> {
        let listening = listen(|request| Response { body: request.body.clone(), ..Response::empty(200) })?;
        let mut stream = connect(&listening.url())?;
        stream.write_all(b"POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n")?;
        let mut go_on = [0; 25];
        stream.read_exact(&mut go_on)?;
        assert_eq!(&go_on, b"HTTP/1.1 100 Continue\r\n\r\n");

        stream.write_all(b"hi")?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        assert!(answer.starts_with("HTTP/1.1 200 OK\r\n") && answer.ends_with("\r\n\r\nhi"), "{answer}");
        Ok(())
    }
}
