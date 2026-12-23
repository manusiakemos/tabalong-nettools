//! The Wi-Fi link this device uses right now, and how good it is.

use serde::Serialize;

use super::model::{clean_bssid, mhz_channel};
use super::{Analysis, Band, CurrentLink, Network};

/// An overlapping network closer than this to our own signal drowns part of it.
const CLEAR_MARGIN_DB: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Poor,
    Fair,
    Good,
    Excellent,
}

impl Quality {
    /// Quality by signal alone. The UI draws its signal bars at the same limits.
    pub fn of_signal(dbm: i32) -> Quality {
        match dbm {
            -55.. => Quality::Excellent,
            -67.. => Quality::Good,
            -75.. => Quality::Fair,
            _ => Quality::Poor,
        }
    }

    fn one_lower(self) -> Quality {
        match self {
            Quality::Excellent => Quality::Good,
            Quality::Good => Quality::Fair,
            Quality::Fair | Quality::Poor => Quality::Poor,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    /// Id of this network in the round; `None` when the scan did not list it.
    pub id: Option<String>,
    pub ssid: Option<String>,
    pub bssid: Option<String>,
    pub band: Option<Band>,
    pub channel: Option<u32>,
    pub width_mhz: Option<u32>,
    pub rssi_dbm: Option<i32>,
    /// Quality by signal alone.
    pub signal: Option<Quality>,
    /// `signal`, one step lower when there are `interferers`.
    pub quality: Option<Quality>,
    /// Overlapping networks less than `CLEAR_MARGIN_DB` below our signal, or
    /// above it. `None` when that cannot be told.
    pub interferers: Option<usize>,
}

/// Drops placeholders: Android reports -127 and macOS 0 for an unknown signal.
fn known_signal(dbm: i32) -> Option<i32> {
    (-126..0).contains(&dbm).then_some(dbm)
}

/// Describes the current link. `networks` and `analysis` are those of the same
/// round; what the scan knows about the network fills in what the link lacks.
pub(super) fn describe(link: &CurrentLink, networks: &[Network], analysis: &Analysis) -> Connection {
    let net = networks.iter().find(|n| n.connected);
    let of_link = link.rssi_dbm.and_then(known_signal);
    let of_scan = net.and_then(|n| known_signal(n.rssi_dbm));
    let rssi_dbm = if link.rssi_estimated {
        of_scan.or(of_link)
    } else {
        of_link.or(of_scan)
    };

    let signal = rssi_dbm.map(Quality::of_signal);
    let interferers = net.zip(rssi_dbm).map(|(_, mine)| {
        analysis
            .overlaps
            .iter()
            .filter_map(|o| networks.iter().find(|n| n.id == o.id))
            .filter(|n| mine - n.rssi_dbm < CLEAR_MARGIN_DB)
            .count()
    });
    let quality = signal.map(|s| if interferers > Some(0) { s.one_lower() } else { s });

    let link_band = link.primary_mhz.and_then(Band::of_mhz);
    let link_channel = link_band
        .zip(link.primary_mhz)
        .map(|(band, mhz)| mhz_channel(band, mhz))
        .or(link.channel);
    Connection {
        id: net.map(|n| n.id.clone()),
        ssid: net.and_then(|n| n.ssid.clone()).or_else(|| link.ssid.clone()),
        bssid: net
            .and_then(|n| n.bssid.clone())
            .or_else(|| clean_bssid(link.bssid.as_deref())),
        band: net.map(|n| n.band).or(link_band),
        channel: net.map(|n| n.channel).or(link_channel),
        width_mhz: net.map(|n| n.width_mhz),
        rssi_dbm,
        signal,
        quality,
        interferers,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{RawBss, RawScan, analyze, normalize};
    use super::*;

    const ME: &str = "00:11:22:33:44:01";

    fn ap(bssid: &str, mhz: u32, rssi: i32) -> RawBss {
        RawBss {
            ssid: Some(format!("net-{bssid}")),
            bssid: Some(bssid.into()),
            rssi_dbm: rssi,
            primary_mhz: mhz,
            ..Default::default()
        }
    }

    fn link(rssi: Option<i32>) -> CurrentLink {
        CurrentLink {
            // macOS drops leading zeros.
            bssid: Some("0:11:22:33:44:1".into()),
            ssid: Some("Kantor".into()),
            primary_mhz: Some(5180),
            rssi_dbm: rssi,
            ..Default::default()
        }
    }

    fn connection(networks: Vec<RawBss>, link: CurrentLink) -> Connection {
        let mut list = normalize(&RawScan {
            networks,
            current: Some(link.clone()),
            ..Default::default()
        });
        let analysis = analyze(&mut list);
        describe(&link, &list, &analysis)
    }

    #[test]
    fn signal_limits() {
        let cases = [
            (-40, Quality::Excellent),
            (-55, Quality::Excellent),
            (-56, Quality::Good),
            (-67, Quality::Good),
            (-68, Quality::Fair),
            (-75, Quality::Fair),
            (-76, Quality::Poor),
            (-100, Quality::Poor),
        ];
        for (dbm, expected) in cases {
            assert_eq!(Quality::of_signal(dbm), expected, "{dbm} dBm");
        }
    }

    #[test]
    fn live_signal_wins_over_the_scan() {
        let c = connection(vec![ap(ME, 5180, -70)], link(Some(-58)));
        assert_eq!(c.id.as_deref(), Some(ME));
        assert_eq!((c.band, c.channel, c.width_mhz), (Some(Band::G5), Some(36), Some(20)));
        assert_eq!((c.rssi_dbm, c.quality), (Some(-58), Some(Quality::Good)));
        assert_eq!(c.interferers, Some(0));
    }

    #[test]
    fn scan_signal_replaces_an_estimate_or_a_placeholder() {
        let estimated = CurrentLink {
            rssi_estimated: true,
            ..link(Some(-50))
        };
        assert_eq!(connection(vec![ap(ME, 5180, -41)], estimated).rssi_dbm, Some(-41));
        for placeholder in [Some(-127), Some(0), None] {
            assert_eq!(
                connection(vec![ap(ME, 5180, -62)], link(placeholder)).rssi_dbm,
                Some(-62)
            );
        }
    }

    #[test]
    fn a_neighbor_within_ten_db_lowers_the_quality_one_step() {
        let with_neighbor = |rssi| {
            connection(
                vec![ap(ME, 5180, -50), ap("a0:11:22:33:44:02", 5180, rssi)],
                link(Some(-50)),
            )
        };
        let clear = with_neighbor(-60);
        assert_eq!((clear.interferers, clear.quality), (Some(0), Some(Quality::Excellent)));
        let close = with_neighbor(-59);
        assert_eq!((close.interferers, close.quality), (Some(1), Some(Quality::Good)));
        assert_eq!(close.signal, Some(Quality::Excellent));
        assert_eq!(with_neighbor(-40).quality, Some(Quality::Good));
    }

    #[test]
    fn neighbors_on_other_channels_do_not_count() {
        let c = connection(
            vec![
                ap(ME, 5180, -60),
                ap("a0:11:22:33:44:02", 2437, -30),
                ap("a0:11:22:33:44:03", 5745, -30),
            ],
            link(Some(-60)),
        );
        assert_eq!((c.interferers, c.quality), (Some(0), Some(Quality::Good)));
    }

    #[test]
    fn other_names_of_the_same_access_point_do_not_count() {
        let c = connection(
            vec![
                ap(ME, 5180, -50),
                ap("02:11:22:33:44:01", 5180, -50),
                ap("06:11:22:33:44:01", 5180, -51),
                ap("f2:11:22:33:44:01", 5180, -49),
            ],
            link(Some(-50)),
        );
        assert_eq!((c.interferers, c.quality), (Some(0), Some(Quality::Excellent)));
    }

    #[test]
    fn poor_stays_poor() {
        let c = connection(
            vec![ap(ME, 5180, -80), ap("a0:11:22:33:44:02", 5180, -60)],
            link(Some(-80)),
        );
        assert_eq!((c.interferers, c.quality), (Some(1), Some(Quality::Poor)));
    }

    #[test]
    fn a_link_missing_from_the_scan_is_still_described() {
        let c = connection(vec![ap("a0:11:22:33:44:02", 5180, -40)], link(Some(-65)));
        assert_eq!((c.id, c.width_mhz, c.interferers), (None, None, None));
        assert_eq!((c.band, c.channel), (Some(Band::G5), Some(36)));
        assert_eq!((c.ssid.as_deref(), c.bssid.as_deref()), (Some("Kantor"), Some(ME)));
        assert_eq!((c.rssi_dbm, c.quality), (Some(-65), Some(Quality::Good)));

        let c = connection(vec![], link(Some(-127)));
        assert_eq!((c.rssi_dbm, c.signal, c.quality), (None, None, None));
    }
}
