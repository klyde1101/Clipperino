use std::net::IpAddr;
use std::process::Stdio;
use std::time::Duration;
use url::{Host, Url};

use crate::analyzer::{is_non_public_ip, read_stream_capped, validate_thumbnail_url};
use crate::sidecar::{hidden_command, kill_process_tree, resolve_system32_binary};

const MAX_HTML_BYTES: &str = "4194304"; // 4 MiB HTML fetch cap
const MAX_HTML_BYTES_USIZE: usize = 4 * 1024 * 1024;
const MAX_API_JSON_BYTES_USIZE: usize = 256 * 1024;

const AD_OR_NON_VIDEO_HOSTS: &[&str] = &[
    "google.com",
    "googletagmanager.com",
    "googlesyndication.com",
    "doubleclick.net",
    "facebook.com",
    "twitter.com",
    "cloudflare.com",
    "challenges.cloudflare.com",
    "hcaptcha.com",
    "recaptcha.net",
    "disqus.com",
    "exoclick.com",
    "juicyads.com",
    "trafficjunky.net",
    "popads.net",
    "propellerads.com",
    "histats.com",
    "addthis.com",
    "gravatar.com",
    "greentrafsa.com",
    "realsrv.com",
    "tsyndicate.com",
    "adsterra.com",
    "hilltopads.net",
    "stripchat.com",
    "chaturbate.com",
    "bongacams.com",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavGuruCandidate {
    pub embed_url: String,
    pub referer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavGuruResolution {
    pub candidates: Vec<JavGuruCandidate>,
    pub page_title: Option<String>,
    pub page_thumbnail: Option<String>,
}

/// Validates a resolved third-party embed/stream URL from a `jav.guru` page.
/// Enforces HTTPS upgrade, standard ports (80/443), no credentials/control chars,
/// and blocks localhost, `.local`/`.internal`, and non-public IPv4/IPv6 literals.
pub fn validate_resolved_embed_url(raw_url: &str) -> Result<String, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err("Invalid resolved embed URL.".to_string());
    }
    let mut parsed = Url::parse(trimmed).map_err(|_| "Malformed embed URL.".to_string())?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err("Only http(s) embed URLs are allowed.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Embed URLs with embedded credentials are not allowed.".to_string());
    }
    if let Some(port) = parsed.port() {
        if port != 80 && port != 443 {
            return Err("Embed URL uses a disallowed non-standard port.".to_string());
        }
    }

    match parsed.host() {
        Some(Host::Domain(d)) => {
            let lower = d.to_ascii_lowercase();
            if lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
                || !lower.contains('.')
            {
                return Err("Embed URL targets a local/internal host.".to_string());
            }
        }
        Some(Host::Ipv4(v4)) => {
            if is_non_public_ip(IpAddr::V4(v4)) {
                return Err("Embed URL targets a non-public IPv4 address.".to_string());
            }
        }
        Some(Host::Ipv6(v6)) => {
            if is_non_public_ip(IpAddr::V6(v6)) {
                return Err("Embed URL targets a non-public IPv6 address.".to_string());
            }
        }
        None => return Err("Embed URL is missing a host.".to_string()),
    }

    if parsed.scheme() == "http" {
        let _ = parsed.set_scheme("https");
        if parsed.port() == Some(80) {
            let _ = parsed.set_port(None);
        }
    }

    Ok(parsed.to_string())
}

/// Performs DNS resolution on a validated embed URL and rejects any host resolving
/// to loopback, RFC1918, CGNAT, link-local, or ULA addresses (SSRF / DNS rebinding defense).
pub async fn verify_embed_host_is_public(validated_embed_url: &str) -> Result<(), String> {
    let parsed = Url::parse(validated_embed_url).map_err(|_| "Malformed embed URL.".to_string())?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "Embed URL missing host.".to_string())?;
    let port = parsed.port_or_known_default().unwrap_or(443);

    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| format!("Failed to resolve embed host '{host}': {e}"))?;

    let mut saw_any = false;
    for addr in addrs {
        saw_any = true;
        if is_non_public_ip(addr.ip()) {
            return Err(format!(
                "Refusing embed URL: host '{host}' resolved to non-public IP."
            ));
        }
    }
    if !saw_any {
        return Err(format!("Embed host '{host}' did not resolve to any address."));
    }
    Ok(())
}

/// Detects Cloudflare Turnstile, reCAPTCHA, hCaptcha, or bot-check interstitials.
/// Clipperino never attempts to solve or bypass anti-bot challenges.
pub fn is_antibot_or_captcha_page(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let markers = [
        "cf-turnstile",
        "challenges.cloudflare.com",
        "<title>just a moment...</title>",
        "checking your browser before accessing",
        "attention required! | cloudflare",
        "cf-chl-bypass",
        "g-recaptcha",
        "h-captcha",
    ];
    markers.iter().any(|m| lower.contains(m))
}

fn is_ad_or_ignored_host(url_str: &str) -> bool {
    let Ok(parsed) = Url::parse(url_str) else {
        return true;
    };
    let Some(host) = parsed.host_str() else {
        return true;
    };
    let lower_host = host.to_ascii_lowercase();
    if lower_host.starts_with("creative.")
        || lower_host.starts_with("ads.")
        || lower_host.starts_with("ad.")
        || lower_host.starts_with("syndication.")
        || AD_OR_NON_VIDEO_HOSTS
            .iter()
            .any(|bad| lower_host == *bad || lower_host.ends_with(&format!(".{bad}")))
    {
        return true;
    }

    let lower_full = url_str.to_ascii_lowercase();
    const AD_URL_MARKERS: &[&str] = &[
        "/widgets/v4/",
        "/widgets/",
        "campaignid=",
        "campaigntype=",
        "smartpop",
        "banneriframe",
        "traffictype=",
        "trafficsubtype=",
        "popunder",
        "creativeid=",
    ];
    AD_URL_MARKERS.iter().any(|m| lower_full.contains(m))
}

/// Higher score = higher priority when trying jav.guru streaming embeds (Stream VO, Stream LU, Stream SB, etc.).
fn stream_host_priority(url_str: &str) -> u8 {
    let lower = url_str.to_ascii_lowercase();
    if lower.contains(".m3u8") || lower.contains(".mp4") {
        return 100;
    }
    let known_hosts = [
        "voe.",
        "jilliandescribecompany",
        "maxfinishseveral",
        "streamwish",
        "sfastwish",
        "wishfast",
        "filelions",
        "lulustream",
        "luluvdo",
        "luluvid",
        "streamsb",
        "sbembed",
        "sbfast",
        "watchsb",
        "filemoon",
        "dood",
        "ds2play",
        "mixdrop",
        "streamtape",
        "vidhide",
        "earnvids",
        "turbovid",
        "javlion",
        "stbhg",
        "streamhg",
    ];
    if known_hosts.iter().any(|h| lower.contains(h)) {
        return 80;
    }
    if lower.contains("/e/") || lower.contains("/embed") || lower.contains("/v/") {
        return 50;
    }
    10
}

fn is_javguru_internal_url(url_str: &str) -> bool {
    Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
        .map(|h| h == "jav.guru" || h.ends_with(".jav.guru"))
        .unwrap_or(false)
}

/// Minimal RFC 4648 base64 decoder (standard & URL-safe) without external dependencies.
pub fn decode_base64_utf8(input: &str) -> Option<String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;

    for b in clean {
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }

    String::from_utf8(out).ok()
}

fn decode_basic_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("\\/", "/")
}

fn extract_quoted_value_after(haystack: &str, needle: &str) -> Option<String> {
    let idx = haystack.find(needle)?;
    let rest = &haystack[idx + needle.len()..];
    let rest = rest.trim_start();
    let quote = rest.bytes().next()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(quote as char)?;
    Some(inner[..end].to_string())
}

pub fn extract_page_metadata(html: &str) -> (Option<String>, Option<String>) {
    extract_page_metadata_with_base(html, None)
}

pub fn extract_page_metadata_with_base(
    html: &str,
    base_url: Option<&str>,
) -> (Option<String>, Option<String>) {
    let mut title = None;
    let mut thumb = None;

    // Look for og:title / <title>
    let lower = html.to_ascii_lowercase();
    if let Some(pos) = lower
        .find("property=\"og:title\"")
        .or_else(|| lower.find("property='og:title'"))
    {
        let slice = &html[pos..html.len().min(pos + 512)];
        if let Some(val) = extract_quoted_value_after(slice, "content=") {
            let cleaned = decode_basic_html_entities(val.trim());
            if !cleaned.is_empty() {
                title = Some(cleaned);
            }
        }
    }
    if title.is_none() {
        if let Some(start) = lower.find("<title>") {
            let rest = &html[start + 7..];
            if let Some(end) = rest.to_ascii_lowercase().find("</title>") {
                let cleaned = decode_basic_html_entities(rest[..end].trim());
                if !cleaned.is_empty() {
                    title = Some(cleaned);
                }
            }
        }
    }

    if let Some(pos) = lower
        .find("property=\"og:image\"")
        .or_else(|| lower.find("property='og:image'"))
    {
        let slice = &html[pos..html.len().min(pos + 512)];
        if let Some(val) = extract_quoted_value_after(slice, "content=") {
            let cleaned = decode_basic_html_entities(val.trim());
            thumb = validate_thumbnail_url(&cleaned).or_else(|| {
                let base = Url::parse(base_url?).ok()?;
                let joined = base.join(&cleaned).ok()?;
                validate_thumbnail_url(joined.as_str())
            });
        }
    }

    (title, thumb)
}

/// Extracts candidate player/embed/stream URLs from `jav.guru` HTML in priority order:
/// 1. Direct `.m3u8` / `.mp4` stream URLs
/// 2. Base64-encoded `iframe_url` JSON fields (common `jav.guru` pattern)
/// 3. `<iframe ... src="...">` and `data-src` URLs (filtering ad/tracker hosts)
pub fn extract_javguru_candidates(html: &str) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    let mut push_unique = |raw: &str| {
        let cleaned = decode_basic_html_entities(raw.trim());
        let normalized = if cleaned.starts_with("//") {
            format!("https:{cleaned}")
        } else {
            cleaned
        };
        if let Ok(valid) = validate_resolved_embed_url(&normalized) {
            if !is_ad_or_ignored_host(&valid) && !candidates.contains(&valid) {
                candidates.push(valid);
            }
        }
    };

    // 1. Direct .m3u8 and .mp4 URLs embedded in scripts/players/<source> tags
    let mut scan = html;
    while let Some(pos) = scan.find("https://") {
        let tail = &scan[pos..];
        let end = tail
            .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\n' | '\r' | ')' | ';'))
            .unwrap_or(tail.len());
        let token = &tail[..end];
        let lower_tok = token.to_ascii_lowercase();
        if lower_tok.contains(".m3u8") || lower_tok.contains(".mp4") {
            push_unique(token);
        }
        scan = &tail[end.max(8)..];
    }

    // 2. Base64-encoded `"iframe_url":"..."` entries used by jav.guru player tabs
    let mut b64_scan = html;
    while let Some(pos) = b64_scan.find("\"iframe_url\"") {
        let after_key = &b64_scan[pos + "\"iframe_url\"".len()..];
        if let Some(colon) = after_key.find(':') {
            let after_colon = after_key[colon + 1..].trim_start();
            if let Some(val) = after_colon
                .strip_prefix('"')
                .and_then(|s| s.split('"').next())
            {
                let unescaped = decode_basic_html_entities(val);
                if unescaped.starts_with("http://")
                    || unescaped.starts_with("https://")
                    || unescaped.starts_with("//")
                {
                    push_unique(&unescaped);
                } else if let Some(decoded) = decode_base64_utf8(&unescaped) {
                    push_unique(&decoded);
                }
            }
        }
        b64_scan = after_key;
    }

    // 3. Standard <iframe ... src="..."> / data-src="..." tags
    let lower = html.to_ascii_lowercase();
    let mut offset = 0usize;
    while let Some(rel) = lower[offset..].find("<iframe") {
        let tag_start = offset + rel;
        let Some(tag_end_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_slice = &html[tag_start..tag_start + tag_end_rel + 1];
        for attr in ["data-src=", "src="] {
            if let Some(val) = extract_quoted_value_after(tag_slice, attr) {
                push_unique(&val);
            }
        }
        offset = tag_start + tag_end_rel + 1;
    }

    // 4. JavaScript dynamic iframe assignments: `iframe.src = "https://..."` (e.g. Sulasok TV)
    let mut js_offset = 0usize;
    while let Some(rel) = lower[js_offset..].find(".src") {
        let pos = js_offset + rel + 4;
        let tail = &html[pos..html.len().min(pos + 512)];
        let trimmed = tail.trim_start();
        if let Some(after_eq) = trimmed.strip_prefix('=') {
            let after_eq = after_eq.trim_start();
            if let Some(q) = after_eq.bytes().next().filter(|b| *b == b'"' || *b == b'\'') {
                let inner = &after_eq[1..];
                if let Some(end) = inner.find(q as char) {
                    let val = &inner[..end];
                    if val.starts_with("http://")
                        || val.starts_with("https://")
                        || val.starts_with("//")
                    {
                        push_unique(val);
                    }
                }
            }
        }
        js_offset = pos;
    }

    candidates
}

async fn fetch_html_https(url: &str, referer: Option<&str>) -> Result<String, String> {
    verify_embed_host_is_public(url).await?;

    let curl_bin = resolve_system32_binary("curl.exe");
    let mut cmd = hidden_command(&curl_bin);
    cmd.args([
        "-fsSL",
        "-4",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-redirs",
        "3",
        "--max-filesize",
        MAX_HTML_BYTES,
        "--max-time",
        "20",
        "-H",
        "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        "-H",
        "Accept-Language: en-US,en;q=0.9",
    ]);
    if let Some(r) = referer {
        cmd.args(["-e", r]);
    }
    cmd.arg("--");
    cmd.arg(url);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to fetch page: {e}"))?;
    let pid = child.id();
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let run_bounded = async {
        let stdout_fut = async {
            match stdout_pipe {
                Some(pipe) => {
                    let res = read_stream_capped(pipe, MAX_HTML_BYTES_USIZE).await;
                    if let Ok((_, true)) = &res {
                        if let Some(p) = pid {
                            kill_process_tree(p).await;
                        }
                    }
                    res
                }
                None => Ok((Vec::new(), false)),
            }
        };
        let stderr_fut = async {
            match stderr_pipe {
                Some(pipe) => read_stream_capped(pipe, 64 * 1024).await,
                None => Ok((Vec::new(), false)),
            }
        };
        tokio::join!(child.wait(), stdout_fut, stderr_fut)
    };

    let (status_res, stdout_res, stderr_res) =
        match tokio::time::timeout(Duration::from_secs(25), run_bounded).await {
            Ok(v) => v,
            Err(_) => {
                if let Some(p) = pid {
                    kill_process_tree(p).await;
                }
                return Err("Timed out fetching remote video page.".to_string());
            }
        };

    let status = status_res.map_err(|e| format!("Failed waiting for curl: {e}"))?;
    let (stdout_bytes, capped) =
        stdout_res.map_err(|e| format!("Failed reading page HTML: {e}"))?;
    if capped {
        return Err("Remote page HTML exceeded 4 MiB safety limit.".to_string());
    }
    let (stderr_bytes, _) = stderr_res.unwrap_or((Vec::new(), false));

    let body = String::from_utf8_lossy(&stdout_bytes).to_string();
    if is_antibot_or_captcha_page(&body) {
        return Err(
            "Target site returned an anti-bot or CAPTCHA challenge. Clipperino does not bypass bot checks."
                .to_string(),
        );
    }
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes).trim().to_string();
        if stderr.contains("403") || stderr.contains("503") {
            return Err(
                "Target site blocked automated access (HTTP 403/503 anti-bot gate). Clipperino does not bypass bot checks."
                    .to_string(),
            );
        }
        return Err(format!(
            "Failed to fetch remote page: {}",
            if stderr.is_empty() {
                "network error"
            } else {
                &stderr
            }
        ));
    }

    Ok(body)
}

/// Resolves a `jav.guru` video page URL into a prioritized list of SSRF-verified
/// third-party embed/stream candidates (e.g. Stream VO, Stream LU, Stream SB) with
/// appropriate `--referer` headers for `yt-dlp`, following at most 1 intermediate `jav.guru` hop per tab.
pub async fn resolve_javguru_embed(page_url: &str) -> Result<JavGuruResolution, String> {
    let html = fetch_html_https(page_url, None).await?;
    let (page_title, page_thumbnail) = extract_page_metadata(&html);
    let raw_candidates = extract_javguru_candidates(&html);

    if raw_candidates.is_empty() {
        return Err(
            "Could not locate an embedded video player on this jav.guru page (page layout may have changed or require JS interaction)."
                .to_string(),
        );
    }

    let mut resolved: Vec<JavGuruCandidate> = Vec::new();
    let mut push_verified = |embed_url: String, referer: String| {
        if !resolved.iter().any(|c| c.embed_url == embed_url) {
            resolved.push(JavGuruCandidate { embed_url, referer });
        }
    };

    // Follow up to 6 candidates (including jav.guru internal bridge tabs for Stream SB / Stream VO / Stream LU)
    let mut bridge_hops = 0usize;
    for cand in raw_candidates.into_iter().take(8) {
        if is_javguru_internal_url(&cand) {
            if bridge_hops >= 5 {
                continue;
            }
            bridge_hops += 1;
            if let Ok(bridge_html) = fetch_html_https(&cand, Some(page_url)).await {
                for hop_cand in extract_javguru_candidates(&bridge_html) {
                    if !is_javguru_internal_url(&hop_cand)
                        && verify_embed_host_is_public(&hop_cand).await.is_ok()
                    {
                        push_verified(hop_cand, cand.clone());
                    }
                }
            }
        } else if verify_embed_host_is_public(&cand).await.is_ok() {
            push_verified(cand, page_url.to_string());
        }
    }

    if resolved.is_empty() {
        return Err(
            "jav.guru stream tabs (Stream SB / VO / LU) did not yield a reachable external video player URL."
                .to_string(),
        );
    }

    // Prioritize known streaming hosts (VOE, LuluStream, StreamWish, StreamSB, FileMoon, .m3u8, etc.)
    resolved.sort_by(|a, b| {
        stream_host_priority(&b.embed_url).cmp(&stream_host_priority(&a.embed_url))
    });

    Ok(JavGuruResolution {
        candidates: resolved,
        page_title,
        page_thumbnail,
    })
}

/// Resolves a Vidara embed URL (`https://vidara.to/e/<filecode>`) via its public
/// `/api/stream` JSON endpoint into a direct SSRF-verified HLS `.m3u8` URL + thumbnail.
async fn resolve_vidara_stream(embed_url: &str) -> Option<(String, Option<String>)> {
    let parsed = Url::parse(embed_url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let clean_host = host.strip_prefix("www.").unwrap_or(&host);
    if !matches!(clean_host, "vidara.to" | "vidara.so" | "pioqthn.com") {
        return None;
    }
    let segs: Vec<&str> = parsed.path().split('/').filter(|s| !s.is_empty()).collect();
    let filecode = match segs.as_slice() {
        ["e", code] | ["v", code] => *code,
        _ => return None,
    };
    if filecode.is_empty()
        || filecode.len() > 64
        || !filecode
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }

    let api_url = format!("https://{clean_host}/api/stream");
    verify_embed_host_is_public(&api_url).await.ok()?;
    let body_json = format!(r#"{{"filecode":"{filecode}","device":"web","codecs":[]}}"#);

    let curl_bin = resolve_system32_binary("curl.exe");
    let mut cmd = hidden_command(&curl_bin);
    cmd.args([
        "-fsS",
        "-4",
        "--proto",
        "=https",
        "--max-filesize",
        "262144",
        "--max-time",
        "15",
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "-H",
        "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        "-e",
        embed_url,
        "-d",
        &body_json,
        "--",
        &api_url,
    ]);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::null());

    let mut child = cmd.spawn().ok()?;
    let pid = child.id();
    let stdout_pipe = child.stdout.take()?;

    let (status_res, stdout_res) = tokio::time::timeout(Duration::from_secs(20), async {
        let stdout_fut = async {
            let res = read_stream_capped(stdout_pipe, MAX_API_JSON_BYTES_USIZE).await;
            if let Ok((_, true)) = &res {
                if let Some(p) = pid {
                    kill_process_tree(p).await;
                }
            }
            res
        };
        tokio::join!(child.wait(), stdout_fut)
    })
    .await
    .ok()?;

    let status = status_res.ok()?;
    let (stdout_bytes, capped) = stdout_res.ok()?;
    if !status.success() || capped {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&stdout_bytes).ok()?;
    let raw_stream = json.get("streaming_url")?.as_str()?;
    let clean_stream = validate_resolved_embed_url(raw_stream).ok()?;
    verify_embed_host_is_public(&clean_stream).await.ok()?;
    let thumb = json
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .and_then(validate_thumbnail_url);
    Some((clean_stream, thumb))
}

/// Resolves a Sulasok TV (`sulasok.mom` / `sulasokvid.icu` / `sulasok.tv`) video page
/// into prioritized SSRF-verified stream/embed candidates + `--referer`, with the page
/// itself appended as a final fallback for `yt-dlp`'s generic extractor.
pub async fn resolve_sulasok_embed(page_url: &str) -> Result<JavGuruResolution, String> {
    let html = fetch_html_https(page_url, None).await?;
    let (page_title, mut page_thumbnail) = extract_page_metadata_with_base(&html, Some(page_url));
    let raw_candidates = extract_javguru_candidates(&html);

    let mut resolved: Vec<JavGuruCandidate> = Vec::new();
    for cand in raw_candidates.into_iter().take(8) {
        if verify_embed_host_is_public(&cand).await.is_ok() {
            // If this is a Vidara embed (`vidara.to/e/<id>`), resolve its direct HLS master.m3u8 first
            if let Some((hls_url, vidara_thumb)) = resolve_vidara_stream(&cand).await {
                if page_thumbnail.is_none() {
                    page_thumbnail = vidara_thumb;
                }
                if !resolved.iter().any(|c| c.embed_url == hls_url) {
                    resolved.push(JavGuruCandidate {
                        embed_url: hls_url,
                        referer: page_url.to_string(),
                    });
                }
            }
            if !resolved.iter().any(|c| c.embed_url == cand) {
                resolved.push(JavGuruCandidate {
                    embed_url: cand,
                    referer: page_url.to_string(),
                });
            }
        }
    }

    resolved.sort_by(|a, b| {
        stream_host_priority(&b.embed_url).cmp(&stream_host_priority(&a.embed_url))
    });

    // Final fallback: let yt-dlp's generic extractor try the page directly
    if !resolved.iter().any(|c| c.embed_url == page_url) {
        resolved.push(JavGuruCandidate {
            embed_url: page_url.to_string(),
            referer: page_url.to_string(),
        });
    }

    Ok(JavGuruResolution {
        candidates: resolved,
        page_title,
        page_thumbnail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_and_extracts_javguru_embeds_filtering_ads() {
        // base64("https://streamwish.to/e/abc123") = "aHR0cHM6Ly9zdHJlYW13aXNoLnRvL2UvYWJjMTIz"
        let html = r#"
        <html>
          <head>
            <meta property="og:title" content="Sample Title &amp; Clip" />
            <meta property="og:image" content="https://cdn.jav.guru/thumb.jpg" />
          </head>
          <body>
            <script>
              var data = {"iframe_url":"aHR0cHM6Ly9zdHJlYW13aXNoLnRvL2UvYWJjMTIz"};
            </script>
            <iframe src="https://ads.doubleclick.net/banner"></iframe>
            <iframe src="https://creative.greentrafsa.com/widgets/v4/Universal?autoplay=all&amp;campaignType=smartpop&amp;trafficType=bannerIframeOrJS"></iframe>
            <iframe data-src="https://filemoon.sx/e/xyz987"></iframe>
            <script>iframe.src = "https://vidara.to/e/62db254bbfa7";</script>
            <iframe src="http://127.0.0.1:8080/ssrf"></iframe>
          </body>
        </html>
        "#;

        let (title, thumb) = extract_page_metadata(html);
        assert_eq!(title.as_deref(), Some("Sample Title & Clip"));
        assert_eq!(thumb.as_deref(), Some("https://cdn.jav.guru/thumb.jpg"));

        let embeds = extract_javguru_candidates(html);
        assert_eq!(
            embeds,
            vec![
                "https://streamwish.to/e/abc123".to_string(),
                "https://filemoon.sx/e/xyz987".to_string(),
                "https://vidara.to/e/62db254bbfa7".to_string(),
            ]
        );
    }

    #[test]
    fn detects_antibot_and_captcha_pages() {
        assert!(is_antibot_or_captcha_page(
            "<html><title>Just a moment...</title><div class=\"cf-turnstile\"></div></html>"
        ));
        assert!(is_antibot_or_captcha_page(
            "<script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\"></script>"
        ));
        assert!(!is_antibot_or_captcha_page(
            "<html><title>Normal Video Page</title><iframe src=\"https://voe.sx/e/123\"></iframe></html>"
        ));
    }

    #[test]
    fn embed_url_validator_blocks_ssrf_and_upgrades_http() {
        let ok = validate_resolved_embed_url("http://voe.sx/e/abc123").unwrap();
        assert_eq!(ok, "https://voe.sx/e/abc123");

        let blocked = [
            "http://127.0.0.1/e/1",
            "https://169.254.169.254/latest/meta-data/",
            "https://192.168.1.1/video",
            "https://localhost/embed",
            "https://printer.local/embed",
            "https://voe.sx:8443/e/1",
            "https://user:pass@voe.sx/e/1",
            "file:///etc/passwd",
            "--exec=calc",
        ];
        for bad in blocked {
            assert!(
                validate_resolved_embed_url(bad).is_err(),
                "Embed URL should be rejected: {bad}"
            );
        }
    }
}
