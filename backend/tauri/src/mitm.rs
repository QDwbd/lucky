//! 简单 MITM：本地 HTTP 代理 127.0.0.1:8899。
//! CONNECT 到白名单域名时用本机 CA 签叶子证书做 TLS 终止，解密后转发，
//! 响应体按重写规则 + JS 脚本处理；非白名单直接隧道转发。
//! 上游优先经 mihomo mixed-port（CONNECT），连不上就直连。
//! 不擅自改系统代理：用户把浏览器/系统代理指向 127.0.0.1:8899 才走这里。

use anyhow::{Context, Result};
use rcgen::{BasicConstraints, Certificate, CertificateParams, DnType, IsCa, KeyPair};
use regex::Regex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::{
    Certificate as TlsCertificate, ClientConfig, OwnedTrustAnchor, PrivateKey, RootCertStore,
    ServerConfig, ServerName,
};
use tokio_rustls::{TlsAcceptor, TlsConnector};

pub const MITM_PORT: u16 = 8899;
const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct MitmSettings {
    pub whitelist: Vec<String>,
    pub rewrites: Vec<String>,
    pub script: String,
    pub mixed_port: u16,
}

struct Running {
    handle: tokio::task::JoinHandle<()>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static LEAF_CACHE: Mutex<Option<HashMap<String, Arc<ServerConfig>>>> = Mutex::new(None);

fn mitm_dir() -> Result<PathBuf> {
    let dir = crate::utils::dirs::app_home_dir()?.join("mitm");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// 读已有 CA，没有就生成并存到 app 配置目录（私钥只存本机，不进仓库）
fn ensure_ca() -> Result<(Certificate, Vec<u8>)> {
    let dir = mitm_dir()?;
    let cert_der_path = dir.join("ca.der");
    let key_der_path = dir.join("ca-key.der");
    if cert_der_path.exists() && key_der_path.exists() {
        let cert_der = std::fs::read(&cert_der_path)?;
        let key_der = std::fs::read(&key_der_path)?;
        let key_pair = KeyPair::from_der(&key_der).context("load mitm ca key")?;
        let params = CertificateParams::from_ca_cert_der(&cert_der, key_pair)
            .context("load mitm ca cert")?;
        let cert = Certificate::from_params(params)?;
        return Ok((cert, cert_der));
    }

    let mut params = CertificateParams::new(vec!["lucky MITM CA".to_string()]);
    params
        .distinguished_name
        .push(DnType::CommonName, "lucky MITM CA".to_string());
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let cert = Certificate::from_params(params)?;
    let cert_der = cert.serialize_der()?;
    std::fs::write(&cert_der_path, &cert_der)?;
    std::fs::write(&key_der_path, cert.serialize_private_key_der())?;
    std::fs::write(dir.join("ca.pem"), cert.serialize_pem()?)?;
    Ok((cert, cert_der))
}

/// 导出 CA 证书（.crt，PEM 内容）到 app 配置目录，返回路径
pub fn export_ca() -> Result<String> {
    let (cert, _) = ensure_ca()?;
    let path = crate::utils::dirs::app_home_dir()?.join("lucky-mitm-ca.crt");
    std::fs::write(&path, cert.serialize_pem()?)?;
    Ok(path.to_string_lossy().to_string())
}

fn leaf_config(host: &str) -> Result<Arc<ServerConfig>> {
    {
        let cache = LEAF_CACHE.lock().unwrap();
        if let Some(config) = cache.as_ref().and_then(|c| c.get(host)) {
            return Ok(config.clone());
        }
    }
    let (ca, ca_der) = ensure_ca()?;
    let mut params = CertificateParams::new(vec![host.to_string()]);
    params.distinguished_name.push(DnType::CommonName, host.to_string());
    let leaf = Certificate::from_params(params)?;
    let leaf_der = leaf.serialize_der_with_signer(&ca)?;
    let config = ServerConfig::builder()
        .with_safe_defaults()
        .with_no_client_auth()
        .with_single_cert(
            vec![TlsCertificate(leaf_der), TlsCertificate(ca_der)],
            PrivateKey(leaf.serialize_private_key_der()),
        )?;
    let config = Arc::new(config);
    LEAF_CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(host.to_string(), config.clone());
    Ok(config)
}

pub fn is_running() -> bool {
    RUNNING.lock().unwrap().is_some()
}

pub fn stop() {
    if let Some(running) = RUNNING.lock().unwrap().take() {
        running.handle.abort();
    }
}

pub fn start(settings: MitmSettings) -> Result<()> {
    stop();
    ensure_ca()?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", MITM_PORT))
        .with_context(|| format!("bind 127.0.0.1:{MITM_PORT}"))?;
    listener.set_nonblocking(true)?;
    let listener = TcpListener::from_std(listener)?;

    let rewrites: Vec<(Regex, String)> = settings
        .rewrites
        .iter()
        .filter_map(|line| {
            let (pattern, replacement) = line.split_once("=>")?;
            let regex = Regex::new(pattern.trim()).ok()?;
            Some((regex, replacement.trim().to_string()))
        })
        .collect();
    let shared = Arc::new(Shared { settings, rewrites });

    let handle = tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let shared = shared.clone();
                    tokio::spawn(async move {
                        if let Err(err) = handle_conn(stream, shared).await {
                            log::debug!(target: "app", "mitm conn: {err}");
                        }
                    });
                }
                Err(err) => {
                    log::warn!(target: "app", "mitm accept: {err}");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    });
    *RUNNING.lock().unwrap() = Some(Running { handle });
    Ok(())
}

struct Shared {
    settings: MitmSettings,
    rewrites: Vec<(Regex, String)>,
}

impl Shared {
    fn whitelisted(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        self.settings.whitelist.iter().any(|entry| {
            let entry = entry.trim().trim_start_matches("*.").to_ascii_lowercase();
            !entry.is_empty() && (host == entry || host.ends_with(&format!(".{entry}")))
        })
    }
}

// ---------- HTTP 基础读写 ----------

struct Head {
    first_line: String,
    headers: Vec<(String, String)>,
    rest: Vec<u8>, // 头之后已读到的 body 开头
}

impl Head {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> Result<Option<Head>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            let head_text = String::from_utf8_lossy(&buf[..pos]).to_string();
            let rest = buf[pos + 4..].to_vec();
            let mut lines = head_text.lines();
            let first_line = lines.next().unwrap_or_default().to_string();
            let headers = lines
                .filter_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    Some((k.trim().to_string(), v.trim().to_string()))
                })
                .collect();
            return Ok(Some(Head {
                first_line,
                headers,
                rest,
            }));
        }
        if buf.len() > MAX_HEAD {
            anyhow::bail!("http head too large");
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

async fn read_exact_into<S: AsyncRead + Unpin>(
    stream: &mut S,
    buf: &mut Vec<u8>,
    total: usize,
) -> Result<()> {
    let mut chunk = [0u8; 8192];
    while buf.len() < total {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    buf.truncate(total);
    Ok(())
}

async fn read_body<S: AsyncRead + Unpin>(stream: &mut S, head: &Head) -> Result<Vec<u8>> {
    let mut buf = head.rest.clone();
    if head
        .header("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false)
    {
        // 简单 dechunk：不够就继续读
        loop {
            match dechunk(&buf) {
                Some(body) => return Ok(body),
                None => {
                    if buf.len() > MAX_BODY {
                        anyhow::bail!("body too large");
                    }
                    let mut chunk = [0u8; 8192];
                    let n = stream.read(&mut chunk).await?;
                    if n == 0 {
                        return Ok(dechunk(&buf).unwrap_or_default());
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
            }
        }
    }
    if let Some(len) = head
        .header("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if len > MAX_BODY {
            anyhow::bail!("body too large");
        }
        read_exact_into(stream, &mut buf, len).await?;
        return Ok(buf);
    }
    Ok(buf)
}

/// 完整 chunked 数据返回 body，不完整返回 None
fn dechunk(buf: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    let mut pos = 0;
    loop {
        let line_end = find(&buf[pos..], b"\r\n")? + pos;
        let size_text = String::from_utf8_lossy(&buf[pos..line_end]).to_string();
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        let start = line_end + 2;
        if size == 0 {
            return Some(body);
        }
        if buf.len() < start + size + 2 {
            return None;
        }
        body.extend_from_slice(&buf[start..start + size]);
        pos = start + size + 2;
    }
}

async fn read_to_eof<S: AsyncRead + Unpin>(stream: &mut S, mut buf: Vec<u8>) -> Result<Vec<u8>> {
    let mut chunk = [0u8; 8192];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(buf);
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > MAX_BODY {
            anyhow::bail!("body too large");
        }
    }
}

// ---------- 上游连接 ----------

/// 优先经 mihomo mixed-port 隧道，连不上直连。返回 (流, 是否经代理)
async fn connect_upstream(
    host: &str,
    port: u16,
    mixed_port: u16,
    tunnel: bool,
) -> Result<(TcpStream, bool)> {
    if mixed_port != 0 && mixed_port != MITM_PORT {
        let attempt = async {
            let mut stream =
                TcpStream::connect(("127.0.0.1", mixed_port)).await?;
            if tunnel {
                let req = format!(
                    "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n"
                );
                stream.write_all(req.as_bytes()).await?;
                let head = read_head(&mut stream).await?;
                let ok = head
                    .map(|h| h.first_line.contains(" 200"))
                    .unwrap_or(false);
                if !ok {
                    anyhow::bail!("mixed-port CONNECT rejected");
                }
            }
            Ok::<TcpStream, anyhow::Error>(stream)
        };
        if let Ok(Ok(stream)) =
            tokio::time::timeout(Duration::from_secs(3), attempt).await
        {
            return Ok((stream, true));
        }
    }
    let stream = TcpStream::connect((host, port)).await?;
    Ok((stream, false))
}

fn tls_connector() -> TlsConnector {
    let mut roots = RootCertStore::empty();
    roots.add_server_trust_anchors(webpki_roots::TLS_SERVER_ROOTS.iter().map(|anchor| {
        OwnedTrustAnchor::from_subject_spki_name_constraints(
            anchor.subject,
            anchor.spki,
            anchor.name_constraints,
        )
    }));
    let config = ClientConfig::builder()
        .with_safe_defaults()
        .with_root_certificates(roots)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

// ---------- 响应处理（重写 + 脚本） ----------

fn process_body(
    shared: &Shared,
    url: &str,
    method: &str,
    status: u16,
    headers: &[(String, String)],
    body: Vec<u8>,
) -> Vec<u8> {
    let Ok(mut text) = String::from_utf8(body.clone()) else {
        return body;
    };
    for (regex, replacement) in &shared.rewrites {
        text = regex.replace_all(&text, replacement.as_str()).to_string();
    }
    let script = shared.settings.script.trim();
    if !script.is_empty() {
        match run_script(script, url, method, status, headers, &text) {
            Ok(new_text) => text = new_text,
            Err(err) => log::warn!(target: "app", "mitm script: {err}"),
        }
    }
    text.into_bytes()
}

/// 兼容 xhs.js 类脚本：$request / $response.body / $done({body})
fn run_script(
    script: &str,
    url: &str,
    method: &str,
    status: u16,
    headers: &[(String, String)],
    body: &str,
) -> Result<String> {
    use rquickjs::{Context, Runtime};
    let runtime = Runtime::new()?;
    runtime.set_memory_limit(64 * 1024 * 1024);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        std::time::Instant::now() >= deadline
    })));
    let context = Context::full(&runtime)?;
    let headers_json = serde_json::to_string(
        &headers
            .iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
            .collect::<HashMap<_, _>>(),
    )?;
    let code = format!(
        r#"var console = {{ log(){{}}, info(){{}}, error(){{}}, debug(){{}}, warn(){{}} }};
var $request = {{ url: {url}, method: {method}, headers: {{}} }};
var $response = {{ status: {status}, headers: {headers}, body: {body} }};
var __done_body = null;
function $done(obj) {{ if (obj && typeof obj.body === "string") __done_body = obj.body; }}
{script}
;__done_body === null ? $response.body : __done_body"#,
        url = serde_json::to_string(url)?,
        method = serde_json::to_string(method)?,
        status = status,
        headers = headers_json,
        body = serde_json::to_string(body)?,
        script = script,
    );
    let result: String = context.with(|ctx| ctx.eval(code.as_str()))?;
    Ok(result)
}

// ---------- 请求转发 ----------

fn build_request(
    method: &str,
    target: &str,
    head: &Head,
    body: &[u8],
    identity_encoding: bool,
) -> Vec<u8> {
    let mut out = format!("{method} {target} HTTP/1.1\r\n").into_bytes();
    for (key, value) in &head.headers {
        let lower = key.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "proxy-connection"
                | "proxy-authorization"
                | "connection"
                | "content-length"
                | "transfer-encoding"
        ) {
            continue;
        }
        if identity_encoding && lower == "accept-encoding" {
            continue;
        }
        out.extend_from_slice(format!("{key}: {value}\r\n").as_bytes());
    }
    if identity_encoding {
        out.extend_from_slice(b"Accept-Encoding: identity\r\n");
    }
    out.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out.extend_from_slice(body);
    out
}

async fn forward_and_respond<U, C>(
    upstream: &mut U,
    client: &mut C,
    shared: &Arc<Shared>,
    host: &str,
    method: &str,
    url: &str,
    request_bytes: &[u8],
) -> Result<()>
where
    U: AsyncRead + AsyncWrite + Unpin,
    C: AsyncRead + AsyncWrite + Unpin,
{
    upstream.write_all(request_bytes).await?;
    let Some(head) = read_head(upstream).await? else {
        return Ok(());
    };
    let status: u16 = head
        .first_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);

    let no_body = method == "HEAD" || status == 204 || status == 304;
    let mut body = if no_body {
        Vec::new()
    } else if head.header("content-length").is_some()
        || head.header("transfer-encoding").is_some()
    {
        read_body(upstream, &head).await?
    } else {
        read_to_eof(upstream, head.rest.clone()).await?
    };

    if shared.whitelisted(host) && !body.is_empty() {
        let content_type = head
            .header("content-type")
            .unwrap_or("")
            .to_ascii_lowercase();
        let textish = content_type.is_empty()
            || ["text", "json", "javascript", "xml", "html"]
                .iter()
                .any(|t| content_type.contains(t));
        if textish {
            let shared = shared.clone();
            let (url, method, headers) =
                (url.to_string(), method.to_string(), head.headers.clone());
            body = tokio::task::spawn_blocking(move || {
                process_body(&shared, &url, &method, status, &headers, body)
            })
            .await?;
        }
    }

    let mut out = format!("{}\r\n", head.first_line).into_bytes();
    for (key, value) in &head.headers {
        let lower = key.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "transfer-encoding" | "content-length" | "connection" | "content-encoding"
        ) {
            continue;
        }
        out.extend_from_slice(format!("{key}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out.extend_from_slice(&body);
    client.write_all(&out).await?;
    client.flush().await?;
    Ok(())
}

fn split_host_port(authority: &str, default_port: u16) -> (String, u16) {
    if let Some((host, port)) = authority.rsplit_once(':') {
        if let Ok(port) = port.parse() {
            return (host.trim_matches(['[', ']']).to_string(), port);
        }
    }
    (authority.trim_matches(['[', ']']).to_string(), default_port)
}

async fn handle_conn(mut client: TcpStream, shared: Arc<Shared>) -> Result<()> {
    let Some(head) = read_head(&mut client).await? else {
        return Ok(());
    };
    let mut parts = head.first_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();

    if method == "CONNECT" {
        let (host, port) = split_host_port(&target, 443);
        if !shared.whitelisted(&host) {
            // 非白名单：直接隧道
            let (mut upstream, _) =
                connect_upstream(&host, port, shared.settings.mixed_port, true).await?;
            client
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await?;
            tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
            return Ok(());
        }

        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
        let acceptor = TlsAcceptor::from(leaf_config(&host)?);
        let mut tls_client = acceptor.accept(client).await?;

        // 解密后逐个处理 HTTP 请求（响应带 Connection: close，通常一个就结束）
        while let Some(req_head) = read_head(&mut tls_client).await? {
            let mut req_parts = req_head.first_line.split_whitespace();
            let req_method = req_parts.next().unwrap_or("GET").to_string();
            let path = req_parts.next().unwrap_or("/").to_string();
            let req_body = read_body(&mut tls_client, &req_head).await?;
            let (upstream, _) =
                connect_upstream(&host, port, shared.settings.mixed_port, true).await?;
            let server_name = ServerName::try_from(host.as_str())
                .map_err(|_| anyhow::anyhow!("invalid host {host}"))?;
            let mut tls_upstream = tls_connector().connect(server_name, upstream).await?;
            let url = format!("https://{host}{path}");
            let request =
                build_request(&req_method, &path, &req_head, &req_body, true);
            forward_and_respond(
                &mut tls_upstream,
                &mut tls_client,
                &shared,
                &host,
                &req_method,
                &url,
                &request,
            )
            .await?;
        }
        return Ok(());
    }

    // 普通 HTTP：绝对 URI 或 origin-form + Host 头
    let (host, port, path) = if let Some(rest) = target.strip_prefix("http://") {
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = split_host_port(authority, 80);
        (host, port, path.to_string())
    } else {
        let authority = head.header("host").unwrap_or_default().to_string();
        let (host, port) = split_host_port(&authority, 80);
        (host, port, target.clone())
    };
    if host.is_empty() {
        anyhow::bail!("no host in request");
    }
    let req_body = read_body(&mut client, &head).await?;
    let (mut upstream, via_proxy) =
        connect_upstream(&host, port, shared.settings.mixed_port, false).await?;
    // 经 mihomo 时发绝对 URI，直连发 origin-form
    let forward_target = if via_proxy {
        format!("http://{host}:{port}{path}")
    } else {
        path.clone()
    };
    let url = format!("http://{host}{path}");
    let request = build_request(
        &method,
        &forward_target,
        &head,
        &req_body,
        shared.whitelisted(&host),
    );
    forward_and_respond(
        &mut upstream,
        &mut client,
        &shared,
        &host,
        &method,
        &url,
        &request,
    )
    .await
}
