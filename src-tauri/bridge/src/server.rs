//! The localhost HTTP + WebSocket server.
//!
//! Security: the server only binds to 127.0.0.1, only accepts requests whose
//! Host header is the loopback address it is bound to (stops DNS-rebinding
//! pages), and every `/api` call must carry the random per-run token that is
//! handed to the browser in the start-up URL (stops other local web pages).

use crate::{Bridge, Handler};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures::{SinkExt, StreamExt};
use log::{debug, info, warn};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Returns the bytes and mime type for a static asset path (no leading slash).
pub type AssetFn = Arc<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

#[derive(Clone)]
struct AppState {
    bridge: Bridge,
    handler: Handler,
    assets: AssetFn,
    token: Arc<String>,
    allowed_hosts: Arc<Vec<String>>,
    clients: Arc<AtomicUsize>,
    upload_dir: PathBuf,
}

pub struct ServerConfig {
    pub bridge: Bridge,
    pub handler: Handler,
    pub assets: AssetFn,
    /// Preferred port; falls back to any free port if taken.
    pub port: u16,
    /// Exit the process this long after the last browser tab disconnects.
    pub idle_exit: Option<Duration>,
    pub on_exit: Arc<dyn Fn() + Send + Sync>,
    /// Returns a reason to stay open (e.g. downloads still running) or None.
    pub keep_alive: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub upload_dir: PathBuf,
}

pub struct RunningServer {
    pub url: String,
    pub token: String,
}

fn random_token() -> String {
    use rand::Rng;
    let mut rng = rand::rng();
    (0..32)
        .map(|_| format!("{:x}", rng.random_range(0..16u8)))
        .collect()
}

pub async fn start(config: ServerConfig) -> std::io::Result<(RunningServer, tokio::task::JoinHandle<()>)> {
    let listener = match tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], config.port))).await {
        Ok(l) => l,
        Err(_) => tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?,
    };
    let port = listener.local_addr()?.port();
    let token = random_token();
    let _ = std::fs::create_dir_all(&config.upload_dir);

    let clients = Arc::new(AtomicUsize::new(0));
    let state = AppState {
        bridge: config.bridge.clone(),
        handler: config.handler,
        assets: config.assets,
        token: Arc::new(token.clone()),
        allowed_hosts: Arc::new(vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")]),
        clients: clients.clone(),
        upload_dir: config.upload_dir,
    };

    let api = Router::new()
        .route("/invoke/{cmd}", post(invoke))
        .route("/ws", get(ws_handler))
        .route("/http", post(http_proxy))
        .route("/upload", post(upload))
        .layer(middleware::from_fn_with_state(state.clone(), require_token));

    let app = Router::new()
        .nest("/api", api)
        .fallback(get(static_files))
        .layer(middleware::from_fn_with_state(state.clone(), require_host))
        .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024 * 1024))
        .with_state(state);

    if let Some(idle) = config.idle_exit {
        let on_exit = config.on_exit.clone();
        let keep_alive = config.keep_alive.clone();
        let clients = clients.clone();
        tokio::spawn(async move {
            // Wait for the browser to connect the first time (up to a minute).
            let mut waited = Duration::ZERO;
            while clients.load(Ordering::SeqCst) == 0 && waited < Duration::from_secs(60) {
                tokio::time::sleep(Duration::from_millis(500)).await;
                waited += Duration::from_millis(500);
            }
            let mut idle_for = Duration::ZERO;
            let mut said_waiting = false;
            let mut said_closing = false;
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if clients.load(Ordering::SeqCst) > 0 {
                    idle_for = Duration::ZERO;
                    said_waiting = false;
                    said_closing = false;
                    continue;
                }
                if let Some(reason) = keep_alive() {
                    if !said_waiting {
                        println!("  The browser window was closed. {reason}");
                        println!("  This window closes by itself when that's done.");
                        said_waiting = true;
                    }
                    idle_for = Duration::ZERO;
                    continue;
                }
                if !said_closing {
                    println!("  The browser window was closed; closing in {} seconds.", idle.as_secs());
                    println!("  Open {} again to keep using the app.", "the link above");
                    said_closing = true;
                }
                idle_for += Duration::from_secs(1);
                if idle_for >= idle {
                    info!("No browser windows connected, exiting");
                    on_exit();
                    std::process::exit(0);
                }
            }
        });
    }

    let handle = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            warn!("server stopped: {e}");
        }
    });

    Ok((
        RunningServer { url: format!("http://127.0.0.1:{port}/#token={token}"), token },
        handle,
    ))
}

async fn require_host(State(state): State<AppState>, req: Request<Body>, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if !state.allowed_hosts.iter().any(|h| h == host) {
        return (StatusCode::FORBIDDEN, "bad host").into_response();
    }
    next.run(req).await
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

async fn require_token(
    State(state): State<AppState>,
    Query(q): Query<TokenQuery>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let header_token = req
        .headers()
        .get("x-bridge-token")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());
    let given = header_token.or(q.token);
    if given.as_deref() != Some(state.token.as_str()) {
        return (StatusCode::UNAUTHORIZED, "bad token").into_response();
    }
    next.run(req).await
}

async fn invoke(State(state): State<AppState>, Path(cmd): Path<String>, body: Bytes) -> Response {
    let args: Value = if body.is_empty() {
        Value::Object(Default::default())
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_REQUEST, axum::Json(Value::String(e.to_string()))).into_response(),
        }
    };
    let Some(f) = (state.handler)(&cmd) else {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(Value::String(format!("unknown command {cmd}"))),
        )
            .into_response();
    };
    debug!("invoke {cmd}");
    // Run on its own task so a panicking command becomes an error response
    // instead of killing the connection.
    let fut = f(state.bridge.clone(), args);
    match tokio::spawn(fut).await {
        Ok(Ok(v)) => axum::Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::UNPROCESSABLE_ENTITY, axum::Json(e)).into_response(),
        Err(join_err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(Value::String(format!("command {cmd} crashed: {join_err}"))),
        )
            .into_response(),
    }
}

async fn ws_handler(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| handle_socket(state, socket))
}

#[derive(Deserialize)]
struct ClientEvent {
    event: String,
    payload: Value,
}

async fn handle_socket(state: AppState, socket: WebSocket) {
    state.clients.fetch_add(1, Ordering::SeqCst);
    let (mut sink, mut stream) = socket.split();
    let mut rx = state.bridge.subscribe();

    let send_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(msg) => {
                    if sink.send(Message::Text(msg.into())).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    warn!("websocket lagged by {n} events");
                }
                Err(_) => break,
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        if let Message::Text(text) = msg {
            match serde_json::from_str::<ClientEvent>(&text) {
                Ok(ev) => {
                    // Tauri hands listeners the payload as a JSON string.
                    let payload = serde_json::to_string(&ev.payload).unwrap_or_default();
                    let bridge = state.bridge.clone();
                    tokio::task::spawn_blocking(move || bridge.dispatch(&ev.event, payload));
                }
                Err(e) => warn!("bad client event: {e}"),
            }
        }
    }
    send_task.abort();
    state.clients.fetch_sub(1, Ordering::SeqCst);
}

#[derive(Deserialize)]
struct ProxyRequest {
    url: String,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    headers: HashMap<String, String>,
    #[serde(default)]
    body: Option<String>,
}

/// Lets the frontend make requests that browsers would block for CORS
/// reasons (this is what `@tauri-apps/plugin-http` did).
async fn http_proxy(axum::Json(req): axum::Json<ProxyRequest>) -> Response {
    if !(req.url.starts_with("https://") || req.url.starts_with("http://")) {
        return (StatusCode::BAD_REQUEST, "only http(s) urls").into_response();
    }
    let client = reqwest::Client::builder()
        .user_agent("pocket-manager")
        .build()
        .unwrap();
    let method = req
        .method
        .as_deref()
        .unwrap_or("GET")
        .parse()
        .unwrap_or(reqwest::Method::GET);
    let mut r = client.request(method, &req.url);
    for (k, v) in &req.headers {
        r = r.header(k, v);
    }
    if let Some(b) = req.body {
        r = r.body(b);
    }
    match r.send().await {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut headers = HeaderMap::new();
            if let Some(ct) = resp.headers().get(reqwest::header::CONTENT_TYPE) {
                if let Ok(v) = HeaderValue::from_bytes(ct.as_bytes()) {
                    headers.insert(header::CONTENT_TYPE, v);
                }
            }
            match resp.bytes().await {
                Ok(bytes) => (status, headers, bytes).into_response(),
                Err(e) => (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
            }
        }
        Err(e) => (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct UploadQuery {
    name: String,
}

/// Saves a file dropped onto the browser window so the backend can treat it
/// like a file dropped onto the old desktop window.
async fn upload(State(state): State<AppState>, Query(q): Query<UploadQuery>, body: Bytes) -> Response {
    let safe: String = q
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let path = state.upload_dir.join(format!("{}-{}", random_token().get(..8).unwrap_or("x"), safe));
    match tokio::fs::write(&path, &body).await {
        Ok(()) => axum::Json(Value::String(path.to_string_lossy().to_string())).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn static_files(State(state): State<AppState>, req: Request<Body>) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let found = (state.assets)(path).or_else(|| (state.assets)("index.html"));
    match found {
        Some((bytes, mime)) => {
            let mut headers = HeaderMap::new();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).unwrap());
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            (headers, bytes).into_response()
        }
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}
