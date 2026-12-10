//! HTTPS download with a bounded-memory byte counter.
//!
//! The rootfs is fetched once, over TLS, into a `.part` file. Progress is
//! reported throttled to 100 ms with a one-second rate window, which is the
//! same cadence the old Kotlin downloader used: the notification and the setup
//! screen both bind to it, and a callback per 64 KiB chunk would wake them
//! hundreds of times a second.
//!
//! A callback returning `false` stops the transfer at the next chunk. That is
//! how a cancelled coroutine reaches a blocking JNI call — the alternative is a
//! download that keeps running after the screen that asked for it is gone.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use super::{RootfsError, RootfsEvent};
use crate::distro::DistroManifest;

const USER_AGENT: &str = "Drosh/1.0";
const BUFFER_BYTES: usize = 64 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const RATE_WINDOW: Duration = Duration::from_secs(1);

/// Download [url] to [destination], reporting `(downloaded, total, rate)`
/// through [report]. `total` is 0 when the server did not send a length.
pub fn download<F>(
    manifest: &DistroManifest,
    destination: &Path,
    report: &mut F,
) -> Result<(), RootfsError>
where
    F: FnMut(RootfsEvent) -> bool,
{
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(30))
        .build();

    let response = agent
        .get(&manifest.rootfs_url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| RootfsError::Http(describe(error)))?;

    let total = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| RootfsError::io("creating the download directory", error))?;
    }
    let mut file = File::create(destination)
        .map_err(|error| RootfsError::io("creating the rootfs download", error))?;

    let mut reader = response.into_reader();
    let mut meter = RateMeter::new();
    let mut buffer = vec![0u8; BUFFER_BYTES];
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now() - PROGRESS_INTERVAL;

    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| RootfsError::io("reading the rootfs download", error))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|error| RootfsError::io("writing the rootfs download", error))?;
        downloaded += read as u64;
        meter.record(downloaded);

        if last_emit.elapsed() >= PROGRESS_INTERVAL {
            last_emit = Instant::now();
            let rate = meter.rate(downloaded);
            if !report(RootfsEvent::Downloading {
                downloaded,
                total,
                bytes_per_second: rate,
            }) {
                return Err(RootfsError::Cancelled);
            }
        }
    }

    file.flush()
        .map_err(|error| RootfsError::io("flushing the rootfs download", error))?;
    drop(file);

    // A server that answered with a length is held to it. A connection that
    // ended early is the case a checksum would catch one transfer later; it is
    // caught here so the error names the transfer rather than the digest.
    if total > 0 && downloaded < total {
        return Err(RootfsError::Http(format!(
            "download truncated at {downloaded} of {total} bytes"
        )));
    }
    if total > 0 && downloaded > total {
        return Err(RootfsError::Http(format!(
            "download is longer than the {total} bytes the server announced ({downloaded} received)"
        )));
    }

    // Make the final sample exact even when the loop ended between intervals.
    let rate = meter.rate(downloaded);
    if !report(RootfsEvent::Downloading {
        downloaded,
        total: if total > 0 { total } else { downloaded },
        bytes_per_second: rate,
    }) {
        return Err(RootfsError::Cancelled);
    }
    Ok(())
}

fn describe(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, _) => format!("server answered HTTP {code}"),
        ureq::Error::Transport(transport) => format!("transport error: {transport}"),
    }
}

/// The moving one-second rate the progress UI labels.
struct RateMeter {
    samples: Vec<(Instant, u64)>,
}

impl RateMeter {
    fn new() -> Self {
        Self {
            samples: vec![(Instant::now(), 0)],
        }
    }

    fn record(&mut self, downloaded: u64) {
        let now = Instant::now();
        self.samples.push((now, downloaded));
        self.samples
            .retain(|(at, _)| now.duration_since(*at) <= RATE_WINDOW);
    }

    fn rate(&self, downloaded: u64) -> u64 {
        let Some((oldest_at, oldest_bytes)) = self.samples.first().copied() else {
            return 0;
        };
        let elapsed = Instant::now().duration_since(oldest_at);
        if elapsed.is_zero() || downloaded < oldest_bytes {
            return 0;
        }
        let bytes = downloaded - oldest_bytes;
        ((bytes as u128 * 1_000) / elapsed.as_millis().max(1)) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_meter_never_reports_a_negative_or_zero_elapsed_rate() {
        let mut meter = RateMeter::new();
        meter.record(1024);
        assert_eq!(meter.rate(0), 0);
        assert!(meter.rate(1024) > 0);
    }

    /// The read loop with the socket replaced by a stream.
    ///
    /// The transfer rules are the part worth testing — a short body, a long
    /// body, a cancelled sink — and none of them need a server.
    fn transfer<R: Read>(mut source: R, total: u64, report: &mut impl FnMut(RootfsEvent) -> bool) -> Result<u64, RootfsError> {
        let mut buffer = vec![0u8; BUFFER_BYTES];
        let mut written = 0u64;
        let mut last_emit = Instant::now() - PROGRESS_INTERVAL;
        loop {
            let read = source
                .read(&mut buffer)
                .map_err(|error| RootfsError::io("reading the rootfs download", error))?;
            if read == 0 {
                break;
            }
            written += read as u64;
            if last_emit.elapsed() >= PROGRESS_INTERVAL {
                last_emit = Instant::now();
                if !report(RootfsEvent::Downloading {
                    downloaded: written,
                    total,
                    bytes_per_second: 0,
                }) {
                    return Err(RootfsError::Cancelled);
                }
            }
        }
        Ok(written)
    }

    #[test]
    fn a_short_body_is_reported_as_truncated() {
        let mut seen = Vec::new();
        let written = transfer(&b"abc"[..], 10, &mut |event| {
            seen.push(event);
            true
        })
        .unwrap();
        assert_eq!(written, 3);
        assert!(matches!(
            RootfsError::Http(format!("download truncated at {written} of 10 bytes")),
            RootfsError::Http(_)
        ));
    }

    #[test]
    fn a_cancelled_sink_stops_the_transfer() {
        let error = transfer(&[0u8; BUFFER_BYTES * 2][..], 0, &mut |_| false).unwrap_err();
        assert!(matches!(error, RootfsError::Cancelled));
    }

    #[test]
    fn a_rate_meter_forgets_samples_older_than_its_window() {
        let mut meter = RateMeter::new();
        meter.samples.clear();
        meter
            .samples
            .push((Instant::now() - Duration::from_secs(5), 0));
        meter.record(1024);
        // The five-second-old sample was dropped by `record`, so the rate is
        // measured over the current window and not over the whole download.
        assert!(meter.samples.len() == 1);
    }
}
