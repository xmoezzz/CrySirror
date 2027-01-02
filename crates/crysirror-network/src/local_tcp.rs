// SPDX-License-Identifier: MPL-2.0
//! Single-use listeners and bounded connection attempts on IPv4 localhost.
use crysirror_core::{
    Error, Result,
    service::{LocalTcpEndpoint, TcpRole},
    state::ClientId,
};
use crysirror_tasks::{Task, TaskPool};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::Duration,
};

enum State {
    Connecting(Task<TcpStream>),
    Listening(TcpListener),
    Connected(TcpStream),
}
struct Endpoint(ClientId, State);
fn poll<T>(r: io::Result<T>) -> Result<Option<T>> {
    match r {
        Ok(value) => Ok(Some(value)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(Error::Io(e.to_string())),
    }
}

/// The host checks the exact client, direction and port before admission.
pub fn begin(
    pool: &TaskPool,
    client: ClientId,
    port: u16,
    role: TcpRole,
) -> Result<Box<dyn LocalTcpEndpoint>> {
    if port == 0 {
        return Err(Error::Invalid("missing TCP port"));
    }
    let address = (Ipv4Addr::LOCALHOST, port);
    let state = match role {
        TcpRole::Listen => {
            let listener = TcpListener::bind(address).map_err(|e| Error::Io(e.to_string()))?;
            listener
                .set_nonblocking(true)
                .map_err(|e| Error::Io(e.to_string()))?;
            State::Listening(listener)
        }
        TcpRole::Connect => State::Connecting(
            pool.spawn(move |cancel| {
                cancel.check()?;
                let stream = TcpStream::connect_timeout(&address.into(), Duration::from_secs(2))?;
                cancel.check()?;
                Ok(stream)
            })
            .map_err(|_| Error::Limit("TCP task admission"))?,
        ),
    };
    Ok(Box::new(Endpoint(client, state)))
}
impl Endpoint {
    fn stream(&mut self) -> Result<&mut TcpStream> {
        match &mut self.1 {
            State::Connected(s) => Ok(s),
            _ => Err(Error::Invalid("TCP stream not connected")),
        }
    }
}
impl LocalTcpEndpoint for Endpoint {
    fn client(&self) -> ClientId {
        self.0
    }
    fn poll_connected(&mut self) -> Result<bool> {
        let s = match &mut self.1 {
            State::Connected(_) => return Ok(true),
            State::Connecting(task) => task
                .try_take()
                .map_err(|_| Error::Io("TCP connection failed".into()))?,
            State::Listening(listener) => poll(listener.accept())?.map(|(s, _)| s),
        };
        let Some(s) = s else {
            return Ok(false);
        };
        s.set_nonblocking(true)
            .map_err(|e| Error::Io(e.to_string()))?;
        self.1 = State::Connected(s);
        Ok(true)
    }
    fn receive(&mut self, buffer: &mut [u8], peek: bool) -> Result<Option<usize>> {
        let s = self.stream()?;
        poll(if peek { s.peek(buffer) } else { s.read(buffer) })
    }
    fn send(&mut self, bytes: &[u8]) -> Result<Option<usize>> {
        poll(self.stream()?.write(bytes))
    }
}
