//! Controlled local responses shared by native resource integration tests.
use std::{
    collections::HashMap,
    io::Cursor,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Default)]
pub(super) struct Gate {
    open: AtomicBool,
    notify: tokio::sync::Notify,
}
impl Gate {
    pub(super) async fn wait(&self) {
        loop {
            let notified = self.notify.notified();
            if self.open.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
    pub(super) fn release(&self) {
        self.open.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
}

pub(super) struct Response {
    body: Vec<u8>,
    status: u16,
    length_known: bool,
    pub(super) headers: Mutex<Vec<String>>,
    mime: &'static str,
    redirect: Option<String>,
    before_headers: Option<Arc<Gate>>,
    after_first_byte: Option<Arc<Gate>>,
    pub(super) seen: AtomicBool,
    pub(super) requests: AtomicUsize,
    pub(super) body_bytes_written: AtomicUsize,
    pub(super) first_body_bytes_written: AtomicUsize,
}
pub(super) struct Server {
    pub(super) address: std::net::SocketAddr,
    pub(super) responses: Arc<Mutex<HashMap<String, Arc<Response>>>>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Server {
    pub(super) async fn new() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let responses = Arc::new(Mutex::new(HashMap::<String, Arc<Response>>::new()));
        let routes = responses.clone();
        let task = tokio::spawn(async move {
            let mut connections = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (mut stream, _) = accepted.unwrap();
                        let routes = routes.clone();
                        connections.spawn(async move {
                            let mut head = Vec::new();
                            while !head.ends_with(b"\r\n\r\n") && head.len() < 16384 {
                                let Ok(byte) = stream.read_u8().await else { return; };
                                head.push(byte);
                            }
                            let head = String::from_utf8_lossy(&head);
                            let path = head.split_whitespace().nth(1).unwrap_or("");
                            eprintln!("fixture request: {path}");
                            let response = routes.lock().unwrap().get(path).cloned();
                            let Some(response) = response else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                                return;
                            };
                            response.headers.lock().unwrap().push(head.to_string());
                            response.seen.store(true, Ordering::SeqCst);
                            let first = (response.requests.fetch_add(1, Ordering::SeqCst) == 0)
                                .then_some(&response.first_body_bytes_written);
                            if let Some(gate) = &response.before_headers { gate.wait().await; }
                            if let Some(location) = &response.redirect {
                                let headers = format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n");
                                let _ = stream.write_all(headers.as_bytes()).await;
                                return;
                            }
                            let length = if response.length_known { format!("Content-Length: {}\r\n", response.body.len()) } else { String::new() };
                            let headers = format!("HTTP/1.1 {} Fixture\r\nContent-Type: {}\r\n{length}Cache-Control: no-store\r\nConnection: close\r\n\r\n", response.status, response.mime);
                            if stream.write_all(headers.as_bytes()).await.is_err() { return; }
                            if let Some(gate) = &response.after_first_byte {
                                if !write_body(&mut stream, &response.body[..1], &response.body_bytes_written, first).await { return; }
                                gate.wait().await;
                                write_body(&mut stream, &response.body[1..], &response.body_bytes_written, first).await;
                            } else {
                                write_body(&mut stream, &response.body, &response.body_bytes_written, first).await;
                            }
                        });
                    }
                    _ = connections.join_next(), if !connections.is_empty() => {}
                }
            }
        });
        Self {
            address,
            responses,
            task,
        }
    }
    pub(super) fn add_response(
        &self,
        path: &str,
        body: Vec<u8>,
        mime: &'static str,
        before_headers: Option<Arc<Gate>>,
        after_first_byte: Option<Arc<Gate>>,
    ) -> Arc<Response> {
        self.add_http_response(
            path,
            body,
            mime,
            200,
            true,
            before_headers,
            after_first_byte,
        )
    }
    pub(super) fn add_http_response(
        &self,
        path: &str,
        body: Vec<u8>,
        mime: &'static str,
        status: u16,
        length_known: bool,
        before_headers: Option<Arc<Gate>>,
        after_first_byte: Option<Arc<Gate>>,
    ) -> Arc<Response> {
        self.add_route(
            path,
            Response {
                body,
                status,
                length_known,
                headers: Mutex::new(Vec::new()),
                mime,
                redirect: None,
                before_headers,
                after_first_byte,
                seen: AtomicBool::new(false),
                requests: AtomicUsize::new(0),
                body_bytes_written: AtomicUsize::new(0),
                first_body_bytes_written: AtomicUsize::new(0),
            },
        )
    }
    pub(super) fn add_redirect(&self, path: &str, location: &str) -> Arc<Response> {
        self.add_route(
            path,
            Response {
                body: Vec::new(),
                status: 302,
                length_known: true,
                headers: Mutex::new(Vec::new()),
                mime: "text/plain",
                redirect: Some(location.into()),
                before_headers: None,
                after_first_byte: None,
                seen: AtomicBool::new(false),
                requests: AtomicUsize::new(0),
                body_bytes_written: AtomicUsize::new(0),
                first_body_bytes_written: AtomicUsize::new(0),
            },
        )
    }
    fn add_route(&self, path: &str, response: Response) -> Arc<Response> {
        let response = Arc::new(response);
        self.responses
            .lock()
            .unwrap()
            .insert(path.into(), response.clone());
        response
    }
    pub(super) fn add_article(
        &self,
        name: &str,
        article_gate: Option<Arc<Gate>>,
        icon_gate: Option<Arc<Gate>>,
        transfer_gate: Option<Arc<Gate>>,
        valid: bool,
    ) -> Arc<Response> {
        let html = format!(
            "<!doctype html><title>{name}</title><link rel=\"icon\" href=\"/{name}/icon\"><p>article-{name}</p>"
        );
        self.add_response(
            &format!("/{name}"),
            html.into_bytes(),
            "text/html",
            article_gate,
            None,
        );
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(8, 8)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        self.add_response(
            &format!("/{name}/icon"),
            if valid {
                png.into_inner()
            } else {
                b"not an image".to_vec()
            },
            "application/octet-stream",
            icon_gate,
            transfer_gate,
        )
    }
}

// Count body bytes accepted by the server socket, including partial writes
// when WebKit closes the connection. This does not measure WebKit memory.
async fn write_body(
    stream: &mut tokio::net::TcpStream,
    mut body: &[u8],
    written: &AtomicUsize,
    first: Option<&AtomicUsize>,
) -> bool {
    while !body.is_empty() {
        match stream.write(body).await {
            Ok(n) if n != 0 => {
                written.fetch_add(n, Ordering::SeqCst);
                if let Some(first) = first {
                    first.fetch_add(n, Ordering::SeqCst);
                }
                body = &body[n..];
            }
            _ => return false,
        }
    }
    true
}

pub(super) fn list_staging_directories() -> Vec<std::path::PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("xaga-resource-")
        })
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
}
