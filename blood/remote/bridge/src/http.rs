use std::sync::OnceLock;
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, Method, Response, StatusCode, Url};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use crate::address::{check_cover_url, CoverRefusal};
use crate::blob::{bytes, bytes_mut, text, Blob};
use crate::clients::{client, Kind};

pub const READY: i32 = 0;
pub const PENDING: i32 = -1;
pub const INVALID: i32 = -2;
pub const CONNECT: i32 = -3;
pub const REDIRECT: i32 = -4;
pub const FAILED: i32 = -5;
pub const NOT_HTTPS: i32 = -6;
pub const NO_HOST: i32 = -7;
pub const NOT_PUBLIC: i32 = -8;

const SECRET_HEADERS: [&str; 5] = [
    "authorization",
    "cookie",
    "x-api-key",
    "x-adp-token",
    "x-adp-signature",
];

const REQUEST_DIED: &str = "the request ended early";

const CHUNKS_AHEAD: usize = 4;

type Chunk = reqwest::Result<Option<Bytes>>;

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    url: Url,
    length: Option<u64>,
}

impl Reply {
    fn of(response: &Response) -> Self {
        Self {
            status: response.status(),
            headers: response.headers().clone(),
            url: response.url().clone(),
            length: response.content_length(),
        }
    }
}

enum State {
    Preparing {
        client: Client,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
    },
    Sending {
        reply: oneshot::Receiver<reqwest::Result<Reply>>,
        chunks: mpsc::Receiver<Chunk>,
    },
    Open {
        reply: Reply,
        chunks: mpsc::Receiver<Chunk>,
        rest: Bytes,
    },
    Failed(i32, String),
    Between,
}

pub struct Http(State, Option<AbortHandle>);

impl Drop for Http {
    fn drop(&mut self) {
        if let Some(task) = &self.1 {
            task.abort();
        }
    }
}

async fn fetch(
    request: reqwest::RequestBuilder,
    reply: oneshot::Sender<reqwest::Result<Reply>>,
    chunks: mpsc::Sender<Chunk>,
) {
    let mut response = match request.send().await {
        Ok(response) => response,
        Err(error) => {
            reply.send(Err(error)).ok();
            return;
        }
    };
    reply.send(Ok(Reply::of(&response))).ok();
    loop {
        let chunk = response.chunk().await;
        let more = matches!(chunk, Ok(Some(_)));
        if chunks.send(chunk).await.is_err() || !more {
            return;
        }
    }
}

fn runtime() -> Option<&'static Runtime> {
    static RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("abb-remote")
                .enable_all()
                .build()
                .ok()
        })
        .as_ref()
}

fn category(error: &reqwest::Error) -> i32 {
    if error.is_builder() {
        INVALID
    } else if error.is_redirect() {
        REDIRECT
    } else if error.is_connect() {
        CONNECT
    } else {
        FAILED
    }
}

impl State {
    fn failed(error: reqwest::Error) -> Self {
        Self::Failed(category(&error), error.without_url().to_string())
    }

    fn reply(&self) -> Option<&Reply> {
        match self {
            Self::Open { reply, .. } => Some(reply),
            _ => None,
        }
    }
}

impl Http {
    pub(crate) fn prepare(client: Client, method: Method, url: Url) -> Self {
        let headers = HeaderMap::new();
        let state = State::Preparing {
            client,
            method,
            url,
            headers,
            body: None,
        };
        Self(state, None)
    }

    pub(crate) fn header(&mut self, name: &str, value: &[u8]) -> bool {
        let State::Preparing { headers, .. } = &mut self.0 else {
            return false;
        };
        let (Ok(name), Ok(mut value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_bytes(value),
        ) else {
            return false;
        };
        value.set_sensitive(SECRET_HEADERS.contains(&name.as_str()));
        headers.insert(name, value);
        true
    }

    pub(crate) fn send(&mut self, timeout_ms: u64) {
        let State::Preparing {
            client,
            method,
            url,
            headers,
            body,
        } = std::mem::replace(&mut self.0, State::Between)
        else {
            return;
        };
        let mut request = client.request(method, url).headers(headers);
        if let Some(body) = body {
            request = request.body(body);
        }
        if timeout_ms > 0 {
            request = request.timeout(Duration::from_millis(timeout_ms));
        }
        let Some(runtime) = runtime() else {
            return;
        };
        let (reply_to, reply) = oneshot::channel();
        let (chunks_to, chunks) = mpsc::channel(CHUNKS_AHEAD);
        let task = runtime.spawn(fetch(request, reply_to, chunks_to));
        self.1 = Some(task.abort_handle());
        self.0 = State::Sending { reply, chunks };
    }

    pub(crate) fn wait(&mut self, wait_ms: u64) -> i32 {
        let Some(runtime) = runtime() else {
            return FAILED;
        };
        let State::Sending { reply, .. } = &mut self.0 else {
            return match &self.0 {
                State::Open { .. } => READY,
                State::Failed(code, _) => *code,
                _ => INVALID,
            };
        };
        let limit = Duration::from_millis(wait_ms);
        let Ok(reply) = runtime.block_on(async { tokio::time::timeout(limit, reply).await }) else {
            return PENDING;
        };
        let State::Sending { chunks, .. } = std::mem::replace(&mut self.0, State::Between) else {
            return INVALID;
        };
        self.0 = match reply {
            Ok(Ok(reply)) => State::Open {
                reply,
                chunks,
                rest: Bytes::new(),
            },
            Ok(Err(error)) => State::failed(error),
            Err(_) => State::Failed(FAILED, REQUEST_DIED.to_string()),
        };
        self.wait(0)
    }

    pub(crate) fn read(&mut self, out: &mut [u8], wait_ms: u64) -> i64 {
        let Some(runtime) = runtime() else {
            return FAILED.into();
        };
        loop {
            let State::Open { chunks, rest, .. } = &mut self.0 else {
                return match &self.0 {
                    State::Failed(code, _) => (*code).into(),
                    _ => INVALID.into(),
                };
            };
            if !rest.is_empty() {
                let n = rest.len().min(out.len());
                out[..n].copy_from_slice(&rest.split_to(n));
                return n as i64;
            }
            let limit = Duration::from_millis(wait_ms);
            match runtime.block_on(async { tokio::time::timeout(limit, chunks.recv()).await }) {
                Err(_) => return PENDING.into(),
                Ok(Some(Ok(Some(chunk)))) => *rest = chunk,
                Ok(Some(Ok(None))) => return 0,
                Ok(Some(Err(error))) => self.0 = State::failed(error),
                Ok(None) => self.0 = State::Failed(FAILED, REQUEST_DIED.to_string()),
            }
        }
    }
}

fn prepare(kind: u32, method: &str, url: &str) -> Result<Http, i32> {
    let kind = Kind::from_code(kind).ok_or(INVALID)?;
    let method = Method::from_bytes(method.as_bytes()).map_err(|_| INVALID)?;
    let url = Url::parse(url).map_err(|_| INVALID)?;
    if kind == Kind::Cover {
        check_cover_url(&url).map_err(|refusal| match refusal {
            CoverRefusal::NotHttps => NOT_HTTPS,
            CoverRefusal::NoHost => NO_HOST,
            CoverRefusal::NotPublic => NOT_PUBLIC,
        })?;
    }
    let client = client(kind).ok_or(FAILED)?;
    Ok(Http::prepare(client, method, url))
}

/// # Safety
/// Each pointer must match its length, and `status` must be writable.
#[no_mangle]
pub unsafe extern "C" fn abb_http_new(
    kind: u32,
    method: *const u8,
    method_len: usize,
    url: *const u8,
    url_len: usize,
    status: &mut i32,
) -> Option<Box<Http>> {
    // SAFETY: the caller promises each pointer matches its length.
    let (method, url) = unsafe { (text(method, method_len), text(url, url_len)) };
    let prepared = match (method, url) {
        (Some(method), Some(url)) => prepare(kind, method, url),
        _ => Err(INVALID),
    };
    match prepared {
        Ok(http) => {
            *status = READY;
            Some(Box::new(http))
        }
        Err(code) => {
            *status = code;
            None
        }
    }
}

/// # Safety
/// Each pointer must match its length.
#[no_mangle]
pub unsafe extern "C" fn abb_http_header(
    http: &mut Http,
    name: *const u8,
    name_len: usize,
    value: *const u8,
    value_len: usize,
) -> i32 {
    // SAFETY: the caller promises each pointer matches its length.
    let (name, value) = unsafe { (text(name, name_len), bytes(value, value_len)) };
    match name {
        Some(name) if http.header(name, value) => READY,
        _ => INVALID,
    }
}

/// # Safety
/// `body` must match its length.
#[no_mangle]
pub unsafe extern "C" fn abb_http_body(http: &mut Http, body: *const u8, body_len: usize) {
    if let State::Preparing { body: slot, .. } = &mut http.0 {
        // SAFETY: the caller promises `body` matches its length.
        *slot = Some(unsafe { bytes(body, body_len) }.to_vec());
    }
}

#[no_mangle]
pub extern "C" fn abb_http_send(http: &mut Http, timeout_ms: u64) {
    http.send(timeout_ms);
}

#[no_mangle]
pub extern "C" fn abb_http_wait(http: &mut Http, wait_ms: u64) -> i32 {
    http.wait(wait_ms)
}

/// # Safety
/// `out` must point to `len` writable bytes, and an earlier call must not have returned 0.
#[no_mangle]
pub unsafe extern "C" fn abb_http_read(
    http: &mut Http,
    out: *mut u8,
    len: usize,
    wait_ms: u64,
) -> i64 {
    // SAFETY: the caller promises `len` writable bytes.
    http.read(unsafe { bytes_mut(out, len) }, wait_ms)
}

#[no_mangle]
pub extern "C" fn abb_http_status(http: &Http) -> u32 {
    http.0
        .reply()
        .map_or(0, |reply| reply.status.as_u16().into())
}

#[no_mangle]
pub extern "C" fn abb_http_content_length(http: &Http) -> i64 {
    http.0
        .reply()
        .and_then(|reply| reply.length)
        .and_then(|length| i64::try_from(length).ok())
        .unwrap_or(-1)
}

/// # Safety
/// `name` must match its length.
#[no_mangle]
pub unsafe extern "C" fn abb_http_reply_header(
    http: &Http,
    name: *const u8,
    name_len: usize,
) -> Option<Box<Blob>> {
    // SAFETY: the caller promises `name` matches its length.
    let name = unsafe { text(name, name_len) }?;
    Blob::boxed(http.0.reply()?.headers.get(name)?.as_bytes())
}

#[no_mangle]
pub extern "C" fn abb_http_reply_url(http: &Http) -> Option<Box<Blob>> {
    Blob::boxed(http.0.reply()?.url.as_str())
}

#[no_mangle]
pub extern "C" fn abb_http_error(http: &Http) -> Option<Box<Blob>> {
    match &http.0 {
        State::Failed(_, reason) => Blob::boxed(reason.as_str()),
        _ => None,
    }
}

#[no_mangle]
pub extern "C" fn abb_http_free(http: Box<Http>) {
    let _guard = runtime().map(Runtime::enter);
    drop(http);
}

#[no_mangle]
pub extern "C" fn abb_http_status_text(status: u32) -> Option<Box<Blob>> {
    let status = StatusCode::from_u16(u16::try_from(status).ok()?).ok()?;
    Blob::boxed(status.to_string())
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
