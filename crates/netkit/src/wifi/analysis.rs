//! Which networks overlap, how badly, and which channel is the least busy.

use serde::Serialize;

use super::model::{Band, Network, bssid_bytes, channel_mhz};

/// At or above this signal an overlapping network is a strong interferer.
pub const STRONG_DBM: i32 = -67;
/// At or above this signal it still costs noticeable airtime or noise.
pub const MEDIUM_DBM: i32 = -80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlapKind {
    /// Same primary channel: the networks hear each other and take turns.
    Cochannel,
    /// Different primary channel but shared spectrum: noise and collisions.
    Overlap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Low,
    Medium,
    High,
}

pub fn severity(rssi_dbm: i32) -> Severity {
    if rssi_dbm >= STRONG_DBM {
        Severity::High
    } else if rssi_dbm >= MEDIUM_DBM {
        Severity::Medium
    } else {
        Severity::Low
    }
}

/// A network overlapping the connected one.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlap {
    pub id: String,
    pub kind: OverlapKind,
    pub overlap_mhz: u32,
    pub severity: Severity,
    /// Same name as the connected network (a mesh node or extender of it).
    pub same_ssid: bool,
}

/// How busy one candidate channel is.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelRating {
    pub band: Band,
    /// First (primary) channel of the candidate block.
    pub channel: u32,
    pub width_mhz: u32,
    pub low_mhz: u32,
    pub high_mhz: u32,
    /// Networks overlapping the candidate, the connected one excluded.
    pub aps: u32,
    /// Combined power of those networks, each weighted by the share of its
    /// channel that falls in the candidate. `None` = nothing overlaps.
    pub load_dbm: Option<f64>,
    /// 5 GHz channel with radar detection (DFS).
    pub dfs: bool,
    /// The connected network uses this candidate.
    pub current: bool,
    /// Least busy candidate without DFS.
    pub best: bool,
    /// A DFS candidate that is less busy than `best`.
    pub best_dfs: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub connected_id: Option<String>,
    /// Networks overlapping the connected one, worst first.
    pub overlaps: Vec<Overlap>,
    pub channels: Vec<ChannelRating>,
}

/// Fills the per-network overlap counts and builds the analysis. Networks
/// that were not seen in this round (`missed > 0`) are ignored.
pub fn analyze(networks: &mut [Network]) -> Analysis {
    let active: Vec<usize> = (0..networks.len()).filter(|&i| networks[i].missed == 0).collect();

    for &i in &active {
        let (mut cochannel, mut overlapping) = (0, 0);
        for &j in &active {
            let (a, b) = (&networks[i], &networks[j]);
            if i == j || b.rssi_dbm < MEDIUM_DBM || a.overlap_mhz(b) == 0 || same_radio(a, b) {
                continue;
            }
            if a.primary_mhz == b.primary_mhz {
                cochannel += 1;
            } else {
                overlapping += 1;
            }
        }
        networks[i].cochannel = cochannel;
        networks[i].overlapping = overlapping;
    }

    let connected = active.iter().copied().find(|&i| networks[i].connected);
    let mut overlaps = Vec::new();
    if let Some(c) = connected {
        let me = &networks[c];
        for &j in &active {
            let other = &networks[j];
            let mhz = me.overlap_mhz(other);
            if j == c || mhz == 0 || same_radio(me, other) {
                continue;
            }
            overlaps.push((
                other.rssi_dbm,
                Overlap {
                    id: other.id.clone(),
                    kind: if other.primary_mhz == me.primary_mhz {
                        OverlapKind::Cochannel
                    } else {
                        OverlapKind::Overlap
                    },
                    overlap_mhz: mhz,
                    severity: severity(other.rssi_dbm),
                    same_ssid: me.ssid.is_some() && other.ssid == me.ssid,
                },
            ));
        }
    }
    overlaps.sort_by(|a, b| b.1.severity.cmp(&a.1.severity).then(b.0.cmp(&a.0)));

    let mut channels = Vec::new();
    for band in [Band::G2, Band::G5, Band::G6] {
        let in_band = active.iter().any(|&i| networks[i].band == band);
        let conn = connected.map(|c| &networks[c]).filter(|n| n.band == band);
        if !in_band && conn.is_none() {
            continue;
        }
        let width = match (band, conn) {
            (Band::G2, _) => 20,
            (Band::G5, Some(n)) => n.width_mhz.min(160),
            (Band::G6, Some(n)) => n.width_mhz.min(160),
            _ => 80,
        };
        // The connected AP and the other names its radio sends would move along.
        let others: Vec<&Network> = active
            .iter()
            .map(|&i| &networks[i])
            .filter(|n| n.band == band && !n.connected && !conn.is_some_and(|c| same_radio(c, n)))
            .collect();
        let mut ratings: Vec<ChannelRating> = candidates(band, width)
            .into_iter()
            .map(|(channel, center)| rate(band, channel, center, width, &others, conn))
            .collect();
        mark_best(&mut ratings);
        channels.extend(ratings);
    }

    Analysis {
        connected_id: connected.map(|c| networks[c].id.clone()),
        overlaps: overlaps.into_iter().map(|(_, o)| o).collect(),
        channels,
    }
}

/// Two names broadcast by one radio (e.g. a router's guest network): the same
/// channel span and BSSIDs that differ only in the low bits, allowing for the
/// locally administered bit many vendors set on the extra addresses, or only in
/// the first byte when that bit is set on one of them (further names of UniFi
/// and OpenWrt access points). They share one transmitter, so they do not
/// compete with each other.
pub fn same_radio(a: &Network, b: &Network) -> bool {
    if a.band != b.band || a.primary_mhz != b.primary_mhz || a.low_mhz != b.low_mhz || a.high_mhz != b.high_mhz {
        return false;
    }
    let (Some(x), Some(y)) = (
        a.bssid.as_deref().and_then(bssid_bytes),
        b.bssid.as_deref().and_then(bssid_bytes),
    ) else {
        return false;
    };
    let low_bits = x[0] | 0x02 == y[0] | 0x02 && x[5] & 0xf0 == y[5] & 0xf0;
    let first_byte = (x[0] | y[0]) & 0x02 != 0 && x[5] == y[5];
    x != y && x[1..5] == y[1..5] && (low_bits || first_byte)
}

/// Candidate blocks of a band at a width: (first channel, center channel).
fn candidates(band: Band, width: u32) -> Vec<(u32, u32)> {
    let group = width / 20;
    let center = |start: u32| start + 2 * (group - 1);
    match band {
        Band::G2 => [1, 6, 11].into_iter().map(|c| (c, c)).collect(),
        Band::G5 => {
            let starts: &[u32] = match width {
                20 => &[
                    36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 149,
                    153, 157, 161, 165,
                ],
                40 => &[36, 44, 52, 60, 100, 108, 116, 124, 132, 140, 149, 157],
                80 => &[36, 52, 100, 116, 132, 149],
                _ => &[36, 100],
            };
            starts.iter().map(|&s| (s, center(s))).collect()
        }
        // 20 MHz: the preferred scanning channels (5, 21, ...); wider: aligned blocks.
        Band::G6 if width == 20 => (0..15).map(|k| (5 + 16 * k, 5 + 16 * k)).collect(),
        Band::G6 => {
            let step = 4 * group;
            (0..)
                .map(|k| 1 + step * k)
                .take_while(|&s| s + step - 4 <= 233)
                .map(|s| (s, center(s)))
                .collect()
        }
    }
}

fn rate(
    band: Band,
    channel: u32,
    center_ch: u32,
    width: u32,
    others: &[&Network],
    conn: Option<&Network>,
) -> ChannelRating {
    let center = channel_mhz(band, center_ch);
    let (low, high) = (center - width / 2, center + width / 2);
    let mut aps = 0;
    let mut mw = 0.0;
    for n in others {
        let shared = n.high_mhz.min(high).saturating_sub(n.low_mhz.max(low));
        if shared == 0 {
            continue;
        }
        aps += 1;
        mw += 10f64.powf(f64::from(n.rssi_dbm) / 10.0) * f64::from(shared) / f64::from(n.width_mhz);
    }
    let current = conn.is_some_and(|n| {
        if band == Band::G2 {
            n.channel == channel
        } else {
            low < n.primary_mhz && n.primary_mhz < high
        }
    });
    ChannelRating {
        band,
        channel,
        width_mhz: width,
        low_mhz: low,
        high_mhz: high,
        aps,
        load_dbm: (aps > 0).then(|| (10.0 * mw.log10() * 10.0).round() / 10.0),
        dfs: band == Band::G5 && low < 5730 && high > 5250,
        current,
        best: false,
        best_dfs: false,
    }
}

/// Lower is better: load first (none at all wins), then fewer networks, then
/// staying where the network already is.
fn better(a: &ChannelRating, b: &ChannelRating) -> bool {
    let load = |r: &ChannelRating| r.load_dbm.unwrap_or(f64::NEG_INFINITY);
    match load(a).partial_cmp(&load(b)) {
        Some(std::cmp::Ordering::Less) => true,
        Some(std::cmp::Ordering::Greater) => false,
        _ => (a.aps, !a.current) < (b.aps, !b.current),
    }
}

fn pick(ratings: &[ChannelRating], dfs: bool) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, r) in ratings.iter().enumerate() {
        if r.dfs == dfs && best.is_none_or(|b| better(r, &ratings[b])) {
            best = Some(i);
        }
    }
    best
}

fn mark_best(ratings: &mut [ChannelRating]) {
    let Some(plain) = pick(ratings, false) else {
        // Every candidate is DFS (5 GHz at 160 MHz): the quietest one is the advice.
        if let Some(d) = pick(ratings, true) {
            ratings[d].best = true;
        }
        return;
    };
    ratings[plain].best = true;
    let load = |r: &ChannelRating| r.load_dbm.unwrap_or(f64::NEG_INFINITY);
    if let Some(d) = pick(ratings, true)
        && load(&ratings[d]) < load(&ratings[plain])
    {
        ratings[d].best_dfs = true;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CurrentLink, RawBss, RawScan, normalize};
    use super::*;

    fn ap(bssid: &str, ssid: &str, mhz: u32, width: u32, rssi: i32) -> RawBss {
        RawBss {
            ssid: Some(ssid.into()),
            bssid: Some(bssid.into()),
            rssi_dbm: rssi,
            primary_mhz: mhz,
            width_mhz: Some(width),
            ..Default::default()
        }
    }

    fn scan(networks: Vec<RawBss>, connected: Option<&str>) -> (Vec<Network>, Analysis) {
        let mut list = normalize(&RawScan {
            networks,
            current: connected.map(|b| CurrentLink {
                bssid: Some(b.into()),
                ..Default::default()
            }),
            ..Default::default()
        });
        let a = analyze(&mut list);
        (list, a)
    }

    const ME: &str = "00:11:22:33:44:01";

    #[test]
    fn two_point_four_ghz_neighbors() {
        let (list, a) = scan(
            vec![
                ap(ME, "Rumah", 2412, 20, -45),                     // ch 1
                ap("a0:11:22:33:44:02", "Tetangga", 2422, 20, -60), // ch 3: partial
                ap("a0:11:22:33:44:03", "Kafe", 2412, 20, -72),     // ch 1: co-channel
                ap("a0:11:22:33:44:04", "Kantor", 2437, 20, -50),   // ch 6: no overlap
                ap("a0:11:22:33:44:05", "Rumah", 2412, 20, -85),    // own mesh, weak
            ],
            Some(ME),
        );
        assert_eq!(a.connected_id.as_deref(), Some(ME));
        let ids: Vec<_> = a.overlaps.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["a0:11:22:33:44:02", "a0:11:22:33:44:03", "a0:11:22:33:44:05"]);
        assert_eq!(a.overlaps[0].kind, OverlapKind::Overlap);
        assert_eq!(a.overlaps[0].severity, Severity::High);
        assert_eq!(a.overlaps[0].overlap_mhz, 10);
        assert_eq!(a.overlaps[1].kind, OverlapKind::Cochannel);
        assert_eq!(a.overlaps[1].severity, Severity::Medium);
        assert!(a.overlaps[2].same_ssid);
        assert_eq!(a.overlaps[2].severity, Severity::Low);
        // The weak mesh node does not count; ch 6 only touches ch 3 (5 MHz).
        let me = &list[0];
        assert_eq!((me.cochannel, me.overlapping), (1, 1));
        let ch6 = &list[3];
        assert_eq!((ch6.cochannel, ch6.overlapping), (0, 1));
    }

    #[test]
    fn eighty_mhz_covers_secondary_channels() {
        let (_, a) = scan(
            vec![
                ap(ME, "Rumah", 5180, 80, -50),                 // 36-48
                ap("a0:11:22:33:44:02", "Lain", 5220, 20, -70), // ch 44 inside the block
                ap("a0:11:22:33:44:03", "Jauh", 5260, 20, -40), // ch 52 outside
            ],
            Some(ME),
        );
        assert_eq!(a.overlaps.len(), 1);
        assert_eq!(a.overlaps[0].kind, OverlapKind::Overlap);
        assert_eq!(a.overlaps[0].overlap_mhz, 20);
    }

    #[test]
    fn channel_ratings_recommend_the_quietest() {
        let (_, a) = scan(
            vec![
                ap(ME, "Rumah", 2412, 20, -45),
                ap("a0:11:22:33:44:02", "A", 2412, 20, -55),
                ap("a0:11:22:33:44:03", "B", 2437, 20, -60),
                ap("a0:11:22:33:44:04", "C", 2462, 20, -85),
            ],
            Some(ME),
        );
        let g2: Vec<_> = a.channels.iter().filter(|c| c.band == Band::G2).collect();
        assert_eq!(g2.iter().map(|c| c.channel).collect::<Vec<_>>(), [1, 6, 11]);
        assert!(g2[0].current);
        assert_eq!(g2[0].load_dbm, Some(-55.0));
        let best: Vec<_> = g2.iter().filter(|c| c.best).map(|c| c.channel).collect();
        assert_eq!(best, [11]);
        // No 5 GHz networks and not connected there: no 5 GHz ratings.
        assert!(a.channels.iter().all(|c| c.band == Band::G2));
    }

    #[test]
    fn five_ghz_ratings_use_the_connected_width_and_flag_dfs() {
        let (_, a) = scan(
            vec![
                ap(ME, "Rumah", 5180, 80, -45),
                ap("a0:11:22:33:44:02", "A", 5745, 80, -50), // 149 block busy
            ],
            Some(ME),
        );
        let g5: Vec<_> = a.channels.iter().filter(|c| c.band == Band::G5).collect();
        assert_eq!(
            g5.iter().map(|c| c.channel).collect::<Vec<_>>(),
            [36, 52, 100, 116, 132, 149]
        );
        assert!(g5.iter().all(|c| c.width_mhz == 80));
        assert!(g5[0].current && g5[0].best && g5[0].load_dbm.is_none());
        assert!(g5[1].dfs && g5[4].dfs && !g5[5].dfs);
        assert_eq!(g5[5].aps, 1);
        // An empty DFS block is not better than an empty non-DFS block.
        assert!(g5.iter().all(|c| !c.best_dfs));
    }

    #[test]
    fn dfs_alternative_when_every_plain_block_is_busy() {
        let (_, a) = scan(
            vec![
                ap(ME, "Rumah", 5180, 80, -45),
                ap("a0:11:22:33:44:02", "A", 5180, 80, -60),
                ap("a0:11:22:33:44:03", "B", 5745, 80, -55),
            ],
            Some(ME),
        );
        let g5: Vec<_> = a.channels.iter().filter(|c| c.band == Band::G5).collect();
        assert!(g5[0].best, "36 (-60 dBm) is quieter than 149 (-55 dBm)");
        assert!(g5[1].best_dfs, "52 is empty");
    }

    #[test]
    fn six_ghz_candidates() {
        assert_eq!(candidates(Band::G6, 20).first(), Some(&(5, 5)));
        assert_eq!(candidates(Band::G6, 20).last(), Some(&(229, 229)));
        let c80 = candidates(Band::G6, 80);
        assert_eq!(c80.first(), Some(&(1, 7)));
        assert_eq!(c80.last(), Some(&(209, 215)));
        let c160 = candidates(Band::G6, 160);
        assert_eq!(c160.last(), Some(&(193, 207)));
    }

    #[test]
    fn missed_networks_are_ignored() {
        let mut list = normalize(&RawScan {
            networks: vec![
                ap(ME, "Rumah", 2412, 20, -45),
                ap("a0:11:22:33:44:02", "A", 2412, 20, -50),
            ],
            current: Some(CurrentLink {
                bssid: Some(ME.into()),
                ..Default::default()
            }),
            ..Default::default()
        });
        list[1].missed = 1;
        let a = analyze(&mut list);
        assert!(a.overlaps.is_empty());
        assert_eq!(list[0].cochannel, 0);
    }

    #[test]
    fn guest_network_of_the_same_radio_is_not_interference() {
        let (list, a) = scan(
            vec![
                ap(ME, "Rumah", 2412, 20, -45),
                // Same router: locally administered bit set, low bits differ.
                ap("02:11:22:33:44:02", "Rumah-Tamu", 2412, 20, -46),
                ap("a0:11:22:33:44:09", "Tetangga", 2412, 20, -60),
            ],
            Some(ME),
        );
        let ids: Vec<_> = a.overlaps.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["a0:11:22:33:44:09"]);
        assert_eq!(list[0].cochannel, 1);
        let ch1 = a
            .channels
            .iter()
            .find(|c| c.band == Band::G2 && c.channel == 1)
            .unwrap();
        assert_eq!((ch1.aps, ch1.load_dbm), (1, Some(-60.0)));
    }

    #[test]
    fn same_radio_needs_the_same_span_and_close_addresses() {
        let (list, _) = scan(
            vec![
                ap(ME, "Rumah", 2412, 20, -45),
                ap("00:11:22:33:44:f1", "Jauh", 2412, 20, -50), // other high nibble
                ap("00:11:22:33:44:02", "Lain", 2437, 20, -50), // other channel
                ap("f2:11:22:33:44:01", "Tamu", 2412, 20, -50), // first byte, locally administered
                ap("a0:11:22:33:44:01", "Beda", 2412, 20, -50), // first byte, another vendor
            ],
            None,
        );
        assert!(!same_radio(&list[0], &list[1]));
        assert!(!same_radio(&list[0], &list[2]));
        assert!(!same_radio(&list[0], &list[0]));
        assert!(same_radio(&list[0], &list[3]));
        assert!(!same_radio(&list[0], &list[4]));
    }

    #[test]
    fn five_ghz_at_160_still_gets_a_recommendation() {
        let (_, a) = scan(
            vec![
                ap(ME, "Rumah", 5180, 160, -45),
                ap("a0:11:22:33:44:02", "A", 5500, 80, -50),
            ],
            Some(ME),
        );
        let g5: Vec<_> = a.channels.iter().filter(|c| c.band == Band::G5).collect();
        assert_eq!(g5.iter().map(|c| c.channel).collect::<Vec<_>>(), [36, 100]);
        assert!(g5.iter().all(|c| c.dfs));
        assert!(g5[0].best && g5[0].current && !g5[1].best);
    }
}
