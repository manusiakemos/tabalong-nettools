//! macOS scanner (CoreWLAN).
//!
//! macOS 14+ withholds network names and BSSIDs until the app has Location
//! access; the permission is requested by the app, not here.

use futures::future::BoxFuture;
use objc2::rc::autoreleasepool;
use objc2_core_wlan::{CWChannel, CWChannelBand, CWChannelWidth, CWInterface, CWNetwork, CWSecurity, CWWiFiClient};
use tokio_util::sync::CancellationToken;

use super::{Band, CurrentLink, ERR_NO_ADAPTER, ERR_WIFI_OFF, RawBss, RawScan, Scanner, channel_mhz, coded_error, ie};
use crate::{Error, Result};

pub(super) struct CoreWlan;

impl Scanner for CoreWlan {
    fn scan<'a>(&'a self, cancel: &'a CancellationToken) -> BoxFuture<'a, Result<RawScan>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            // The CoreWLAN scan blocks for seconds and cannot be interrupted;
            // on cancel the thread is left to finish on its own.
            let task = tokio::task::spawn_blocking(|| autoreleasepool(|_| scan_blocking()));
            tokio::select! {
                biased;
                () = cancel.cancelled() => Err(Error::Cancelled),
                result = task => result.map_err(|e| Error::Other(format!("Wi-Fi scan failed: {e}")))?,
            }
        })
    }
}

fn scan_blocking() -> Result<RawScan> {
    // SAFETY: the shared client is a process-wide singleton with no preconditions.
    let client = unsafe { CWWiFiClient::sharedWiFiClient() };
    // SAFETY: plain property getter on a live object.
    let Some(interface) = (unsafe { client.interface() }) else {
        return Err(coded_error(ERR_NO_ADAPTER, "No Wi-Fi adapter was found"));
    };
    // SAFETY: plain property getter on a live object.
    if !unsafe { interface.powerOn() } {
        return Err(coded_error(ERR_WIFI_OFF, "Wi-Fi is turned off"));
    }
    // SAFETY: a nil name scans for all networks; the call only reads its arguments.
    let found = unsafe { interface.scanForNetworksWithName_includeHidden_error(None, true) }
        .map_err(|e| Error::Other(format!("Wi-Fi scan failed: {}", e.localizedDescription())))?;

    let networks: Vec<RawBss> = found.iter().filter_map(|n| raw_bss(&n)).collect();
    let names_hidden = !networks.is_empty() && networks.iter().all(|n| !has_name(n));
    Ok(RawScan {
        current: current_link(&interface),
        networks,
        stale: false,
        names_hidden,
    })
}

/// True when the OS gave away anything that names the network.
fn has_name(n: &RawBss) -> bool {
    n.ssid.as_deref().is_some_and(|s| !s.is_empty())
        || n.bssid.is_some()
        || n.ies.as_deref().is_some_and(|d| ie::parse(d).ssid.is_some())
}

/// Band and number of a channel; `None` for bands the analyzer does not know.
fn band_channel(channel: &CWChannel) -> Option<(Band, u32)> {
    // SAFETY: plain property getters on a live object.
    let (band, number) = unsafe { (channel.channelBand(), channel.channelNumber()) };
    let band = match band {
        CWChannelBand::Band2GHz => Band::G2,
        CWChannelBand::Band5GHz => Band::G5,
        CWChannelBand::Band6GHz => Band::G6,
        _ => return None,
    };
    let number = u32::try_from(number).ok().filter(|&n| n > 0)?;
    Some((band, number))
}

fn raw_bss(network: &CWNetwork) -> Option<RawBss> {
    // SAFETY: plain property getter on a live object.
    let channel = unsafe { network.wlanChannel() }?;
    let (band, number) = band_channel(&channel)?;
    // SAFETY: plain property getter on a live object.
    let width_mhz = match unsafe { channel.channelWidth() } {
        CWChannelWidth::Width20MHz => Some(20),
        CWChannelWidth::Width40MHz => Some(40),
        CWChannelWidth::Width80MHz => Some(80),
        CWChannelWidth::Width160MHz => Some(160),
        _ => None,
    };
    // SAFETY: plain getters on a live object; `supportsSecurity` takes a value.
    unsafe {
        Some(RawBss {
            ssid: network.ssid().map(|s| s.to_string()),
            bssid: network.bssid().map(|s| s.to_string()),
            rssi_dbm: network.rssiValue() as i32,
            primary_mhz: channel_mhz(band, number),
            width_mhz,
            ies: network.informationElementData().map(|d| d.to_vec()),
            privacy: network.supportsSecurity(CWSecurity::None).then_some(false),
            ..Default::default()
        })
    }
}

fn current_link(interface: &CWInterface) -> Option<CurrentLink> {
    // SAFETY: plain property getters on a live object.
    let (channel, ssid, bssid, rssi) = unsafe {
        (
            interface.wlanChannel(),
            interface.ssid().map(|s| s.to_string()),
            interface.bssid().map(|s| s.to_string()),
            interface.rssiValue() as i32,
        )
    };
    let (band, number) = band_channel(channel?.as_ref())?;
    // An RSSI of 0 means "not associated"; a channel alone would mark a
    // random neighbour as connected.
    if rssi == 0 && ssid.is_none() && bssid.is_none() {
        return None;
    }
    Some(CurrentLink {
        bssid,
        ssid,
        primary_mhz: Some(channel_mhz(band, number)),
        rssi_dbm: (rssi != 0).then_some(rssi),
        ..Default::default()
    })
}
