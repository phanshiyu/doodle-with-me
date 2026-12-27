//! Serves the board page and its socket, to this computer and to nobody else.
//!
//! The link has a code that works once and is swapped for a cookie. Every request needs the
//! cookie and the right `Host`, and the socket also the right `Origin`. The page may load nothing
//! from elsewhere.

mod assets;
mod socket;

use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::body::Body;
use axum::extract::{State, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::Response;
use axum::routing::get;
use subtle::ConstantTimeEq;

use crate::app::session::Handle;
use crate::domain::ports::{Later, Running};

/// What the page may load and talk to: itself.
const POLICY: &str = "default-src 'self'; connect-src 'self'; media-src 'self' blob: mediastream:; \
                      style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
                      font-src 'self' data:; worker-src 'self' blob:; script-src 'self'";

struct Shared {
    session: Handle,
    host: String,
    origin: String,
    /// Cookies are not kept apart by port, so the name is: two calls must not undo each other.
    cookie: String,
    secret: String,
    /// The code in the link, until it has been used.
    code: Mutex<Option<String>>,
    pages: AtomicU64,
}

struct Server(tokio::task::JoinHandle<()>);

impl Running for Server {
    fn close(self: Box<Self>) -> Later<'static> {
        Box::pin(async move {
            let Self(task) = *self;
            task.abort();
            // Cancelled is what is expected.
            task.await.ok();
        })
    }
}

/// Sixteen random bytes in hex.
fn random() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("no random numbers: {error}"))?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

fn same(given: &str, secret: &str) -> bool {
    given.as_bytes().ct_eq(secret.as_bytes()).into()
}

/// Opens the browser at the link, without letting it near our stdout.
fn browse(program: &OsString, link: &str) {
    let opened = Command::new(program)
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match opened {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, "the browser could not be opened"),
    }
}

/// Serves the page and opens the browser on it. Port 0 lets the computer pick one. Returns the
/// server and the link.
///
/// # Errors
///
/// A sentence for the agent.
pub(crate) fn open(
    session: Handle,
    port: u16,
    browser: Option<&OsString>,
) -> Result<(Box<dyn Running>, String), String> {
    if !assets::BUILT {
        return Err(
            "the board page isn't built into this program; run `npm ci && npm run build` \
                    in board/, then build the app again"
                .to_owned(),
        );
    }
    let cannot = |error: std::io::Error| format!("cannot serve the page: {error}");
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = std::net::TcpListener::bind(address).map_err(cannot)?;
    listener.set_nonblocking(true).map_err(cannot)?;
    let port = listener.local_addr().map_err(cannot)?.port();
    let listener = tokio::net::TcpListener::from_std(listener).map_err(cannot)?;

    let code = random()?;
    let host = format!("127.0.0.1:{port}");
    let link = format!("http://{host}/?code={code}");
    let shared = Arc::new(Shared {
        session,
        origin: format!("http://{host}"),
        host,
        cookie: format!("doodle_{port}"),
        secret: random()?,
        code: Mutex::new(Some(code)),
        pages: AtomicU64::new(0),
    });
    let router = Router::new()
        .route("/call", get(call))
        .fallback(page)
        .with_state(shared);
    let task = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            tracing::error!(%error, "the page server stopped");
        }
    });
    if let Some(browser) = browser {
        browse(browser, &link);
    }
    Ok((Box::new(Server(task)), link))
}

impl Shared {
    fn right_host(&self, headers: &HeaderMap) -> bool {
        headers
            .get(header::HOST)
            .and_then(|host| host.to_str().ok())
            .is_some_and(|host| host == self.host)
    }

    fn has_cookie(&self, headers: &HeaderMap) -> bool {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| name == self.cookie && same(value, &self.secret))
    }

    /// Uses up the code, if this is it.
    fn redeem(&self, query: &str) -> bool {
        let Some(given) = query.strip_prefix("code=") else {
            return false;
        };
        let mut code = self.code.lock().unwrap_or_else(PoisonError::into_inner);
        if code.as_ref().is_some_and(|code| same(given, code)) {
            *code = None;
            true
        } else {
            false
        }
    }
}

/// An answer with the headers every answer has.
fn answer(status: StatusCode, kind: &'static str, body: Body) -> Response {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, kind),
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

fn refusal(status: StatusCode) -> Response {
    answer(status, "text/plain; charset=utf-8", Body::from("no\n"))
}

async fn page(
    State(shared): State<Arc<Shared>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if !shared.right_host(&headers) {
        return refusal(StatusCode::FORBIDDEN);
    }
    if method != Method::GET {
        return refusal(StatusCode::METHOD_NOT_ALLOWED);
    }
    let path = uri.path().trim_start_matches('/');
    if path.is_empty() && uri.query().is_some_and(|query| shared.redeem(query)) {
        // On to the page without the code in the address.
        let mut response = answer(StatusCode::SEE_OTHER, "text/plain", Body::empty());
        // Lax, because a link clicked on another site leads here, and a strict cookie would be held
        // back on the way to the page. Other sites still can't use the socket: it checks `Origin`.
        let cookie = format!(
            "{}={}; HttpOnly; SameSite=Lax; Path=/",
            shared.cookie, shared.secret
        );
        if let Ok(cookie) = HeaderValue::from_str(&cookie) {
            response.headers_mut().insert(header::SET_COOKIE, cookie);
        }
        response
            .headers_mut()
            .insert(header::LOCATION, HeaderValue::from_static("/"));
        return response;
    }
    if !shared.has_cookie(&headers) {
        return refusal(StatusCode::FORBIDDEN);
    }
    let path = if path.is_empty() { "index.html" } else { path };
    assets::file(path).map_or_else(
        || refusal(StatusCode::NOT_FOUND),
        |body| answer(StatusCode::OK, assets::kind(path), Body::from(body)),
    )
}

async fn call(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let right_origin = headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok())
        .is_some_and(|origin| origin == shared.origin);
    if !shared.right_host(&headers) || !right_origin || !shared.has_cookie(&headers) {
        return refusal(StatusCode::FORBIDDEN);
    }
    socket::accept(&shared, upgrade)
}

#[cfg(test)]
mod tests;
