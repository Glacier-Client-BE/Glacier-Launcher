//! Single-file download with retry, atomic commit, and optional SHA256 verification.
//!
//! Ports `DownloadService.cs`'s `DownloadAsync` / `DownloadLockedAsync` /
//! `DownloadToTempWithRetryAsync` pipeline: stream to a `.tmp` sibling file while
//! hashing incrementally, then atomically rename onto the destination, retrying
//! transient failures with exponential backoff.
//!
//! A request with mirrors (other addresses of the same file) races them first
//! when the file is big, and moves to the next one when an address fails.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufWriter};
use tokio_util::sync::CancellationToken;

use crate::client::DownloadClient;
use crate::error::{DownloadError, Result};
use crate::progress::ProgressValue;

/// Buffer size for both disk reads (re-hashing a partial) and buffered writes
/// of the streamed body.
const WRITE_BUFFER_BYTES: usize = 256 * 1024;

/// Racing the addresses is only worth it for big files.
const PROBE_MIN_TOTAL: u64 = 20 * 1024 * 1024;
const PROBE_BYTES: u64 = 256 * 1024;
const PROBE_LIMIT: Duration = Duration::from_secs(4);
const PROBE_MAX: usize = 5;

/// A "no real hash supplied" sentinel some callers pass (mirrors `HasRealHash` in
/// the C# source, which treated a leading run of zeros as "not a real checksum").
fn has_real_hash(sha256: &Option<String>) -> bool {
    match sha256 {
        Some(s) if !s.is_empty() => !s.starts_with("0000"),
        _ => false,
    }
}

/// Hashes with whichever algorithm produced the expected value. Anything that
/// isn't SHA-1 length is taken as SHA-512, so a malformed hash fails the check
/// instead of skipping it.
enum OtherHasher {
    Sha1(sha1::Sha1),
    Sha512(Box<sha2::Sha512>),
}

impl OtherHasher {
    fn for_expected(expected: &str) -> Self {
        if expected.len() == 40 {
            Self::Sha1(sha1::Sha1::new())
        } else {
            Self::Sha512(Box::new(sha2::Sha512::new()))
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Sha1(h) => h.update(bytes),
            Self::Sha512(h) => h.update(bytes),
        }
    }

    fn finish(self) -> String {
        match self {
            Self::Sha1(h) => hex::encode(h.finalize()),
            Self::Sha512(h) => hex::encode(h.finalize()),
        }
    }
}

/// Options for a single file download. Serializable so the download history
/// can be persisted and a failed/paused entry resubmitted after a restart.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub destination: PathBuf,
    pub expected_sha256: Option<String>,
    /// SHA-1 or SHA-512 (told apart by length), for sources such as Modrinth
    /// and CurseForge that publish no SHA-256.
    #[serde(default)]
    pub expected_other: Option<String>,
    /// Total size in bytes if already known (e.g. from a manifest), used as a
    /// fallback when the server doesn't send `Content-Length`.
    pub known_total_bytes: Option<u64>,
    pub max_attempts: u32,
    pub label: Option<String>,
    /// Other addresses that serve the very same file as `url`.
    #[serde(default)]
    pub mirrors: Vec<String>,
}

impl DownloadRequest {
    pub fn new(url: impl Into<String>, destination: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            destination: destination.into(),
            expected_sha256: None,
            expected_other: None,
            known_total_bytes: None,
            max_attempts: 3,
            label: None,
            mirrors: Vec::new(),
        }
    }

    pub fn with_sha256(mut self, sha256: impl Into<String>) -> Self {
        self.expected_sha256 = Some(sha256.into());
        self
    }

    /// Checks the file against a published SHA-512, or SHA-1 when that is all
    /// there is. Empty strings mean "not published" and check nothing.
    pub fn with_published_hashes(mut self, sha512: &str, sha1: &str) -> Self {
        self.expected_other = [sha512, sha1]
            .into_iter()
            .find(|h| !h.is_empty())
            .map(str::to_string);
        self
    }

    pub fn with_known_total_bytes(mut self, bytes: u64) -> Self {
        self.known_total_bytes = Some(bytes);
        self
    }

    pub fn with_max_attempts(mut self, attempts: u32) -> Self {
        self.max_attempts = attempts.max(1);
        self
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Adds other addresses of the same file. Blanks and repeats are ignored.
    pub fn with_mirrors(mut self, mirrors: Vec<String>) -> Self {
        for mirror in mirrors {
            if !mirror.trim().is_empty() && mirror != self.url && !self.mirrors.contains(&mirror) {
                self.mirrors.push(mirror);
            }
        }
        self
    }

    fn validate(&self) -> Result<()> {
        if self.url.trim().is_empty() {
            return Err(DownloadError::InvalidInput(
                "download URL is required".into(),
            ));
        }
        if self.destination.as_os_str().is_empty() {
            return Err(DownloadError::InvalidInput(
                "destination path is required".into(),
            ));
        }
        Ok(())
    }
}

/// Result of a successfully completed download.
#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub sha256: String,
    pub bytes: u64,
}

/// Downloads `req.url` to `req.destination`, retrying transient failures up to
/// `req.max_attempts` times with exponential backoff, and reports progress in
/// `[0.0, 1.0]` through `on_progress` (already throttled by the caller if desired).
///
/// `on_total` is called once per attempt with the response's total size as soon
/// as it is known, so callers can show real byte counts for downloads whose
/// size wasn't supplied up front via `with_known_total_bytes` - the C#
/// `DownloadEntry.TotalBytes` was likewise filled from the response's
/// `Content-Length`, not only from a caller-supplied value. It is NOT throttled
/// (it fires at most once per attempt) and reports 0 when the server sends no
/// length.
pub async fn download_file(
    client: &DownloadClient,
    req: &DownloadRequest,
    mut on_progress: impl FnMut(ProgressValue),
    mut on_total: impl FnMut(u64),
    cancel: &CancellationToken,
) -> Result<DownloadOutcome> {
    req.validate()?;

    if let Some(parent) = req.destination.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| DownloadError::io(parent, e))?;
        }
    }

    let tmp_path = tmp_sibling(&req.destination);
    let result = if req.mirrors.is_empty() {
        download_with_retry(
            client,
            req,
            &tmp_path,
            &mut on_progress,
            &mut on_total,
            cancel,
        )
        .await
    } else {
        download_from_mirrors(
            client,
            req,
            &tmp_path,
            &mut on_progress,
            &mut on_total,
            cancel,
        )
        .await
    };

    match &result {
        Ok(_) => commit(&tmp_path, &req.destination).await?,
        // A paused download's `.tmp` is deliberately left in place (a real
        // cancel calls `try_delete` itself before this - see
        // `queue.rs::pause` vs `queue.rs::cancel`) so `resume` can pick up
        // where it left off via a Range request instead of restarting.
        Err(DownloadError::Cancelled) => {}
        Err(_) => try_delete(&tmp_path).await,
    }

    result
}

/// Deterministic (not per-attempt-random) so a paused-then-resumed download
/// finds the same partial file to continue from. Downloading two different
/// files to the same `destination` concurrently was never supported anyway
/// (they'd collide on the final `commit` rename regardless of tmp naming).
/// Public so `queue.rs` can find (and delete) the same path when a *real*
/// cancel - as opposed to a pause - needs to clean it up.
pub fn tmp_sibling(destination: &Path) -> PathBuf {
    let mut name = destination
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".partial.tmp");
    destination.with_file_name(name)
}

async fn download_with_retry(
    client: &DownloadClient,
    req: &DownloadRequest,
    tmp_path: &Path,
    on_progress: &mut impl FnMut(ProgressValue),
    on_total: &mut impl FnMut(u64),
    cancel: &CancellationToken,
) -> Result<DownloadOutcome> {
    let mut attempt = 1u32;
    loop {
        if cancel.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }

        let source = Source {
            url: &req.url,
            resume_total: None,
            strict_total: None,
        };
        match download_once(client, req, source, tmp_path, on_progress, on_total, cancel).await {
            Ok(outcome) => return Ok(outcome),
            // A cancellation (pause or real cancel) mid-attempt must
            // propagate as a bare `Cancelled`, not get wrapped in
            // `RetriesExhausted` - `Cancelled::is_transient()` is `false`,
            // so without this early return it fell into the same "give up
            // and wrap" branch a real failure does, and the queue's
            // `matches!(err, DownloadError::Cancelled)` status check
            // (paused vs failed, cancelled vs failed) would never see a
            // plain `Cancelled` for anything cancelled mid-stream - only
            // for the (much rarer) case of cancelling between attempts.
            Err(DownloadError::Cancelled) => return Err(DownloadError::Cancelled),
            Err(err) => {
                let transient = err.is_transient();
                if attempt >= req.max_attempts || !transient {
                    return Err(DownloadError::RetriesExhausted {
                        url: req.url.clone(),
                        attempts: attempt,
                        source: Box::new(err),
                    });
                }
                on_progress(0.0);
                let backoff = backoff_for(attempt);
                tokio::select! {
                    _ = tokio::time::sleep(backoff) => {}
                    _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
                }
                attempt += 1;
            }
        }
    }
}

fn backoff_for(attempt: u32) -> Duration {
    let millis = 400.0 * 2f64.powi((attempt as i32) - 1);
    Duration::from_millis(millis.min(u32::MAX as f64) as u64)
}

/// What one address said about itself in the race.
#[derive(Debug, Clone, Copy)]
struct Probe {
    bytes_per_second: f64,
    total: Option<u64>,
}

/// Asks for the first 256 KB. `None` means the address could not be reached.
async fn probe(client: DownloadClient, url: String) -> Option<Probe> {
    let started = tokio::time::Instant::now();
    let deadline = started + PROBE_LIMIT;
    let send = client
        .inner()
        .get(&url)
        .header(
            reqwest::header::RANGE,
            format!("bytes=0-{}", PROBE_BYTES - 1),
        )
        .send();
    let response = tokio::time::timeout_at(deadline, send).await.ok()?.ok()?;
    let status = response.status();
    if !status.is_success() {
        return None;
    }
    let total = if status == reqwest::StatusCode::PARTIAL_CONTENT {
        content_range_total(&response)
    } else {
        response.content_length()
    };
    let mut stream = response.bytes_stream();
    let mut received = 0u64;
    // A server that ignores Range sends everything, so stop counting here.
    while received < PROBE_BYTES {
        match tokio::time::timeout_at(deadline, stream.next()).await {
            Ok(Some(Ok(chunk))) => received += chunk.len() as u64,
            Ok(Some(Err(_))) => return None,
            Ok(None) | Err(_) => break,
        }
    }
    if received == 0 {
        return None;
    }
    Some(Probe {
        bytes_per_second: received as f64 / started.elapsed().as_secs_f64().max(0.001),
        total,
    })
}

/// Orders addresses by the race: fastest first (big files only), then the ones
/// not asked, then the unreachable ones. An address whose size differs from
/// most of the others serves another file and is left out. Returns the order
/// and that common size.
fn rank_addresses(
    addresses: &[String],
    probes: &[Option<Probe>],
    known_total: Option<u64>,
) -> (Vec<String>, Option<u64>) {
    let totals: Vec<u64> = probes.iter().flatten().filter_map(|p| p.total).collect();
    let votes = |size: u64| totals.iter().filter(|&&t| t == size).count();
    // A tie goes to the published size, else to the earliest address.
    let mut common: Option<u64> = None;
    for &size in &totals {
        let better = match common {
            None => true,
            Some(best) => {
                votes(size) > votes(best)
                    || (votes(size) == votes(best) && Some(size) == known_total)
            }
        };
        if better {
            common = Some(size);
        }
    }

    let mut reachable: Vec<(f64, &String)> = Vec::new();
    let mut unreachable: Vec<&String> = Vec::new();
    for (url, probe) in addresses.iter().zip(probes) {
        match probe {
            Some(p) if p.total.is_some() && p.total != common => {
                tracing::warn!("skipping {url}: it serves a file of another size");
            }
            Some(p) => reachable.push((p.bytes_per_second, url)),
            None => unreachable.push(url),
        }
    }
    if common.or(known_total).is_none_or(|t| t > PROBE_MIN_TOTAL) {
        reachable.sort_by(|a, b| b.0.total_cmp(&a.0));
    }

    let order = reachable
        .into_iter()
        .map(|(_, url)| url)
        .chain(addresses.iter().skip(probes.len()))
        .chain(unreachable)
        .cloned()
        .collect();
    (order, common)
}

/// A 4xx that asking again will not change. 416 is handled by dropping the
/// partial file and asking the same address again.
fn is_refused(err: &DownloadError) -> bool {
    matches!(err, DownloadError::Status { status, .. }
        if (400..500).contains(status) && !matches!(*status, 408 | 416 | 429))
}

async fn download_from_mirrors(
    client: &DownloadClient,
    req: &DownloadRequest,
    tmp_path: &Path,
    on_progress: &mut impl FnMut(ProgressValue),
    on_total: &mut impl FnMut(u64),
    cancel: &CancellationToken,
) -> Result<DownloadOutcome> {
    let mut addresses = vec![req.url.clone()];
    addresses.extend(req.mirrors.iter().cloned());

    let (order, common) = if req.known_total_bytes.is_none_or(|t| t > PROBE_MIN_TOTAL) {
        let probes: Vec<_> = addresses
            .iter()
            .take(PROBE_MAX)
            .map(|url| probe(client.clone(), url.clone()))
            .collect();
        let probes = tokio::select! {
            probes = futures_util::future::join_all(probes) => probes,
            _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
        };
        rank_addresses(&addresses, &probes, req.known_total_bytes)
    } else {
        (addresses, None)
    };

    // The size of the file the partial on disk belongs to.
    let mut size = req.known_total_bytes.or(common);
    let mut attempts = 0u32;
    let mut last: Option<DownloadError> = None;

    for url in &order {
        let mut tries = 0u32;
        let mut clean_try = false;
        loop {
            if cancel.is_cancelled() {
                return Err(DownloadError::Cancelled);
            }
            let had_partial = fs::metadata(tmp_path).await.is_ok_and(|m| m.len() > 0);
            let source = Source {
                url,
                resume_total: size,
                strict_total: common,
            };
            let mut seen = 0u64;
            let result = download_once(
                client,
                req,
                source,
                tmp_path,
                on_progress,
                &mut |total| {
                    seen = total;
                    on_total(total);
                },
                cancel,
            )
            .await;
            attempts += 1;
            if seen > 0 {
                size = Some(seen);
            }

            let err = match result {
                Ok(outcome) => return Ok(outcome),
                Err(DownloadError::Cancelled) => return Err(DownloadError::Cancelled),
                Err(err) => err,
            };
            if matches!(err, DownloadError::HashMismatch { .. }) {
                try_delete(tmp_path).await;
                on_progress(0.0);
                // The bad bytes may be the part another address sent, so this
                // one still gets a try from zero.
                if had_partial && !clean_try {
                    clean_try = true;
                    continue;
                }
                last = Some(err);
                break;
            }

            tries += 1;
            let disk = matches!(err, DownloadError::Io { .. });
            let give_up = !err.is_transient() || is_refused(&err) || tries >= req.max_attempts;
            if !give_up {
                on_progress(0.0);
                tokio::select! {
                    _ = tokio::time::sleep(backoff_for(tries)) => {}
                    _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
                }
                continue;
            }
            last = Some(err);
            // Another address cannot fix a full or locked disk.
            if disk {
                return Err(exhausted(req, attempts, last));
            }
            break;
        }
        // Without a size there is no telling whether the next address can
        // continue this partial.
        if size.is_none() {
            try_delete(tmp_path).await;
        }
    }

    Err(exhausted(req, attempts, last))
}

fn exhausted(req: &DownloadRequest, attempts: u32, last: Option<DownloadError>) -> DownloadError {
    DownloadError::RetriesExhausted {
        url: req.url.clone(),
        attempts,
        source: Box::new(
            last.unwrap_or_else(|| {
                DownloadError::InvalidInput("no address serves this file".into())
            }),
        ),
    }
}

/// The address one attempt downloads from, and what it must agree with.
#[derive(Clone, Copy)]
struct Source<'a> {
    url: &'a str,
    /// Continue a partial file only if the address has this size.
    resume_total: Option<u64>,
    /// Refuse the address if it reports another size.
    strict_total: Option<u64>,
}

async fn download_once(
    client: &DownloadClient,
    req: &DownloadRequest,
    source: Source<'_>,
    tmp_path: &Path,
    on_progress: &mut impl FnMut(ProgressValue),
    on_total: &mut impl FnMut(u64),
    cancel: &CancellationToken,
) -> Result<DownloadOutcome> {
    // QOL pause/resume: a `.tmp` left behind by a paused download (see
    // `download_file`'s doc comment) is resumed with a `Range` request
    // instead of restarting from zero. `existing_len` is only trusted once
    // the response actually confirms it with `206 Partial Content` -
    // servers are allowed to ignore `Range` and answer `200` with the full
    // body, in which case this falls back to a normal full download.
    let mut existing_len = fs::metadata(tmp_path).await.map(|m| m.len()).unwrap_or(0);

    let mut request_builder = client.inner().get(source.url);
    if existing_len > 0 {
        request_builder =
            request_builder.header(reqwest::header::RANGE, format!("bytes={existing_len}-"));
    }
    let mut response = request_builder.send().await.map_err(DownloadError::Http)?;

    let partial = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if existing_len > 0 && partial {
        if let Some(expected) = source.resume_total {
            let offered = content_range_total(&response);
            // A wrong size is refused below, with the partial left alone.
            let refused = offered.is_some()
                && source.strict_total.is_some()
                && offered != source.strict_total;
            if offered != Some(expected) && !refused {
                // Not the file the partial came from: start over.
                try_delete(tmp_path).await;
                existing_len = 0;
                response = client
                    .inner()
                    .get(source.url)
                    .send()
                    .await
                    .map_err(DownloadError::Http)?;
            }
        }
    }

    let status = response.status();
    if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing_len > 0 {
        // The leftover partial is no longer a valid prefix (typically it was already
        // complete when the previous attempt died). Drop it so the transient-error
        // retry restarts from zero instead of re-sending the same bad Range.
        let _ = fs::remove_file(tmp_path).await;
    }
    if !status.is_success() {
        return Err(DownloadError::Status {
            status: status.as_u16(),
            url: source.url.to_string(),
        });
    }

    if let Some(expected) = source.strict_total {
        let offered = if status == reqwest::StatusCode::PARTIAL_CONTENT {
            content_range_total(&response)
        } else {
            response.content_length()
        };
        if offered.is_some_and(|t| t != expected) {
            return Err(DownloadError::InvalidInput(format!(
                "{} offers a different file",
                source.url
            )));
        }
    }

    let resuming = existing_len > 0 && status == reqwest::StatusCode::PARTIAL_CONTENT;

    let total = if resuming {
        // "bytes <start>-<end>/<total>" - the part after '/' is the full
        // size regardless of how much of the range is actually being sent.
        content_range_total(&response)
            .or(req.known_total_bytes)
            .unwrap_or(0)
    } else {
        response
            .content_length()
            .or(req.known_total_bytes)
            .unwrap_or(0)
    };
    on_total(total);

    let mut hasher = Sha256::new();
    let mut other = req.expected_other.as_deref().map(OtherHasher::for_expected);
    let mut downloaded: u64;

    // Chunks from the network are small (often 8-16 KiB); without buffering,
    // every `write_all` on a `tokio::fs::File` is a separate blocking-pool
    // hop. A 256 KiB buffer turns that into a handful of large writes.
    let mut file = if resuming {
        // Re-hash what's already on disk so the final SHA256 covers the
        // whole file, not just the newly-appended tail - the alternative
        // (skip verification on a resumed download) would make
        // `expected_sha256` silently stop being checked for anything that
        // was ever paused.
        let mut existing = fs::File::open(tmp_path)
            .await
            .map_err(|e| DownloadError::io(tmp_path, e))?;
        let mut buf = vec![0u8; WRITE_BUFFER_BYTES];
        loop {
            let n = existing
                .read(&mut buf)
                .await
                .map_err(|e| DownloadError::io(tmp_path, e))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            if let Some(other) = &mut other {
                other.update(&buf[..n]);
            }
        }
        downloaded = existing_len;
        let appending = fs::OpenOptions::new()
            .append(true)
            .open(tmp_path)
            .await
            .map_err(|e| DownloadError::io(tmp_path, e))?;
        BufWriter::with_capacity(WRITE_BUFFER_BYTES, appending)
    } else {
        downloaded = 0;
        let created = fs::File::create(tmp_path)
            .await
            .map_err(|e| DownloadError::io(tmp_path, e))?;
        BufWriter::with_capacity(WRITE_BUFFER_BYTES, created)
    };

    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        if cancel.is_cancelled() {
            file.flush()
                .await
                .map_err(|e| DownloadError::io(tmp_path, e))?;
            return Err(DownloadError::Cancelled);
        }
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(e) => {
                // Keep what arrived, so the next attempt continues from it.
                let _ = file.flush().await;
                return Err(DownloadError::Http(e));
            }
        };
        file.write_all(&chunk)
            .await
            .map_err(|e| DownloadError::io(tmp_path, e))?;
        hasher.update(&chunk);
        if let Some(other) = &mut other {
            other.update(&chunk);
        }
        downloaded += chunk.len() as u64;
        if total > 0 {
            on_progress((downloaded as f64 / total as f64).min(1.0));
        }
    }
    file.flush()
        .await
        .map_err(|e| DownloadError::io(tmp_path, e))?;

    let actual = hex::encode(hasher.finalize());

    if has_real_hash(&req.expected_sha256) {
        let expected = req
            .expected_sha256
            .as_ref()
            .expect("checked by has_real_hash");
        if !expected.eq_ignore_ascii_case(&actual) {
            return Err(DownloadError::HashMismatch {
                url: source.url.to_string(),
                expected: expected.clone(),
                actual,
            });
        }
    }

    if let (Some(other), Some(expected)) = (other, &req.expected_other) {
        let actual = other.finish();
        if !expected.eq_ignore_ascii_case(&actual) {
            return Err(DownloadError::HashMismatch {
                url: source.url.to_string(),
                expected: expected.clone(),
                actual,
            });
        }
    }

    on_progress(1.0);

    Ok(DownloadOutcome {
        sha256: actual,
        bytes: downloaded,
    })
}

/// Parses the total size out of a `Content-Range: bytes 1000-1999/2000`
/// response header. `None` for a missing/malformed header or a server that
/// doesn't know the total (`.../*`).
fn content_range_total(response: &reqwest::Response) -> Option<u64> {
    let value = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    let total_part = value.rsplit('/').next()?;
    total_part.parse::<u64>().ok()
}

async fn commit(tmp_path: &Path, destination: &Path) -> Result<()> {
    const COMMIT_RETRIES: u32 = 5;
    let mut attempt = 1u32;
    loop {
        match fs::rename(tmp_path, destination).await {
            Ok(()) => return Ok(()),
            Err(e) if attempt < COMMIT_RETRIES && is_destination_busy(&e) => {
                tokio::time::sleep(Duration::from_millis(200 * attempt as u64)).await;
                attempt += 1;
            }
            Err(e) => return Err(DownloadError::io(destination, e)),
        }
    }
}

fn is_destination_busy(err: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    matches!(
        err.kind(),
        ErrorKind::PermissionDenied | ErrorKind::AlreadyExists
    ) || err
        .raw_os_error()
        .is_some_and(|code| code == 32 || code == 33)
}

async fn try_delete(path: &Path) {
    if fs::metadata(path).await.is_ok() {
        let _ = fs::remove_file(path).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_real_hash_rejects_placeholder_and_empty() {
        assert!(!has_real_hash(&None));
        assert!(!has_real_hash(&Some(String::new())));
        assert!(!has_real_hash(&Some("0000000000".into())));
        assert!(has_real_hash(&Some("deadbeef".into())));
    }

    #[test]
    fn tmp_sibling_stays_alongside_destination_with_suffix() {
        let dest = PathBuf::from("/downloads/client.jar");
        let tmp = tmp_sibling(&dest);
        assert_eq!(tmp.parent(), dest.parent());
        let name = tmp.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("client.jar."));
        assert!(name.ends_with(".tmp"));
    }

    #[test]
    fn tmp_sibling_is_deterministic_for_resume() {
        // Two calls for the same destination must agree on the path - a
        // random-per-call name (the old behavior) would make a paused
        // download's resume attempt look for a file that was never written.
        let dest = PathBuf::from("/downloads/client.jar");
        assert_eq!(tmp_sibling(&dest), tmp_sibling(&dest));
    }

    #[test]
    fn validate_rejects_empty_url() {
        let req = DownloadRequest::new("", "/tmp/x");
        assert!(req.validate().is_err());
    }

    #[test]
    fn backoff_grows_exponentially() {
        assert_eq!(backoff_for(1), Duration::from_millis(400));
        assert_eq!(backoff_for(2), Duration::from_millis(800));
        assert_eq!(backoff_for(3), Duration::from_millis(1600));
    }

    /// Serves `body` once over plain HTTP and returns its address.
    async fn serve_once(body: &'static [u8]) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0u8; 2048]).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(body).await.unwrap();
        });
        format!("http://{addr}/file")
    }

    #[tokio::test]
    async fn published_sha1_and_sha512_are_enforced() {
        const SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";
        const SHA512: &str = "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f";
        let dir = tempfile::tempdir().unwrap();
        for (n, (sha512, sha1, ok)) in [
            ("", SHA1, true),
            (SHA512, "", true),
            (SHA512, "ignored when there is a sha512", true),
            ("", "0000000000000000000000000000000000000000", false),
            ("not a hash", "", false),
        ]
        .into_iter()
        .enumerate()
        {
            let tmp = dir.path().join(format!("{n}.tmp"));
            let req = DownloadRequest::new(serve_once(b"abc").await, dir.path().join("x"))
                .with_published_hashes(sha512, sha1);
            let result = download_once(
                &DownloadClient::new().unwrap(),
                &req,
                Source {
                    url: &req.url,
                    resume_total: None,
                    strict_total: None,
                },
                &tmp,
                &mut |_| {},
                &mut |_| {},
                &CancellationToken::new(),
            )
            .await;
            assert_eq!(result.is_ok(), ok, "case {n}: {result:?}");
        }
    }

    use std::sync::{Arc, Mutex};

    /// A local server for any number of requests. `status` other than 200 is
    /// answered without a body; `cut` closes the connection after that many
    /// bytes. Returns the address and the Range of every request.
    async fn server(
        status: u16,
        body: Vec<u8>,
        cut: Option<usize>,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let log = ranges.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0u8; 4096];
                let n = socket.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
                let range = request
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                log.lock().unwrap().push(range.clone());

                let len = body.len();
                let (head, slice) = if status != 200 {
                    (format!("{status} No\r\nContent-Length: 0"), &body[..0])
                } else if let Some((from, to)) = range.split_once('-') {
                    let from: usize = from.parse().unwrap();
                    let to = to.parse().unwrap_or(len - 1).min(len - 1);
                    (
                        format!(
                            "206 Partial Content\r\nContent-Range: bytes {from}-{to}/{len}\r\nContent-Length: {}",
                            to + 1 - from
                        ),
                        &body[from..=to],
                    )
                } else {
                    (format!("200 OK\r\nContent-Length: {len}"), &body[..])
                };
                let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
                let sent = cut.unwrap_or(slice.len()).min(slice.len());
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&slice[..sent]).await;
                let _ = socket.shutdown().await;
            }
        });
        (url, ranges)
    }

    fn body(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    fn sha(bytes: &[u8]) -> String {
        hex::encode(Sha256::digest(bytes))
    }

    async fn fetch(req: &DownloadRequest) -> Result<DownloadOutcome> {
        download_file(
            &DownloadClient::new().unwrap(),
            req,
            |_| {},
            |_| {},
            &CancellationToken::new(),
        )
        .await
    }

    #[test]
    fn mirrors_ignore_blanks_repeats_and_the_main_address() {
        let req = DownloadRequest::new("a", "x").with_mirrors(vec![
            "a".into(),
            " ".into(),
            "b".into(),
            "b".into(),
        ]);
        assert_eq!(req.mirrors, vec!["b".to_string()]);
    }

    #[tokio::test]
    async fn a_refused_address_fails_over_to_the_next() {
        let data = body(5000);
        let (bad, bad_log) = server(404, data.clone(), None).await;
        let (good, _) = server(200, data.clone(), None).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f");
        let req = DownloadRequest::new(bad, &dest)
            .with_known_total_bytes(5000)
            .with_mirrors(vec![good]);
        fetch(&req).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(bad_log.lock().unwrap().len(), 1, "a 404 is not retried");
    }

    #[tokio::test]
    async fn the_next_address_continues_the_partial_file() {
        let data = body(5000);
        let (cut, _) = server(200, data.clone(), Some(1000)).await;
        let (good, log) = server(200, data.clone(), None).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f");
        let req = DownloadRequest::new(cut, &dest)
            .with_known_total_bytes(5000)
            .with_sha256(sha(&data))
            .with_max_attempts(1)
            .with_mirrors(vec![good]);
        fetch(&req).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(*log.lock().unwrap(), vec!["1000-".to_string()]);
    }

    #[tokio::test]
    async fn a_partial_of_another_size_is_not_continued() {
        let data = body(5000);
        let (url, log) = server(200, data.clone(), None).await;
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("f.tmp");
        std::fs::write(&tmp, [7u8; 100]).unwrap();
        let req = DownloadRequest::new(url, dir.path().join("f"));
        download_once(
            &DownloadClient::new().unwrap(),
            &req,
            Source {
                url: &req.url,
                resume_total: Some(9000),
                strict_total: None,
            },
            &tmp,
            &mut |_| {},
            &mut |_| {},
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&tmp).unwrap(), data);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["100-".to_string(), String::new()]
        );
    }

    #[tokio::test]
    async fn an_address_with_another_size_is_dropped() {
        let data = body(5000);
        let (odd, odd_log) = server(200, body(4000), None).await;
        let (first, _) = server(200, data.clone(), None).await;
        let (second, _) = server(200, data.clone(), None).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f");
        let req = DownloadRequest::new(odd, &dest).with_mirrors(vec![first, second]);
        fetch(&req).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(odd_log.lock().unwrap().len(), 1, "only the race asked it");
    }

    #[tokio::test]
    async fn a_hash_mismatch_moves_to_the_next_address_once() {
        let data = body(5000);
        let (wrong, wrong_log) = server(200, vec![1; 5000], None).await;
        let (good, _) = server(200, data.clone(), None).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f");
        let req = DownloadRequest::new(wrong.clone(), &dest)
            .with_known_total_bytes(5000)
            .with_sha256(sha(&data))
            .with_mirrors(vec![good]);
        fetch(&req).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(wrong_log.lock().unwrap().len(), 1);

        let (other, other_log) = server(200, vec![2; 5000], None).await;
        let req = DownloadRequest::new(wrong, dir.path().join("g"))
            .with_known_total_bytes(5000)
            .with_sha256(sha(&data))
            .with_mirrors(vec![other]);
        assert!(fetch(&req).await.is_err());
        assert_eq!(other_log.lock().unwrap().len(), 1);
        assert!(!tmp_sibling(&req.destination).exists());
    }

    #[test]
    fn ranking_puts_fast_first_and_unreachable_last() {
        let urls: Vec<String> = ["slow", "dead", "fast", "other", "e", "untested"]
            .into_iter()
            .map(String::from)
            .collect();
        let big = 100 * 1024 * 1024;
        let answer = |speed: f64, total: u64| {
            Some(Probe {
                bytes_per_second: speed,
                total: Some(total),
            })
        };
        let probes = [
            answer(10.0, big),
            None,
            answer(90.0, big),
            answer(500.0, 3),
            None,
        ];
        let (order, common) = rank_addresses(&urls, &probes, None);
        assert_eq!(common, Some(big));
        assert_eq!(order, ["fast", "slow", "untested", "dead", "e"]);
    }
}
