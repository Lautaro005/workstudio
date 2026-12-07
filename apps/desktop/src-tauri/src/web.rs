//! WorkStudio's own web tools: search (DuckDuckGo, with Wikipedia as a fallback) and reading a page
//! as plain text. They run inside the app, so they need no API key and no other program.

use serde_json::{json, Value};
use std::time::Duration;

pub fn tool_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "web__search",
            "description": "[web] Search the web. Returns titles, URLs and snippets. Use web__fetch to read a result.",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string"},
                "max_results": {"type": "integer", "minimum": 1, "maximum": 20}
            }, "required": ["query"]}
        }),
        json!({
            "name": "web__fetch",
            "description": "[web] Download a web page and return its readable text. Use offset to read further in long pages.",
            "inputSchema": {"type": "object", "properties": {
                "url": {"type": "string"},
                "offset": {"type": "integer", "minimum": 0}
            }, "required": ["url"]}
        }),
    ]
}

/// True for addresses on the public internet. Loopback, private (RFC 1918, ULA), link-local (cloud
/// metadata at 169.254.169.254), CGNAT, multicast, documentation and unspecified ones are not.
pub fn is_public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1])) // CGNAT 100.64/10
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // benchmarking
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (s[0] == 0x2001 && s[1] == 0x0db8)) // documentation
        }
    }
}

/// Resolves a host and keeps only public addresses. Every connection of the web tools (including
/// each redirect) goes through it, so a page or a prompt can't make `web__fetch` read the user's
/// local apps (brain, Lumina, llama.cpp…) or the network around them (SSRF), even with DNS tricks.
fn public_only(netloc: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
    use std::net::ToSocketAddrs;
    let addrs: Vec<_> = netloc
        .to_socket_addrs()?
        .filter(|a| is_public_ip(a.ip()))
        .collect();
    if addrs.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "web tools only reach public internet addresses (local and private networks are blocked)",
        ));
    }
    Ok(addrs)
}

/// ureq resolver that keeps only public addresses (see `public_only`). It is used for every
/// connection of the agent, redirects included.
#[derive(Debug)]
struct PublicOnly;

impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let host = uri.host().ok_or(ureq::Error::HostNotFound)?;
        let port = uri.port_u16().unwrap_or(match uri.scheme_str() {
            Some("http") => 80,
            _ => 443,
        });
        // An IPv6 literal comes with brackets in the URI; `to_socket_addrs` wants them too.
        let netloc = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        };
        let mut out = self.empty();
        for a in public_only(&netloc)?.into_iter().take(16) {
            out.push(a);
        }
        Ok(out)
    }
}

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15")
        .max_redirects(5)
        // A proxy would resolve the host itself and skip `PublicOnly`.
        .proxy(None)
        .build();
    ureq::Agent::with_parts(
        config,
        ureq::unversioned::transport::DefaultConnector::new(),
        PublicOnly,
    )
}

pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn entities(s: &str) -> String {
    let mut t = s
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    // Numeric entities.
    while let Some(i) = t.find("&#") {
        let Some(j) = t[i..].find(';') else { break };
        let code = &t[i + 2..i + j];
        let ch = if let Some(h) = code.strip_prefix('x').or_else(|| code.strip_prefix('X')) {
            u32::from_str_radix(h, 16).ok()
        } else {
            code.parse().ok()
        }
        .and_then(char::from_u32);
        match ch {
            Some(c) => t.replace_range(i..i + j + 1, &c.to_string()),
            None => break,
        }
    }
    t.replace("&amp;", "&")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

struct Hit {
    title: String,
    url: String,
    snippet: String,
}

fn ddg(query: &str, max: usize) -> anyhow::Result<Vec<Hit>> {
    let html = agent()
        .get(&format!(
            "https://html.duckduckgo.com/html/?q={}",
            encode(query)
        ))
        .call()?
        .into_body()
        .read_to_string()?;
    let mut hits = Vec::new();
    for block in html.split("class=\"result__a\"").skip(1) {
        let Some(h) = block.find("href=\"") else {
            continue;
        };
        let rest = &block[h + 6..];
        let Some(end) = rest.find('"') else { continue };
        let mut url = entities(&rest[..end]);
        if let Some(i) = url.find("uddg=") {
            let u = &url[i + 5..];
            url = decode(u.split('&').next().unwrap_or(u));
        }
        if url.starts_with("//") {
            url = format!("https:{url}");
        }
        if url.contains("duckduckgo.com/y.js") {
            continue; // ads
        }
        let title = rest[end..]
            .split_once('>')
            .and_then(|(_, t)| t.split_once("</a>"))
            .map(|(t, _)| strip_tags(t))
            .unwrap_or_default();
        let snippet = block
            .split_once("result__snippet")
            .and_then(|(_, t)| t.split_once('>'))
            .and_then(|(_, t)| t.split_once("</a>"))
            .map(|(t, _)| strip_tags(t))
            .unwrap_or_default();
        hits.push(Hit {
            title,
            url,
            snippet,
        });
        if hits.len() >= max {
            break;
        }
    }
    Ok(hits)
}

fn wikipedia(query: &str, max: usize) -> anyhow::Result<Vec<Hit>> {
    let lang = if crate::settings::english() {
        "en"
    } else {
        "es"
    };
    let v: Value = agent()
        .get(&format!(
            "https://{lang}.wikipedia.org/w/api.php?action=query&list=search&format=json&srlimit={max}&srsearch={}",
            encode(query)
        ))
        .call()?
        .into_body()
        .read_json()?;
    Ok(v["query"]["search"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let title = r["title"].as_str().unwrap_or("").to_string();
            Hit {
                url: format!(
                    "https://{lang}.wikipedia.org/wiki/{}",
                    title.replace(' ', "_")
                ),
                snippet: strip_tags(r["snippet"].as_str().unwrap_or("")),
                title,
            }
        })
        .collect())
}

pub fn search(query: &str, max: usize) -> anyhow::Result<String> {
    anyhow::ensure!(!query.trim().is_empty(), "Empty query");
    let max = max.clamp(1, 20);
    let mut hits = ddg(query, max).unwrap_or_default();
    if hits.is_empty() {
        hits = wikipedia(query, max)?;
    }
    if hits.is_empty() {
        return Ok(format!("No results for «{query}»."));
    }
    Ok(hits
        .iter()
        .enumerate()
        .map(|(i, h)| format!("{}. {}\n   {}\n   {}", i + 1, h.title, h.url, h.snippet))
        .collect::<Vec<_>>()
        .join("\n\n"))
}

/// The readable text of an HTML page: no scripts, styles or tags; one line per block.
pub fn readable(html: &str) -> String {
    let mut s = html.to_string();
    for tag in [
        "script", "style", "noscript", "svg", "head", "nav", "footer",
    ] {
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(a) = lower.find(&format!("<{tag}")) else {
                break;
            };
            let close = format!("</{tag}>");
            let b = lower[a..]
                .find(&close)
                .map(|b| a + b + close.len())
                .unwrap_or(s.len());
            s.replace_range(a..b, " ");
        }
    }
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace())
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                if matches!(
                    name.as_str(),
                    "p" | "div"
                        | "br"
                        | "li"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "tr"
                        | "section"
                        | "article"
                        | "blockquote"
                        | "pre"
                ) {
                    out.push('\n');
                }
                if name == "li" && !tag.starts_with('/') {
                    out.push_str("- ");
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else {
            out.push(c);
        }
    }
    entities(&out)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn fetch(url: &str, offset: usize) -> anyhow::Result<String> {
    anyhow::ensure!(
        url.starts_with("http://") || url.starts_with("https://"),
        "Use an http(s) URL"
    );
    let mut res = agent().get(url).call()?;
    let kind = res.body().mime_type().unwrap_or("").to_string();
    let body = res.body_mut().read_to_string()?;
    let text = if kind.contains("html") || body.trim_start().starts_with('<') {
        readable(&body)
    } else {
        body
    };
    let chars: Vec<char> = text.chars().collect();
    const CHUNK: usize = 12_000;
    let start = offset.min(chars.len());
    let end = (start + CHUNK).min(chars.len());
    let mut out: String = chars[start..end].iter().collect();
    if end < chars.len() {
        out.push_str(&format!(
            "\n\n[{} of {} characters shown. Call web__fetch with offset {end} to read more.]",
            end - start,
            chars.len()
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_tools_never_reach_local_or_private_addresses() {
        for ip in [
            "127.0.0.1",
            "10.0.0.8",
            "192.168.1.1",
            "172.16.4.4",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip} should be blocked");
        }
        for ip in ["1.1.1.1", "140.82.112.3", "2606:4700:4700::1111"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip} should be allowed");
        }
        let err = fetch("http://127.0.0.1:8765/api/version", 0)
            .unwrap_err()
            .to_string();
        assert!(err.contains("public"), "{err}");
        assert!(fetch("http://localhost:47770/api/search", 0).is_err());
        assert!(fetch("http://[::1]:8765/api/version", 0).is_err());
        assert!(fetch("http://169.254.169.254/latest/meta-data/", 0).is_err());
        assert!(fetch("file:///etc/passwd", 0).is_err());
    }
    #[test]
    fn text_from_html() {
        let t = readable("<html><head><title>x</title></head><body><script>var a=1</script><h1>Hola &amp; chau</h1><p>uno<br>dos</p><ul><li>a</li></ul></body></html>");
        assert_eq!(t, "Hola & chau\nuno\ndos\n- a");
    }
    #[test]
    fn url_codec() {
        assert_eq!(encode("a b/ñ"), "a+b%2F%C3%B1");
        assert_eq!(decode("https%3A%2F%2Fx.com%2F%C3%B1"), "https://x.com/ñ");
    }
}
