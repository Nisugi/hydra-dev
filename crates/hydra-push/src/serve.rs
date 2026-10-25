//! The relay's endpoints, HTTP/1.1 on localhost behind nginx.
//!
//! | Ask | With | Answer |
//! |---|---|---|
//! | `POST /register` | | `201 {"desktop": "<token>"}` |
//! | `DELETE /register` | `Authorization: Bearer <token>` | `204` |
//! | `POST /push` | the token, and a [`Note`] as JSON | `202`; `410` when the phone's token is no longer good |
//! | `GET /health` | | `200` |
//!
//! nginx passes `/hydra-push/...` here with or without its prefix; the
//! address asking is nginx's `X-Real-IP`.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response, StatusCode};

use crate::apns::{Apns, Note, Sent};
use crate::desktops::Desktops;
use crate::jwt::Tokens;
use crate::limit::Limit;

/// The most a request may carry.
const BODY_MOST: usize = 8 * 1024;

/// What the relay holds while it runs.
pub struct Relay<A> {
    apns: A,
    topic: String,
    tokens: Mutex<Tokens>,
    desktops: Mutex<Desktops>,
    limits: Mutex<Limits>,
}

/// How often each may ask.
struct Limits {
    /// Registering, by address: a few an hour.
    register: Limit,
    /// Pushing, by desktop.
    desktop: Limit,
    /// Pushed to, by phone.
    phone: Limit,
}

/// An answer: its status and JSON body, if one.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    /// The status.
    pub status: StatusCode,
    /// The body.
    pub body: Option<serde_json::Value>,
}

fn answer(status: StatusCode, body: Option<serde_json::Value>) -> Answer {
    Answer { status, body }
}

fn error(status: StatusCode, why: &str) -> Answer {
    answer(status, Some(serde_json::json!({ "error": why })))
}

fn unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One ask, as the endpoints read it.
#[derive(Debug, Default)]
pub struct Ask<'a> {
    /// Its method.
    pub method: Method,
    /// Its path, nginx's prefix or not.
    pub path: &'a str,
    /// Its bearer token, if it gave one.
    pub bearer: Option<&'a str>,
    /// The address asking.
    pub from: &'a str,
    /// What it carried.
    pub body: &'a [u8],
}

impl<A: Apns> Relay<A> {
    /// A relay sending through `apns` for the app `topic`.
    #[must_use]
    pub fn new(apns: A, topic: &str, tokens: Tokens, desktops: Desktops) -> Self {
        Self {
            apns,
            topic: topic.to_owned(),
            tokens: Mutex::new(tokens),
            desktops: Mutex::new(desktops),
            limits: Mutex::new(Limits {
                register: Limit::new(5, 1),
                desktop: Limit::new(20, 30),
                phone: Limit::new(10, 20),
            }),
        }
    }

    /// The answer to `ask`.
    pub async fn answer(&self, ask: &Ask<'_>) -> Answer {
        let path = ask.path.strip_prefix("/hydra-push").unwrap_or(ask.path);
        match (&ask.method, path) {
            (&Method::GET, "/health") => answer(StatusCode::OK, None),
            (&Method::POST, "/register") => self.register(ask.from),
            (&Method::DELETE, "/register") => self.forget(ask.bearer),
            (&Method::POST, "/push") => self.push(ask.bearer, ask.body).await,
            _ => error(StatusCode::NOT_FOUND, "no such ask"),
        }
    }

    fn register(&self, from: &str) -> Answer {
        if !lock(&self.limits).register.take(from, Instant::now()) {
            return error(StatusCode::TOO_MANY_REQUESTS, "registered too often");
        }
        match lock(&self.desktops).register(unix()) {
            Ok(token) => answer(
                StatusCode::CREATED,
                Some(serde_json::json!({ "desktop": token })),
            ),
            Err(why) => {
                eprintln!("[hydra-push] register: {why}");
                error(StatusCode::SERVICE_UNAVAILABLE, "not registered")
            }
        }
    }

    fn forget(&self, bearer: Option<&str>) -> Answer {
        let Some(token) = bearer else {
            return error(StatusCode::UNAUTHORIZED, "no desktop token");
        };
        match lock(&self.desktops).forget(token) {
            Ok(true) => answer(StatusCode::NO_CONTENT, None),
            Ok(false) => error(StatusCode::UNAUTHORIZED, "no such desktop"),
            Err(why) => {
                eprintln!("[hydra-push] forget: {why}");
                error(StatusCode::SERVICE_UNAVAILABLE, "not forgotten")
            }
        }
    }

    async fn push(&self, bearer: Option<&str>, body: &[u8]) -> Answer {
        let Some(desktop) = bearer.filter(|token| lock(&self.desktops).knows(token)) else {
            return error(StatusCode::UNAUTHORIZED, "no such desktop");
        };
        let note: Note = match serde_json::from_slice(body) {
            Ok(note) => note,
            Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
        };
        if let Some(why) = note.refused() {
            return error(StatusCode::BAD_REQUEST, why);
        }
        {
            let now = Instant::now();
            let mut limits = lock(&self.limits);
            if !limits.desktop.take(desktop, now) || !limits.phone.take(&note.device, now) {
                return error(StatusCode::TOO_MANY_REQUESTS, "pushed too often");
            }
        }
        for _ in 0..2 {
            let token = lock(&self.tokens).token(Instant::now(), unix());
            match self.apns.send(&note, &token, &self.topic).await {
                Ok(Sent::Taken) => return answer(StatusCode::ACCEPTED, None),
                Ok(Sent::Gone) => return error(StatusCode::GONE, "the phone's token is gone"),
                Ok(Sent::Stale) => lock(&self.tokens).forget(),
                Ok(Sent::Refused(status, reason)) => {
                    eprintln!("[hydra-push] Apple refused a push: {status} {reason}");
                    return error(StatusCode::BAD_GATEWAY, &reason);
                }
                Err(why) => {
                    eprintln!("[hydra-push] Apple could not be reached: {why}");
                    return error(StatusCode::BAD_GATEWAY, "Apple could not be reached");
                }
            }
        }
        error(StatusCode::BAD_GATEWAY, "Apple refused the provider token")
    }
}

/// Serve `relay` on `at` until the process is told to stop.
///
/// # Errors
///
/// The address could not be listened on.
pub async fn run<A: Apns>(relay: Arc<Relay<A>>, at: SocketAddr) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(at)
        .await
        .map_err(|why| format!("{at}: {why}"))?;
    eprintln!("[hydra-push] listening on {at}");
    loop {
        let (stream, peer) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(why) => {
                    eprintln!("[hydra-push] accept: {why}");
                    continue;
                }
            },
            _ = tokio::signal::ctrl_c() => return Ok(()),
        };
        let relay = Arc::clone(&relay);
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request| {
                let relay = Arc::clone(&relay);
                async move { Ok::<_, Infallible>(respond(&relay, request, peer).await) }
            });
            let io = hyper_util::rt::TokioIo::new(stream);
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(io, service)
                .await;
        });
    }
}

async fn respond<A: Apns>(
    relay: &Relay<A>,
    request: Request<Incoming>,
    peer: SocketAddr,
) -> Response<Full<Bytes>> {
    let (parts, body) = request.into_parts();
    let header = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
    };
    let from = header("x-real-ip").map_or_else(|| peer.ip().to_string(), str::to_owned);
    let bearer = header("authorization")
        .and_then(|value| {
            value
                .strip_prefix("Bearer ")
                .or(value.strip_prefix("bearer "))
        })
        .map(str::trim);
    let answer = match Limited::new(body, BODY_MOST).collect().await {
        Ok(body) => {
            let body = body.to_bytes();
            relay
                .answer(&Ask {
                    method: parts.method.clone(),
                    path: parts.uri.path(),
                    bearer,
                    from: &from,
                    body: &body,
                })
                .await
        }
        Err(_) => error(StatusCode::PAYLOAD_TOO_LARGE, "too much"),
    };
    let body = answer
        .body
        .map(|body| Bytes::from(body.to_string()))
        .unwrap_or_default();
    let mut response = Response::new(Full::new(body));
    *response.status_mut() = answer.status;
    response.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::pkcs8::EncodePrivateKey as _;

    /// Apple, as the tests have it: each push's device, and the answer
    /// given for it.
    struct Double {
        sent: Mutex<Vec<(String, String)>>,
        answers: Mutex<Vec<Sent>>,
    }

    impl Apns for Arc<Double> {
        async fn send(&self, note: &Note, token: &str, _: &str) -> Result<Sent, String> {
            lock(&self.sent).push((note.device.clone(), token.to_owned()));
            Ok(lock(&self.answers).pop().unwrap_or(Sent::Taken))
        }
    }

    fn relay(name: &str, answers: Vec<Sent>) -> (Relay<Arc<Double>>, Arc<Double>) {
        let dir = std::env::temp_dir().join(format!("hydra-push-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pem = p256::ecdsa::SigningKey::from_slice(&[9u8; 32])
            .expect("a key")
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .expect("written")
            .to_string();
        let double = Arc::new(Double {
            sent: Mutex::new(Vec::new()),
            answers: Mutex::new(answers),
        });
        let relay = Relay::new(
            Arc::clone(&double),
            "dev.hydrafe",
            Tokens::new(&pem, "KEY", "TEAM").expect("read"),
            Desktops::open(&dir).expect("opened"),
        );
        (relay, double)
    }

    async fn registered(relay: &Relay<Arc<Double>>) -> String {
        let answer = relay
            .answer(&Ask {
                method: Method::POST,
                path: "/hydra-push/register",
                from: "10.0.0.1",
                ..Ask::default()
            })
            .await;
        assert_eq!(answer.status, StatusCode::CREATED);
        answer.body.expect("a body")["desktop"]
            .as_str()
            .expect("a token")
            .to_owned()
    }

    fn pushed<'a>(bearer: Option<&'a str>, body: &'a [u8]) -> Ask<'a> {
        Ask {
            method: Method::POST,
            path: "/push",
            bearer,
            from: "10.0.0.1",
            body,
        }
    }

    const NOTE: &[u8] = br#"{"device":"ab12","sealed":"c2VhbGVk"}"#;

    #[tokio::test]
    async fn a_registered_desktop_pushes_and_a_stranger_does_not() {
        let (relay, double) = relay("pushes", Vec::new());
        let desktop = registered(&relay).await;
        let answer = relay.answer(&pushed(Some(&desktop), NOTE)).await;
        assert_eq!(answer.status, StatusCode::ACCEPTED);
        assert_eq!(lock(&double.sent).len(), 1);
        let stranger = relay.answer(&pushed(Some("not one"), NOTE)).await;
        assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
        let none = relay.answer(&pushed(None, NOTE)).await;
        assert_eq!(none.status, StatusCode::UNAUTHORIZED);
        assert_eq!(lock(&double.sent).len(), 1, "neither reached Apple");
    }

    #[tokio::test]
    async fn a_gone_phone_is_said_and_a_stale_token_is_made_again() {
        let (relay, double) = relay("gone", vec![Sent::Gone]);
        let desktop = registered(&relay).await;
        let answer = relay.answer(&pushed(Some(&desktop), NOTE)).await;
        assert_eq!(answer.status, StatusCode::GONE);
        lock(&double.answers).push(Sent::Stale);
        let answer = relay.answer(&pushed(Some(&desktop), NOTE)).await;
        assert_eq!(answer.status, StatusCode::ACCEPTED, "tried again");
        assert_eq!(lock(&double.sent).len(), 3);
    }

    #[tokio::test]
    async fn pushes_past_the_rate_are_refused() {
        let (relay, _) = relay("rate", Vec::new());
        let desktop = registered(&relay).await;
        let mut statuses = Vec::new();
        for _ in 0..12 {
            statuses.push(relay.answer(&pushed(Some(&desktop), NOTE)).await.status);
        }
        assert!(
            statuses[..10]
                .iter()
                .all(|status| *status == StatusCode::ACCEPTED)
        );
        assert_eq!(
            statuses[11],
            StatusCode::TOO_MANY_REQUESTS,
            "a phone's burst is ten"
        );
    }

    #[tokio::test]
    async fn a_desktop_forgotten_pushes_no_more() {
        let (relay, _) = relay("forget", Vec::new());
        let desktop = registered(&relay).await;
        let forgot = relay
            .answer(&Ask {
                method: Method::DELETE,
                path: "/register",
                bearer: Some(&desktop),
                ..Ask::default()
            })
            .await;
        assert_eq!(forgot.status, StatusCode::NO_CONTENT);
        let answer = relay.answer(&pushed(Some(&desktop), NOTE)).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        let bad = relay
            .answer(&pushed(
                Some(&registered(&relay).await),
                b"{\"device\":\"zz\",\"sealed\":\"x\"}",
            ))
            .await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    }
}
