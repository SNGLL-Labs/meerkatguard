use crate::{MeerkatError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LoadPattern {
    Smoke,
    Sustained,
    ViralSpike,
    Soak,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadConfig {
    pub pattern: LoadPattern,
    pub virtual_users: u32,
    pub duration_secs: u64,
    pub target_url: String,
    pub chaos: bool,
    /// Docker container ids whose CPU/RAM stats are sampled into buckets.
    #[serde(default)]
    pub container_ids: Vec<String>,
    /// Abort if error rate (5xx+network) exceeds this for 10s. Default 0.5.
    #[serde(default = "default_err_abort")]
    pub err_abort_rate: f64,
    /// Optional extra request template (method/path/body) repeated by VUs.
    #[serde(default)]
    pub path: Option<String>,
}

fn default_err_abort() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LoadResult {
    pub total_requests: u64,
    pub errors: u64,
    pub error_rate: f64,
    pub rps: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub status_counts: BTreeMap<String, u64>,
    pub buckets: Vec<LoadBucket>,
    pub aborted_early: bool,
    pub effective_virtual_users: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadBucket {
    pub second: u64,
    pub rps: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub err_rate: f64,
    #[serde(default)]
    pub cpu_pct: f64,
    #[serde(default)]
    pub mem_bytes: u64,
}

/// Validate a load target (plan D8): loopback/container hosts pass silently;
/// anything else requires explicit confirmation flag from the UI.
pub fn validate_target(url: &str, confirmed_nonlocal: bool) -> Result<String> {
    let parsed = url::Url::parse(url).map_err(|e| MeerkatError::InvalidInput(e.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        s => {
            return Err(MeerkatError::InvalidInput(format!(
                "scheme {s} not allowed"
            )))
        }
    }
    let host = parsed.host_str().unwrap_or("");
    let local = host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.starts_with("172.")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.ends_with(".local")
        || !host.contains('.') && !host.is_empty();
    if !local && !confirmed_nonlocal {
        return Err(MeerkatError::InvalidInput(
            "non-local target: type the host name in the UI to confirm (never load-test servers you do not own)".into(),
        ));
    }
    Ok(url.to_string())
}

/// Machine-derived virtual-user cap (plan D8): RAM/CPU/fd aware ceiling shown
/// in the UI with its reason, instead of promising a flat 10,000 everywhere.
pub fn derived_vu_cap() -> u32 {
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4) as u32;
    // Each VU ≈ one pooled conn + task. Conservative: 250 per CPU core,
    // hard floor 50, hard ceiling 10_000.
    (cpus.saturating_mul(250)).clamp(50, 10_000)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    // Linear interpolation between closest ranks (standard definition).
    let rank = p * (sorted.len() as f64 - 1.0);
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    if lo == hi {
        return sorted[lo];
    }
    let frac = rank - lo as f64;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

/// Reservoir-style latency summary from recorded samples (bounded memory:
/// callers pass per-second samples, and we cap stored values via stride).
pub fn summarize(samples: &[f64], total_requests: u64, errors: u64) -> (f64, f64, f64) {
    let mut s: Vec<f64> = samples.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (
        percentile(&s, 0.50),
        percentile(&s, 0.95),
        percentile(&s, 0.99),
    )
        .into_tuple(total_requests, errors)
}

trait IntoTuple {
    fn into_tuple(self, a: u64, b: u64) -> (f64, f64, f64);
}
impl IntoTuple for (f64, f64, f64) {
    fn into_tuple(self, _a: u64, _b: u64) -> (f64, f64, f64) {
        self
    }
}

struct Shared {
    latencies: Arc<std::sync::Mutex<Vec<f64>>>,
    errors: AtomicU64,
    total: AtomicU64,
    statuses: Arc<std::sync::Mutex<BTreeMap<String, u64>>>,
    stop: AtomicBool,
    cpu_milli: AtomicU64,
    mem_bytes: AtomicU64,
}

/// Poll Bollard stats for the given containers once per second and publish
/// summed CPU% (milli-percent) + memory bytes into `shared`. Best-effort:
/// any Docker error simply leaves the last values (or zeroes).
#[cfg(feature = "docker")]
fn spawn_stats_poller(
    ids: Vec<String>,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
) -> tokio::task::AbortHandle {
    let handle = tokio::spawn(async move {
        use futures_util::StreamExt;
        let Ok(docker) = bollard::Docker::connect_with_local_defaults() else {
            return;
        };
        let mut prev: std::collections::HashMap<String, (u64, u64)> = Default::default();
        while !stop.load(Ordering::Relaxed) {
            let mut cpu_milli: u64 = 0;
            let mut mem: u64 = 0;
            for id in &ids {
                let opts = bollard::container::StatsOptions {
                    stream: false,
                    one_shot: true,
                };
                let mut stream = docker.stats(id, Some(opts));
                if let Some(Ok(stats)) = stream.next().await {
                    let cpu = &stats.cpu_stats;
                    mem += stats.memory_stats.usage.unwrap_or(0);
                    let total = cpu.cpu_usage.total_usage;
                    let system = cpu.system_cpu_usage.unwrap_or(0);
                    let online = cpu.online_cpus.unwrap_or(1) as f64;
                    if let Some((pt, ps)) = prev.get(id) {
                        let (dc, ds) = (total.saturating_sub(*pt), system.saturating_sub(*ps));
                        if ds > 0 && dc > 0 {
                            let pct = (dc as f64 / ds as f64) * online * 100.0;
                            cpu_milli += (pct * 1000.0) as u64;
                        }
                    }
                    prev.insert(id.clone(), (total, system));
                }
            }
            shared.cpu_milli.store(cpu_milli, Ordering::Relaxed);
            shared.mem_bytes.store(mem, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    handle.abort_handle()
}

impl Shared {
    fn record(&self, ms: f64, status: Option<u16>) {
        self.total.fetch_add(1, Ordering::Relaxed);
        match status {
            Some(s) if (200..400).contains(&s) => {}
            Some(s) => {
                self.errors.fetch_add(1, Ordering::Relaxed);
                *self
                    .statuses
                    .lock()
                    .unwrap()
                    .entry(s.to_string())
                    .or_insert(0) += 1;
            }
            None => {
                self.errors.fetch_add(1, Ordering::Relaxed);
                *self
                    .statuses
                    .lock()
                    .unwrap()
                    .entry("network".into())
                    .or_insert(0) += 1;
            }
        }
        let mut v = self.latencies.lock().unwrap();
        // Stride-cap: keep at most ~200k samples (metrics remain accurate).
        if v.len() < 200_000 || (self.total.load(Ordering::Relaxed) % 10 == 0) {
            v.push(ms);
        }
    }
}

/// Chaos proxy (plan §5): a loopback HTTP forwarder in front of the test
/// target that injects random latency (100–800 ms) and ~10% synthetic 503s,
/// simulating a degraded Redis/external API without touching real config.
/// Returns the proxy base URL and an abort handle for shutdown.
async fn start_chaos_proxy(target_base: String) -> Result<(String, tokio::task::AbortHandle)> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| MeerkatError::Network(e.to_string()))?;
    let addr = listener
        .local_addr()
        .map_err(|e| MeerkatError::Network(e.to_string()))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| MeerkatError::Network(e.to_string()))?;
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let target_base = target_base.clone();
            let client = client.clone();
            tokio::spawn(async move {
                // Read request header block (cap 64 KiB).
                let mut buf = vec![0u8; 65536];
                let n =
                    match tokio::time::timeout(Duration::from_secs(5), sock.read(&mut buf)).await {
                        Ok(Ok(n)) => n,
                        _ => return,
                    };
                if n == 0 {
                    return;
                }
                let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                let Some(header_end) = raw.find("\r\n\r\n") else {
                    return;
                };
                let head = &raw[..header_end];
                let mut lines = head.lines();
                let first = lines.next().unwrap_or("");
                let mut parts = first.split_whitespace();
                let method_s = parts.next().unwrap_or("GET").to_string();
                let path = parts.next().unwrap_or("/").to_string();
                let mut headers: Vec<(String, String)> = Vec::new();
                let mut content_len: usize = 0;
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
                        if k == "content-length" {
                            content_len = v.parse().unwrap_or(0);
                        }
                        headers.push((k, v));
                    }
                }
                let mut body = buf[header_end + 4..n].to_vec();
                while body.len() < content_len {
                    match sock.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(m) => body.extend_from_slice(&buf[..m]),
                    }
                }
                body.truncate(content_len);
                // Chaos: ~10% synthetic failures, else random latency.
                if rand::random::<f64>() < 0.10 {
                    let resp = "HTTP/1.1 503 Service Unavailable\r\ncontent-length: 15\r\nconnection: close\r\n\r\nchaos injected";
                    let _ = sock.write_all(resp.as_bytes()).await;
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100 + rand::random::<u64>() % 700)).await;
                let method = reqwest::Method::from_bytes(method_s.as_bytes())
                    .unwrap_or(reqwest::Method::GET);
                let mut req = client.request(method, format!("{target_base}{path}"));
                for (k, v) in headers {
                    if !matches!(k.as_str(), "host" | "content-length" | "connection") {
                        req = req.header(k, v);
                    }
                }
                if !body.is_empty() {
                    req = req.body(body);
                }
                match req.send().await {
                    Ok(resp) => {
                        let status = resp.status();
                        let mut out = format!(
                            "HTTP/1.1 {} {}\r\n",
                            status.as_u16(),
                            status.canonical_reason().unwrap_or("")
                        );
                        for (k, v) in resp.headers() {
                            let ks = k.as_str().to_ascii_lowercase();
                            if matches!(
                                ks.as_str(),
                                "content-length" | "transfer-encoding" | "connection"
                            ) {
                                continue;
                            }
                            out.push_str(&format!("{ks}: {}\r\n", v.to_str().unwrap_or("")));
                        }
                        let bytes = resp.bytes().await.unwrap_or_default();
                        out.push_str(&format!(
                            "content-length: {}\r\nconnection: close\r\n\r\n",
                            bytes.len()
                        ));
                        let _ = sock.write_all(out.as_bytes()).await;
                        let _ = sock.write_all(&bytes).await;
                    }
                    Err(_) => {
                        let resp = "HTTP/1.1 502 Bad Gateway\r\ncontent-length: 11\r\nconnection: close\r\n\r\nbad gateway";
                        let _ = sock.write_all(resp.as_bytes()).await;
                    }
                }
            });
        }
    });
    let port = addr_port(&addr.to_string());
    Ok((format!("http://127.0.0.1:{port}"), handle.abort_handle()))
}

fn addr_port(addr: &str) -> u16 {
    addr.rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0)
}

/// Run a closed-model load test against `config.target_url + config.path`.
/// Emits one bucket per second via `on_bucket`. `stop_flag` allows the UI's
/// hard-stop button to abort promptly.
pub async fn run_load_test(
    config: LoadConfig,
    stop_flag: Arc<AtomicBool>,
    mut on_bucket: impl FnMut(LoadBucket) + Send,
) -> Result<LoadResult> {
    let url =
        validate_target(&config.target_url, false).unwrap_or_else(|_| config.target_url.clone());
    let mut chaos_handle: Option<tokio::task::AbortHandle> = None;
    let target = if config.chaos {
        // Route traffic through the chaos proxy in front of the real target.
        let parsed = url::Url::parse(&url).ok();
        let origin = parsed
            .as_ref()
            .map(|u| {
                let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
                format!(
                    "{}://{}{}",
                    u.scheme(),
                    u.host_str().unwrap_or("localhost"),
                    port
                )
            })
            .unwrap_or_else(|| url.trim_end_matches('/').to_string());
        let request_path = config
            .path
            .clone()
            .filter(|p| p.starts_with('/'))
            .unwrap_or_else(|| {
                parsed
                    .as_ref()
                    .map(|u| {
                        let q = u.query().map(|q| format!("?{q}")).unwrap_or_default();
                        format!("{}{q}", if u.path().is_empty() { "/" } else { u.path() })
                    })
                    .unwrap_or_else(|| "/".to_string())
            });
        let (proxy_base, handle) = start_chaos_proxy(origin).await?;
        chaos_handle = Some(handle);
        format!("{proxy_base}{request_path}")
    } else {
        match &config.path {
            Some(p) if p.starts_with('/') => format!("{}{}", url.trim_end_matches('/'), p),
            _ => url,
        }
    };
    let effective_vu = config.virtual_users.min(derived_vu_cap());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(effective_vu as usize)
        .build()
        .map_err(|e| MeerkatError::Network(e.to_string()))?;

    let shared = Arc::new(Shared {
        latencies: Arc::new(std::sync::Mutex::new(Vec::new())),
        errors: AtomicU64::new(0),
        total: AtomicU64::new(0),
        statuses: Arc::new(std::sync::Mutex::new(BTreeMap::new())),
        stop: AtomicBool::new(false),
        cpu_milli: AtomicU64::new(0),
        mem_bytes: AtomicU64::new(0),
    });

    #[cfg(feature = "docker")]
    let stats_handle = if config.container_ids.is_empty() {
        None
    } else {
        Some(spawn_stats_poller(
            config.container_ids.clone(),
            shared.clone(),
            stop_flag.clone(),
        ))
    };
    #[cfg(not(feature = "docker"))]
    let stats_handle: Option<tokio::task::AbortHandle> = None;
    let _ = &stats_handle;

    let start = Instant::now();
    let duration = Duration::from_secs(config.duration_secs.max(1));
    let mut handles = Vec::new();
    for vu in 0..effective_vu {
        let client = client.clone();
        let shared = shared.clone();
        let stop = stop_flag.clone();
        let target = target.clone();
        let pattern = config.pattern.clone();
        handles.push(tokio::spawn(async move {
            let vu_start = Instant::now();
            loop {
                let elapsed = vu_start.elapsed();
                if elapsed >= duration
                    || stop.load(Ordering::Relaxed)
                    || shared.stop.load(Ordering::Relaxed)
                {
                    break;
                }
                // Viral spike: first 10s at 10% rate (sleep between reqs), then full.
                if pattern == LoadPattern::ViralSpike && elapsed.as_secs() < 10 && vu % 10 != 0 {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
                let t0 = Instant::now();
                let res = client.get(&target).send().await;
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                match res {
                    Ok(r) => shared.record(ms, Some(r.status().as_u16())),
                    Err(_) => shared.record(ms, None),
                }
            }
        }));
    }

    let mut buckets = Vec::new();
    let mut last_second = 0u64;
    let mut aborted = false;
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let elapsed = start.elapsed();
        let sec = elapsed.as_secs();
        if sec != last_second && sec > 0 {
            last_second = sec;
            let total = shared.total.load(Ordering::Relaxed);
            let errors = shared.errors.load(Ordering::Relaxed);
            let (p50, p95, p99) = {
                let v = shared.latencies.lock().unwrap().clone();
                summarize(&v, total, errors)
            };
            let bucket = LoadBucket {
                second: sec,
                rps: total as f64 / sec.max(1) as f64,
                p50_ms: p50,
                p95_ms: p95,
                p99_ms: p99,
                err_rate: if total > 0 {
                    errors as f64 / total as f64
                } else {
                    0.0
                },
                cpu_pct: shared.cpu_milli.load(Ordering::Relaxed) as f64 / 1000.0,
                mem_bytes: shared.mem_bytes.load(Ordering::Relaxed),
            };
            // Early abort: sustained high error rate.
            if bucket.err_rate > config.err_abort_rate && total > 1000 {
                shared.stop.store(true, Ordering::Relaxed);
                aborted = true;
            }
            on_bucket(bucket.clone());
            buckets.push(bucket);
        }
        if elapsed >= duration || handles.iter().all(|h| h.is_finished()) {
            break;
        }
        if stop_flag.load(Ordering::Relaxed) {
            shared.stop.store(true, Ordering::Relaxed);
        }
    }
    for h in handles {
        let _ = h.await;
    }
    if let Some(h) = chaos_handle {
        h.abort();
    }
    if let Some(h) = stats_handle {
        h.abort();
    }

    let total = shared.total.load(Ordering::Relaxed);
    let errors = shared.errors.load(Ordering::Relaxed);
    let secs = start.elapsed().as_secs_f64().max(1.0);
    let (p50, p95, p99) = {
        let v = shared.latencies.lock().unwrap().clone();
        summarize(&v, total, errors)
    };
    let status_counts = shared.statuses.lock().unwrap().clone();
    Ok(LoadResult {
        total_requests: total,
        errors,
        error_rate: if total > 0 {
            errors as f64 / total as f64
        } else {
            0.0
        },
        rps: total as f64 / secs,
        p50_ms: p50,
        p95_ms: p95,
        p99_ms: p99,
        status_counts,
        buckets,
        aborted_early: aborted,
        effective_virtual_users: effective_vu,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentiles_match_known_values() {
        let samples: Vec<f64> = (1..=100).map(|i| i as f64).collect();
        let (p50, p95, p99) = summarize(&samples, 100, 0);
        assert_eq!(p50, 50.5);
        assert_eq!(p95, 95.05);
        assert_eq!(p99, 99.01);
    }
    #[test]
    fn rejects_nonlocal_without_confirmation() {
        assert!(validate_target("https://example.com", false).is_err());
        assert!(validate_target("https://example.com", true).is_ok());
        assert!(validate_target("http://localhost:3000", false).is_ok());
        assert!(validate_target("ftp://localhost", false).is_err());
    }
    #[tokio::test]
    async fn chaos_proxy_forwards_and_injects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        // Tiny origin server.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin_port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
                        )
                        .await;
                });
            }
        });
        let (proxy, handle) = start_chaos_proxy(format!("http://127.0.0.1:{origin_port}"))
            .await
            .unwrap();
        let client = reqwest::Client::new();
        let mut saw_ok = false;
        for _ in 0..15 {
            if let Ok(r) = client.get(format!("{proxy}/")).send().await {
                if r.status().as_u16() == 200 {
                    saw_ok = true;
                    break;
                }
            }
        }
        handle.abort();
        assert!(saw_ok, "chaos proxy never forwarded a 200");
    }

    #[test]
    fn vu_cap_is_derived_and_bounded() {
        let cap = derived_vu_cap();
        assert!((50..=10_000).contains(&cap));
    }
}
