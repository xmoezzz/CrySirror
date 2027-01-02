// SPDX-License-Identifier: MPL-2.0
//! Receiver 19, Linux console profile. A suspended statement owns its
//! temporary buffer until the VM installs the completed transfer.
use super::*;
use crysirror_core::service::{LocalTcpEndpoint, TcpRole};
use memory::Slot;
use std::ops::Range;

type Endpoint = Box<dyn LocalTcpEndpoint>;
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Sockets {
    // The console dispatcher uses retained argument registers for
    // sockreadbyte and sockputc. They belong to this VM only.
    p2: i32,
    p3: i32,
    #[serde(skip)]
    streams: BTreeMap<i32, Endpoint>,
    #[serde(skip)]
    listeners: BTreeMap<i32, Endpoint>,
    #[serde(skip)]
    pending: Option<(i32, Transfer)>,
}
enum Transfer {
    Open,
    Byte,
    Send(Vec<u8>, bool),
    Read {
        dst: Slot,
        bytes: Vec<u8>,
        range: Range<usize>,
        received: usize,
        binary: bool,
        flags: i32,
    },
}
const PEEK: i32 = 2;
const DONTWAIT: i32 = 64;
const WAITALL: i32 = 256;
const BAD_FD: i32 = 9;
const AGAIN: i32 = 11;
impl Sockets {
    pub fn active(&self) -> bool {
        self.waiting() || !self.streams.is_empty() || !self.listeners.is_empty()
    }
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }
    fn admit(&mut self, h: &mut command::Host, id: i32, port: i32, role: TcpRole) -> Result<i32> {
        let denied = if role == TcpRole::Listen { -3 } else { -4 };
        let Ok(port) = u16::try_from(port) else {
            return Ok(denied);
        };
        let Ok(endpoint) = h.h.begin_local_tcp(h.id, port, role) else {
            return Ok(denied);
        };
        ensure!(endpoint.client() == h.id, "foreign TCP endpoint");
        match role {
            TcpRole::Connect => {
                self.streams.insert(id, endpoint);
                self.pending = Some((id, Transfer::Open));
            }
            TcpRole::Listen => {
                self.listeners.insert(id, endpoint);
            }
        }
        Ok(0)
    }
    fn accept(&mut self, id: i32) -> i32 {
        let Some(mut listener) = self.listeners.remove(&id) else {
            return -2;
        };
        match listener.poll_connected() {
            Ok(false) => {
                self.listeners.insert(id, listener);
                -1
            }
            Ok(true) => {
                self.streams.insert(id, listener);
                0
            }
            Err(_) => -5,
        }
    }
}

impl Machine {
    pub(super) fn socket_command(
        &mut self,
        p: &Program,
        h: &mut command::Host,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        ensure!(
            self.modules.depth == 0,
            "socket command in expression function"
        );
        let slot = if matches!(k, 0x63..=0x68 | 0x6a) {
            Some(self.operand(p, h, s)?)
        } else {
            None
        };
        let args = if slot.is_some() {
            self.tail_args(p, h, s)?
        } else {
            self.args(p, Some(h), s, false, 0)?
        };
        let a = |i| arg(&args, i, 0);
        let id = match k {
            0x62 => self.sockets.p2,
            0x63..=0x65 => a(1),
            0x66 | 0x67 | 0x6a => a(2),
            0x69 => self.sockets.p3,
            _ => a(0),
        };
        // Validate before indexing the fixed 32-slot guest table.
        ensure!((0..32).contains(&id), GuestFault(3, "invalid socket slot"));
        let sock = &mut self.sockets;
        match k {
            0x60 => sock.p3 = a(2),
            0x63..=0x67 | 0x6a => {
                sock.p2 = a(0);
                sock.p3 = a(1);
            }
            0x68 => sock.p2 = a(0),
            0x69 | 0x6b => sock.p2 = a(1),
            _ => {}
        }
        match k {
            0x60 => {
                self.stat = if string(&args, 1)? == "127.0.0.1" {
                    sock.admit(h, id, a(2), TcpRole::Connect)?
                } else {
                    -4
                };
            }
            0x61 => {
                sock.listeners.remove(&id);
                sock.streams.remove(&id);
                self.stat = 0;
            }
            0x62 => sock.pending = Some((id, Transfer::Byte)),
            0x6b => self.stat = sock.admit(h, id, a(1), TcpRole::Listen)?,
            0x6c => self.stat = sock.accept(id),
            0x69 => sock.pending = Some((id, Transfer::Send(vec![a(0) as u8], false))),
            _ => {
                let (var, at) = slot.context("missing socket buffer")?;
                // Only sockputb uses the indexed pointer. The other buffer
                // commands use the base of the variable in this profile.
                let dst = (var, if k == 0x6a { at } else { 0 });
                let mut bytes = self.block(dst, p.utf8)?;
                let op = if k == 0x68 {
                    bytes.truncate(bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len()));
                    Transfer::Send(bytes, false)
                } else {
                    let binary = matches!(k, 0x66 | 0x67 | 0x6a);
                    let (offset, count) = if binary {
                        (a(0), if a(1) == 0 { 64 } else { a(1) })
                    } else {
                        (0, a(0))
                    };
                    let range = memory::span(offset, usize::try_from(count)?, bytes.len())?;
                    if k == 0x6a {
                        Transfer::Send(bytes[range].to_vec(), true)
                    } else {
                        // 64 shares the 65 argument layout in hsp3ext_sock.
                        let flags = match k {
                            0x64 | 0x65 => a(2),
                            0x67 => a(3),
                            _ => 0,
                        };
                        ensure!(
                            flags & !(PEEK | DONTWAIT | WAITALL) == 0,
                            "unsupported receive flags"
                        );
                        if !binary {
                            bytes[range.clone()].fill(0);
                        }
                        Transfer::Read {
                            dst,
                            bytes,
                            range,
                            received: 0,
                            binary,
                            flags,
                        }
                    }
                };
                self.sockets.pending = Some((id, op));
            }
        }
        self.poll_socket(p.utf8)?;
        Ok(())
    }
    pub(super) fn poll_socket(&mut self, utf8: bool) -> Result<bool> {
        let Some((id, mut op)) = self.sockets.pending.take() else {
            return Ok(true);
        };
        let stream = self.sockets.streams.get_mut(&id);
        let result = match &mut op {
            Transfer::Open => match stream.context("missing socket job")?.poll_connected() {
                Ok(false) => None,
                Ok(true) => Some(0),
                Err(_) => {
                    self.sockets.streams.remove(&id);
                    Some(-4)
                }
            },
            Transfer::Byte => {
                let mut byte = [0];
                match stream.map(|s| s.receive(&mut byte, false)) {
                    Some(Ok(None)) => None,
                    Some(Ok(Some(0))) => Some(-1),
                    Some(Ok(Some(1))) => Some(i32::from(byte[0] as i8)),
                    _ => Some(-2),
                }
            }
            Transfer::Send(data, binary) => match stream.map(|s| s.send(data)) {
                Some(Ok(None)) => None,
                Some(Ok(Some(n))) if n <= data.len() => Some(if *binary { -(n as i32) } else { 0 }),
                _ => Some(if *binary { 0 } else { BAD_FD }),
            },
            Transfer::Read {
                dst,
                bytes,
                range,
                received,
                binary,
                flags,
            } => {
                let peek = *flags & PEEK != 0;
                let start = range.start + *received;
                let slice = &mut bytes[start..range.end];
                let status = if slice.is_empty() && stream.is_some() {
                    Some(Ok(Some(0)))
                } else {
                    stream.map(|s| s.receive(slice, peek))
                };
                let done = match status {
                    Some(Ok(None)) if *flags & DONTWAIT == 0 => None,
                    Some(Ok(None)) => Some(AGAIN),
                    Some(Ok(Some(n))) => {
                        ensure!(n <= range.end - start, "invalid socket read length");
                        *received += n;
                        if n != 0
                            && *received < range.len()
                            && *flags & WAITALL != 0
                            && *flags & DONTWAIT == 0
                            && !peek
                        {
                            None
                        } else {
                            Some(if *binary { -(*received as i32) } else { 0 })
                        }
                    }
                    _ => Some(BAD_FD),
                };
                if done.is_some() {
                    self.commit_block(*dst, std::mem::take(bytes), utf8)?;
                }
                done
            }
        };
        if let Some(stat) = result {
            self.stat = stat;
            Ok(true)
        } else {
            self.sockets.pending = Some((id, op));
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Segmented(u8);
    impl LocalTcpEndpoint for Segmented {
        fn client(&self) -> ClientId {
            ClientId(1)
        }
        fn poll_connected(&mut self) -> crysirror_core::Result<bool> {
            Ok(true)
        }
        fn receive(&mut self, out: &mut [u8], peek: bool) -> crysirror_core::Result<Option<usize>> {
            assert!(!peek);
            self.0 += 1;
            match self.0 {
                1 => {
                    out[0] = 65;
                    Ok(Some(1))
                }
                2 => Ok(None),
                3 => {
                    out.copy_from_slice(&[0, 66]);
                    Ok(Some(2))
                }
                _ => Ok(Some(0)),
            }
        }
        fn send(&mut self, _: &[u8]) -> crysirror_core::Result<Option<usize>> {
            unreachable!()
        }
    }
    #[test]
    fn fragmented_waitall_commits_once_and_eof_is_distinct_from_pending() -> Result<()> {
        let mut m = Machine::new(&Config {
            entry: "start.ax".into(),
            canvas: [320, 240],
        });
        m.vars.push(Array::default());
        m.cells = 1;
        m.set(0, 0, vec![V::I(7)])?;
        m.sockets.streams.insert(0, Box::new(Segmented(0)));
        m.sockets.pending = Some((
            0,
            Transfer::Read {
                dst: (0, 0),
                bytes: m.block((0, 0), true)?,
                range: 1..4,
                received: 0,
                binary: true,
                flags: WAITALL,
            },
        ));
        for _ in 0..2 {
            assert!(!m.poll_socket(true)?);
            assert_eq!(m.vars[0].cells[0], V::I(7));
        }
        assert!(m.poll_socket(true)?);
        assert_eq!(m.block((0, 0), true)?, [7, 65, 0, 66]);
        assert_eq!(m.stat, -3);
        assert!(m.sockets.active());
        m.sockets.pending = Some((0, Transfer::Byte));
        assert!(m.poll_socket(true)?);
        assert_eq!(m.stat, -1);
        Ok(())
    }
}
