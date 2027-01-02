// SPDX-License-Identifier: MPL-2.0
//! Dish advances one WebTask on HTTPINFO_MODE. Only the host can admit
//! an origin. Requests, handles and partially received bytes are not saved.
use super::*;
use command::Host;
use crysirror_core::service::{HttpMethod, HttpRequest, HttpRequestJob, HttpRequestState};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Web {
    #[serde(skip)]
    queued: Option<HttpRequest>,
    #[serde(skip)]
    job: Option<Box<dyn HttpRequestJob>>,
    data: Vec<u8>,
    done: bool,
    error: bool,
}
impl Web {
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.queued.is_some()
    }
    pub fn valid(&self) -> bool {
        self.data.len() < memory::MAX && !(self.error && self.done)
    }
    fn request(&mut self, url: String, body: Vec<u8>) -> i32 {
        if self.busy() || self.done {
            return -1;
        }
        let mut headers = Vec::new();
        let method = if body.is_empty() {
            HttpMethod::Get
        } else {
            headers.push((
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            ));
            HttpMethod::Post
        };
        self.error = false;
        self.queued = Some(HttpRequest {
            url,
            method,
            headers,
            body,
            response_limit: (memory::MAX - 1) as u32,
            timeout_ms: 30000,
        });
        0
    }
    fn poll(&mut self, h: &mut Host) -> i32 {
        if let Some(r) = self.queued.take() {
            self.data.clear();
            match h.h.begin_http(h.id, r) {
                Ok(job) if job.client() == h.id => self.job = Some(job),
                _ => self.error = true,
            }
        }
        if let Some(mut job) = self.job.take() {
            match job.poll() {
                Ok(HttpRequestState::Pending) => {
                    self.job = Some(job);
                    return 4;
                }
                Ok(HttpRequestState::Ready(response)) if response.body.len() < memory::MAX => {
                    self.data = response.body;
                    self.done = true;
                    if !self.data.is_empty() {
                        return 4;
                    }
                }
                _ => self.error = true,
            }
        }
        if self.error {
            -1
        } else if std::mem::take(&mut self.done) {
            5
        } else {
            1
        }
    }
}
impl Machine {
    pub(super) fn web_command(
        &mut self,
        p: &Program,
        h: &mut Host,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        if k == 0x4b {
            let args = self.args(p, Some(h), s, false, 0)?;
            let url = string(&args, 0)?;
            let body = match args.get(1) {
                None | Some(V::Omitted) => vec![],
                _ => value::encoded(&string(&args, 1)?, p.utf8),
            };
            self.stat = self.web.request(url, body);
            return Ok(());
        }
        let slot @ (id, at) = self.operand(p, h, s)?;
        let key = arg(&self.tail_args(p, h, s)?, 0, 0);
        let value = match key {
            0 => V::I(self.web.poll(h)),
            1 => V::I(self.web.data.len() as i32),
            16 => {
                if !matches!(self.vars[id].cells[at], V::S(_)) {
                    self.set(id, at, vec![V::S(String::new())])?;
                }
                let mut bytes = self.web.data.clone();
                bytes.push(0);
                self.commit_block(slot, bytes, p.utf8)?;
                self.web.data.clear();
                return Ok(());
            }
            17 if self.web.error => V::S("HTTP request denied or failed".into()),
            n if n & 16 != 0 => V::S(String::new()),
            _ => V::I(0),
        };
        self.set(id, at, vec![value])
    }
}
