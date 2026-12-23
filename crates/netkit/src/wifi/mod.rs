//! Wi-Fi Analyzer: lists nearby access points and shows which ones overlap.
//!
//! The OS scan sits behind [`Scanner`]. macOS (CoreWLAN) and Windows (Native
//! Wifi) are built in; Android registers its scanner with [`set_scanner`]
//! because the scan runs in Kotlin. Everything after the raw scan (channel
//! math, information elements, overlap and channel ratings) is plain Rust.

mod analysis;
mod connection;
mod ie;
mod model;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::{Ctx, Error, Result, util};

pub use analysis::{Analysis, ChannelRating, MEDIUM_DBM, Overlap, OverlapKind, STRONG_DBM, Severity, analyze};
pub use connection::{Connection, Quality};
pub use model::{Band, Network, channel_mhz, normalize};

/// Error codes at the start of an error message (`"<code>: <detail>"`).
/// The UI maps them to a hint and a button that opens the right settings page.
pub const ERR_LOCATION_PERMISSION: &str = "location-permission";
pub const ERR_LOCATION_OFF: &str = "location-off";
pub const ERR_WIFI_OFF: &str = "wifi-off";
pub const ERR_NO_ADAPTER: &str = "no-adapter";

/// Builds an error whose message starts with one of the `ERR_*` codes.
pub fn coded_error(code: &str, detail: impl std::fmt::Display) -> Error {
    Error::Other(format!("{code}: {detail}"))
}

/// One access point as the OS reports it, before any analysis.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawBss {
    pub ssid: Option<String>,
    /// Any common MAC notation; normalized to lowercase `aa:bb:cc:dd:ee:ff`.
    pub bssid: Option<String>,
    pub rssi_dbm: i32,
    /// Center frequency of the primary 20 MHz channel, in MHz.
    pub primary_mhz: u32,
    /// Channel width in MHz, when the OS reports it.
    pub width_mhz: Option<u32>,
    /// Center frequency of the whole channel in MHz, when the OS reports it
    /// (Android `centerFreq0`).
    pub center_mhz: Option<u32>,
    /// Raw 802.11 information elements (tagged parameters of the beacon or
    /// probe response, without the fixed fields).
    #[serde(skip)]
    pub ies: Option<Vec<u8>>,
    /// Security label when the OS already reports one; otherwise derived from `ies`.
    pub security: Option<String>,
    /// Wi-Fi generation (4 to 7) when the OS reports it; otherwise derived from `ies`.
    pub generation: Option<u8>,
    /// Privacy bit of the capability field; `true` without RSN/WPA elements means WEP.
    pub privacy: Option<bool>,
}

/// The link this device is connected to, as far as the OS tells.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CurrentLink {
    pub bssid: Option<String>,
    pub ssid: Option<String>,
    pub primary_mhz: Option<u32>,
    /// Channel number, for systems that report no frequency (Windows); only
    /// used when `primary_mhz` is missing.
    pub channel: Option<u32>,
    pub rssi_dbm: Option<i32>,
    /// `rssi_dbm` is derived from a quality percentage (Windows); the signal
    /// measured in the scan is more precise.
    pub rssi_estimated: bool,
}

/// Result of one OS scan.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawScan {
    pub networks: Vec<RawBss>,
    pub current: Option<CurrentLink>,
    /// The OS refused a fresh scan (Android throttling); these are earlier results.
    pub stale: bool,
    /// The OS hid network names and BSSIDs (macOS without Location access).
    pub names_hidden: bool,
}

/// A platform Wi-Fi scanner.
pub trait Scanner: Send + Sync {
    /// Runs one scan. Returns [`Error::Cancelled`] soon after `cancel` fires.
    fn scan<'a>(&'a self, cancel: &'a CancellationToken) -> BoxFuture<'a, Result<RawScan>>;

    /// Shortest time between the starts of two scans.
    fn min_interval(&self) -> Duration {
        Duration::from_secs(5)
    }
}

static PLATFORM_SCANNER: OnceLock<Arc<dyn Scanner>> = OnceLock::new();

/// Registers the scanner of a platform that has no built-in one (Android).
/// Only the first registration counts.
pub fn set_scanner(scanner: Arc<dyn Scanner>) {
    let _ = PLATFORM_SCANNER.set(scanner);
}

/// True when this build can scan Wi-Fi.
pub fn supported() -> bool {
    PLATFORM_SCANNER.get().is_some() || cfg!(any(target_os = "macos", windows))
}

fn scanner() -> Result<Arc<dyn Scanner>> {
    if let Some(s) = PLATFORM_SCANNER.get() {
        return Ok(s.clone());
    }
    #[cfg(target_os = "macos")]
    return Ok(Arc::new(macos::CoreWlan));
    #[cfg(windows)]
    return Ok(Arc::new(windows::NativeWifi));
    #[allow(unreachable_code)]
    Err(Error::Other("Wi-Fi Analyzer is not available on this platform".into()))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Params {
    /// Scan rounds: 1 = once, 0 = until stopped.
    pub count: u32,
    /// Seconds between the starts of two rounds; raised to the platform minimum.
    pub interval_sec: u64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            count: 1,
            interval_sec: 5,
        }
    }
}

/// One scan round, streamed as an `item`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub round: u32,
    /// Milliseconds since the Unix epoch.
    pub at: u64,
    pub stale: bool,
    pub names_hidden: bool,
    /// The link in use; `None` when the device is not on Wi-Fi.
    pub connection: Option<Connection>,
    pub networks: Vec<Network>,
    pub analysis: Analysis,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedSummary {
    pub ssid: Option<String>,
    pub band: Band,
    pub channel: u32,
    pub width_mhz: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub rounds: u32,
    /// Networks seen in the last round.
    pub networks: usize,
    pub connected: Option<ConnectedSummary>,
    /// Networks overlapping the connected one with a high or medium severity.
    pub overlaps: usize,
}

/// Rounds a network stays listed (dimmed) after it was last seen.
const KEEP_MISSED: u8 = 3;
/// Consecutive failed rounds after which monitoring gives up.
const MAX_FAILURES: u32 = 3;

pub async fn run(p: Params, ctx: &Ctx) -> Result<Summary> {
    let scanner = scanner()?;
    let mut interval = Duration::from_secs(p.interval_sec);
    let min = scanner.min_interval();
    if p.count != 1 && interval < min {
        interval = min;
        ctx.log(format!(
            "Scan interval raised to {} s, the shortest this platform allows.",
            min.as_secs()
        ));
    }

    let mut summary = Summary::default();
    let mut previous: Vec<Network> = Vec::new();
    let mut failures = 0u32;
    let mut stale_logged = false;
    loop {
        if ctx.is_cancelled() {
            break;
        }
        let started = Instant::now();
        match scanner.scan(&ctx.cancel).await {
            Ok(raw) => {
                failures = 0;
                summary.rounds += 1;
                if raw.stale && !stale_logged {
                    stale_logged = true;
                    ctx.log("The system limited Wi-Fi scanning; showing results of an earlier scan.");
                }
                let (round, next) = build_round(summary.rounds, &raw, &previous);
                previous = next;
                summary.networks = round.networks.iter().filter(|n| n.missed == 0).count();
                summary.connected = round.networks.iter().find(|n| n.connected).map(|n| ConnectedSummary {
                    ssid: n.ssid.clone(),
                    band: n.band,
                    channel: n.channel,
                    width_mhz: n.width_mhz,
                });
                summary.overlaps = round
                    .analysis
                    .overlaps
                    .iter()
                    .filter(|o| o.severity >= Severity::Medium)
                    .count();
                ctx.item(&round);
            }
            Err(Error::Cancelled) => break,
            Err(e) => {
                // The first round reports the error as is (permission, Wi-Fi off);
                // while monitoring, a short hiccup only skips a round.
                failures += 1;
                if summary.rounds == 0 || failures >= MAX_FAILURES {
                    return Err(e);
                }
                ctx.log(format!("Scan failed: {e}"));
            }
        }
        if p.count != 0 && summary.rounds >= p.count {
            break;
        }
        if util::sleep_or_cancel(interval.saturating_sub(started.elapsed()), &ctx.cancel).await {
            break;
        }
    }
    if summary.rounds == 0 {
        return Err(Error::Cancelled);
    }
    Ok(summary)
}

/// Normalizes and analyzes one scan, carrying networks that were seen in
/// earlier rounds but not in this one. Returns the round and the networks to
/// carry into the next round.
fn build_round(round: u32, raw: &RawScan, previous: &[Network]) -> (Round, Vec<Network>) {
    let mut networks = normalize(raw);
    let seen: HashSet<String> = networks.iter().map(|n| n.id.clone()).collect();
    for old in previous {
        // Only networks with a real identity can be recognized again.
        let stable = old.bssid.is_some() || old.ssid.is_some();
        if stable && !seen.contains(&old.id) && old.missed < KEEP_MISSED {
            let mut n = old.clone();
            n.missed += 1;
            n.connected = false;
            n.cochannel = 0;
            n.overlapping = 0;
            networks.push(n);
        }
    }
    let analysis = analyze(&mut networks);
    let connection = raw
        .current
        .as_ref()
        .map(|link| connection::describe(link, &networks, &analysis));
    let round = Round {
        round,
        at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        stale: raw.stale,
        names_hidden: raw.names_hidden,
        connection,
        networks: networks.clone(),
        analysis,
    };
    (round, networks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bss(bssid: &str, mhz: u32, rssi: i32) -> RawBss {
        RawBss {
            ssid: Some(format!("net-{bssid}")),
            bssid: Some(bssid.into()),
            rssi_dbm: rssi,
            primary_mhz: mhz,
            ..Default::default()
        }
    }

    #[test]
    fn missing_networks_are_kept_dimmed_for_three_rounds() {
        let first = RawScan {
            networks: vec![bss("00:00:00:00:00:01", 2412, -50), bss("00:00:00:00:00:02", 2437, -60)],
            ..Default::default()
        };
        let (_, mut carry) = build_round(1, &first, &[]);
        let only_one = RawScan {
            networks: vec![bss("00:00:00:00:00:01", 2412, -50)],
            ..Default::default()
        };
        for expected in 1..=KEEP_MISSED {
            let (round, next) = build_round(2, &only_one, &carry);
            let gone = round.networks.iter().find(|n| n.channel == 6).unwrap();
            assert_eq!(gone.missed, expected);
            carry = next;
        }
        let (round, _) = build_round(5, &only_one, &carry);
        assert_eq!(round.networks.len(), 1);
    }

    #[test]
    fn params_default_to_one_round() {
        let p: Params = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(p.count, 1);
        let p: Params = serde_json::from_value(serde_json::json!({ "count": 0, "intervalSec": 30 })).unwrap();
        assert_eq!((p.count, p.interval_sec), (0, 30));
    }

    #[test]
    fn android_payload_deserializes() {
        let raw: RawScan = serde_json::from_value(serde_json::json!({
            "networks": [{ "ssid": "Kantor", "bssid": "AA:BB:CC:DD:EE:FF", "rssiDbm": -48,
                           "primaryMhz": 5180, "widthMhz": 80, "centerMhz": 5210,
                           "security": "WPA2", "generation": 6 }],
            "current": { "bssid": "aa:bb:cc:dd:ee:ff", "ssid": "Kantor", "primaryMhz": 5180, "rssiDbm": -52 },
            "stale": true
        }))
        .unwrap();
        let (round, _) = build_round(1, &raw, &[]);
        let n = &round.networks[0];
        assert_eq!((n.channel, n.width_mhz, n.low_mhz, n.high_mhz), (36, 80, 5170, 5250));
        assert!(n.connected);
        assert!(round.stale);
        let sent = serde_json::to_value(&round).unwrap();
        assert_eq!(
            sent["connection"],
            serde_json::json!({
                "id": "aa:bb:cc:dd:ee:ff", "ssid": "Kantor", "bssid": "aa:bb:cc:dd:ee:ff",
                "band": "5", "channel": 36, "widthMhz": 80, "rssiDbm": -52,
                "signal": "excellent", "quality": "excellent", "interferers": 0
            })
        );
    }
}
