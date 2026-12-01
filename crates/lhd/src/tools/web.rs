//! `web_fetch`: HTTP(S) GET of a public page as untrusted data (spec: web-fetch; design §5).
//!
//! Redirects are followed by hand (at most 5). Before every hop the host is resolved and every
//! address checked; the request then goes to the checked address only (the client pins the
//! host to it), so a DNS answer cannot change between the check and the connection.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::future::BoxFuture;
use lh_proto::Risk;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};

pub const MAX_REDIRECTS: usize = 5;
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const TIMEOUT: Duration = Duration::from_secs(15);

/// Whether an address may be fetched: not loopback, private, link-local, unique-local,
/// unspecified, CGNAT (100.64/10), multicast or broadcast.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_v4(v4);
            }
            let seg0 = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (seg0 & 0xffc0) == 0xfe80) // link local fe80::/10
        }
    }
}

fn is_public_v4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    !(v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64))
}

/// The tool. The address check is injectable so tests can serve pages from loopback.
pub struct WebFetch {
    allowed: Arc<dyn Fn(IpAddr) -> bool + Send + Sync>,
}

impl Default for WebFetch {
    fn default() -> Self {
        WebFetch::new()
    }
}

impl WebFetch {
    /// Public addresses only.
    pub fn new() -> WebFetch {
        WebFetch::with_address_check(Arc::new(is_public))
    }

    pub fn with_address_check(allowed: Arc<dyn Fn(IpAddr) -> bool + Send + Sync>) -> WebFetch {
        lh_models::init_tls();
        WebFetch { allowed }
    }

    /// Resolve `url`'s host and check every address; the address to connect to.
    async fn check(&self, url: &url::Url) -> Result<SocketAddr, String> {
        match url.scheme() {
            "http" | "https" => {}
            s => return Err(format!("scheme `{s}` not allowed; only http and https")),
        }
        let host = url.host().ok_or_else(|| format!("{url} has no host"))?;
        let port = url
            .port_or_known_default()
            .ok_or_else(|| format!("{url} has no port"))?;
        let addrs: Vec<SocketAddr> = match host {
            url::Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
            url::Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
            url::Host::Domain(d) => tokio::net::lookup_host((d, port))
                .await
                .map_err(|e| format!("cannot resolve {d}: {e}"))?
                .collect(),
        };
        if addrs.is_empty() {
            return Err(format!("cannot resolve {host}"));
        }
        if let Some(bad) = addrs.iter().find(|a| !(self.allowed)(a.ip())) {
            return Err(format!(
                "address not allowed: {host} resolves to {} (loopback, private and local network addresses are refused)",
                bad.ip()
            ));
        }
        Ok(addrs[0])
    }

    /// Fetch and render. Errors are messages for the model.
    pub async fn fetch(&self, start: &str) -> Result<String, String> {
        tokio::time::timeout(TIMEOUT, self.fetch_inner(start))
            .await
            .map_err(|_| format!("timed out after {} s", TIMEOUT.as_secs()))?
    }

    async fn fetch_inner(&self, start: &str) -> Result<String, String> {
        let mut url = url::Url::parse(start.trim()).map_err(|e| format!("invalid URL: {e}"))?;
        let mut hops = 0;
        loop {
            let addr = self.check(&url).await?;
            let mut b = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("little-helper/", env!("CARGO_PKG_VERSION")))
                .no_proxy();
            if let Some(url::Host::Domain(d)) = url.host() {
                b = b.resolve(d, addr);
            }
            let client = b.build().map_err(|e| format!("http client: {e}"))?;
            let resp = client
                .get(url.clone())
                .send()
                .await
                .map_err(|e| format!("request to {url} failed: {e}"))?;
            let status = resp.status();
            if status.is_redirection() {
                let Some(loc) = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    return Err(format!("{url} answered {status} without a Location"));
                };
                if hops >= MAX_REDIRECTS {
                    return Err(format!("more than {MAX_REDIRECTS} redirects"));
                }
                let next = url
                    .join(loc)
                    .map_err(|e| format!("invalid redirect target `{loc}`: {e}"))?;
                // The next hop is checked at the top of the loop before any request.
                self.check(&next)
                    .await
                    .map_err(|e| format!("redirect from {url} to {next} not followed: {e}"))?;
                url = next;
                hops += 1;
                continue;
            }
            return render(url.as_str(), resp).await;
        }
    }
}

#[derive(Debug, PartialEq)]
enum Body {
    Html,
    Text,
    Other,
}

fn classify(content_type: &str) -> Body {
    let ct = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if ct == "text/html" || ct == "application/xhtml+xml" {
        Body::Html
    } else if ct.is_empty()
        || ct.starts_with("text/")
        || ct == "application/json"
        || ct.ends_with("+json")
        || ct == "application/xml"
        || ct.ends_with("+xml")
        || ct == "application/javascript"
    {
        Body::Text
    } else {
        Body::Other
    }
}

async fn render(final_url: &str, resp: reqwest::Response) -> Result<String, String> {
    let status = resp.status();
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let declared = resp.content_length();
    let kind = classify(&ct);
    let mut head = format!(
        "URL: {final_url}\nStatus: {}\nContent-Type: {}\n",
        status.as_u16(),
        if ct.is_empty() { "unknown" } else { &ct }
    );
    let mut stream = resp.bytes_stream();
    let mut body: Vec<u8> = Vec::new();
    let mut size = 0usize;
    let mut cut = false;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("reading {final_url} failed: {e}"))?;
        size += chunk.len();
        if size > MAX_BYTES {
            cut = true;
            break;
        }
        if kind != Body::Other {
            body.extend_from_slice(&chunk);
        }
    }
    if kind == Body::Other {
        let size = match (declared, cut) {
            (Some(n), _) => format!("{n} bytes"),
            (None, true) => format!("more than {MAX_BYTES} bytes"),
            (None, false) => format!("{size} bytes"),
        };
        head.push_str(&format!(
            "\n[binary content not shown: type {}, size {size}]\n",
            if ct.is_empty() { "unknown" } else { &ct }
        ));
        return Ok(head);
    }
    if cut {
        head.push_str(&format!("[body cut at {MAX_BYTES} bytes]\n"));
    }
    let text = match kind {
        Body::Html => html2text::from_read(body.as_slice(), 100)
            .unwrap_or_else(|_| String::from_utf8_lossy(&body).into_owned()),
        _ => String::from_utf8_lossy(&body).into_owned(),
    };
    head.push('\n');
    head.push_str(&text);
    Ok(head)
}

impl Tool for WebFetch {
    fn name(&self) -> &str {
        "web_fetch"
    }

    fn description(&self) -> &str {
        "Fetch a public web page (HTTP GET) and return it as readable text with links. Starts with the final URL and HTTP status. Follows up to 5 redirects; local and private network addresses are refused; non-text content is only described."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"url": {"type": "string", "description": "http:// or https:// URL"}},
            "required": ["url"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn untrusted_output(&self) -> bool {
        true
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let url = args.get("url").and_then(Value::as_str).unwrap_or("");
            self.fetch(url).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_classes() {
        for a in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "::1",
            "::",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public(a.parse().unwrap()), "{a}");
        }
        for a in ["93.184.216.34", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public(a.parse().unwrap()), "{a}");
        }
    }

    #[test]
    fn content_types() {
        assert_eq!(classify("text/html; charset=utf-8"), Body::Html);
        assert_eq!(classify("application/json"), Body::Text);
        assert_eq!(classify("text/plain"), Body::Text);
        assert_eq!(classify("application/pdf"), Body::Other);
        assert_eq!(classify("image/png"), Body::Other);
    }

    #[tokio::test]
    async fn non_http_scheme_refused() {
        let e = WebFetch::new()
            .fetch("file:///etc/passwd")
            .await
            .unwrap_err();
        assert!(e.contains("scheme"), "{e}");
    }
}
