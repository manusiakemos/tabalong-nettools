//! Channel math and the normalized network record.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{RawBss, RawScan, ie};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Band {
    #[serde(rename = "2.4")]
    G2,
    #[serde(rename = "5")]
    G5,
    #[serde(rename = "6")]
    G6,
}

impl Band {
    /// Band of a 20 MHz channel center frequency.
    pub fn of_mhz(mhz: u32) -> Option<Band> {
        match mhz {
            2401..=2495 => Some(Band::G2),
            5150..=5924 => Some(Band::G5),
            5925..=7125 => Some(Band::G6),
            _ => None,
        }
    }
}

/// Center frequency (MHz) of a channel number in a band.
pub fn channel_mhz(band: Band, channel: u32) -> u32 {
    match band {
        Band::G2 if channel == 14 => 2484,
        Band::G2 => 2407 + 5 * channel,
        Band::G5 => 5000 + 5 * channel,
        Band::G6 if channel == 2 => 5935,
        Band::G6 => 5950 + 5 * channel,
    }
}

/// Channel number of a center frequency (MHz) in a band.
pub fn mhz_channel(band: Band, mhz: u32) -> u32 {
    match band {
        Band::G2 if mhz == 2484 => 14,
        Band::G2 => mhz.saturating_sub(2407) / 5,
        Band::G5 => mhz.saturating_sub(5000) / 5,
        Band::G6 if mhz < 5950 => 2,
        Band::G6 => (mhz - 5950) / 5,
    }
}

/// Center channel of the `width` MHz block that contains `primary`, following
/// the 802.11 channelization. `secondary` is the 2.4 GHz 40 MHz direction
/// (+1 above, -1 below); without it channels 1-7 are assumed to go up.
pub fn block_center(band: Band, primary: u32, width: u32, secondary: Option<i8>) -> Option<u32> {
    if width == 20 {
        return Some(primary);
    }
    match band {
        Band::G2 => {
            if width != 40 {
                return None;
            }
            let up = secondary.map_or(primary <= 7, |s| s > 0);
            if up { Some(primary + 2) } else { primary.checked_sub(2) }
        }
        Band::G5 => {
            let base = match primary {
                36..=144 => 36,
                149..=177 => 149,
                _ => return None,
            };
            grid_center(primary, base, width, 160)
        }
        Band::G6 => {
            let center = grid_center(primary, 1, width, 320)?;
            // The first 320 MHz plan ends at channel 189; above it the second
            // plan (centers 63, 127, 191) applies.
            if width == 320 && center + 30 > 233 {
                Some(center - 32)
            } else {
                Some(center)
            }
        }
    }
}

/// Blocks on a grid of 20 MHz channels 4 numbers apart, starting at `base`.
fn grid_center(primary: u32, base: u32, width: u32, max_width: u32) -> Option<u32> {
    let offset = primary.checked_sub(base)?;
    if !matches!(width, 40 | 80 | 160 | 320) || width > max_width || !offset.is_multiple_of(4) {
        return None;
    }
    let group = width / 20;
    let index = offset / 4;
    let start = base + 4 * (index / group * group);
    Some(start + 2 * (group - 1))
}

/// Lowest and highest frequency (MHz) a channel of the band may use.
fn band_edges(band: Band) -> (u32, u32) {
    match band {
        Band::G2 => (2401, 2495),
        Band::G5 => (5150, 5895),
        Band::G6 => (5925, 7125),
    }
}

/// A normalized access point. Serialized as the `networks` entries of an item.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    /// Stable key across rounds: the BSSID when known.
    pub id: String,
    pub ssid: Option<String>,
    pub bssid: Option<String>,
    pub rssi_dbm: i32,
    pub band: Band,
    /// Primary channel number.
    pub channel: u32,
    pub width_mhz: u32,
    /// Center frequency of the whole channel.
    pub center_mhz: u32,
    pub low_mhz: u32,
    pub high_mhz: u32,
    pub security: Option<String>,
    pub generation: Option<u8>,
    pub connected: bool,
    /// Rounds since this network was last seen (0 = seen in this round).
    pub missed: u8,
    /// Other networks of this round on the same primary channel, at least `MEDIUM_DBM`.
    pub cochannel: u32,
    /// Other networks of this round partially overlapping, at least `MEDIUM_DBM`.
    pub overlapping: u32,
    /// Center frequency of the primary 20 MHz channel.
    #[serde(skip)]
    pub primary_mhz: u32,
}

impl Network {
    /// MHz shared by the channels of two networks (0 = none or other band).
    pub fn overlap_mhz(&self, other: &Network) -> u32 {
        if self.band != other.band {
            return 0;
        }
        self.high_mhz
            .min(other.high_mhz)
            .saturating_sub(self.low_mhz.max(other.low_mhz))
    }
}

/// Lowercase `aa:bb:cc:dd:ee:ff`; groups without a leading zero (`0:1a:...`) are padded.
pub(super) fn clean_bssid(s: Option<&str>) -> Option<String> {
    let s = s?.trim().to_ascii_lowercase().replace('-', ":");
    let groups: Vec<&str> = s.split(':').collect();
    let ok = groups.len() == 6
        && groups
            .iter()
            .all(|p| (1..=2).contains(&p.len()) && p.chars().all(|c| c.is_ascii_hexdigit()));
    if !ok {
        return None;
    }
    let s = groups.iter().map(|p| format!("{p:0>2}")).collect::<Vec<_>>().join(":");
    // Android reports 02:00:00:00:00:00 when the real address is withheld.
    (s != "00:00:00:00:00:00" && s != "02:00:00:00:00:00").then_some(s)
}

/// The six bytes of a cleaned BSSID.
pub(super) fn bssid_bytes(s: &str) -> Option<[u8; 6]> {
    let mut out = [0u8; 6];
    let mut parts = s.split(':');
    for b in &mut out {
        *b = u8::from_str_radix(parts.next()?, 16).ok()?;
    }
    parts.next().is_none().then_some(out)
}

fn clean_ssid(s: Option<&str>) -> Option<String> {
    let s = s?.trim_end_matches('\0');
    (!s.is_empty() && !s.chars().all(|c| c == '\0')).then(|| s.to_string())
}

/// Width and center (MHz) of a network: what the OS reports, else the
/// operation elements, else the standard block, else 20 MHz.
fn channel_span(raw: &RawBss, band: Band, primary: u32, primary_mhz: u32, info: &ie::IeInfo) -> (u32, u32) {
    let (lowest, highest) = band_edges(band);
    let fits = |width: u32, center: u32| {
        let half = width / 2;
        matches!(width, 20 | 40 | 80 | 160 | 320)
            && !(band == Band::G2 && width > 40)
            && center >= half
            && center - half <= primary_mhz - 10
            && primary_mhz + 10 <= center + half
            && center - half >= lowest
            && center + half <= highest
    };
    let from_ie = info
        .width_center(band, primary)
        .map(|(w, c)| (w, channel_mhz(band, c)))
        .filter(|&(w, c)| fits(w, c));
    // A reported center must sit on the standard block (e.g. not the 80 MHz
    // segment center of a 160 MHz channel). 320 MHz has two plans, 2.4 GHz none.
    let aligned = |width: u32, center: u32| {
        band == Band::G2
            || width == 320
            || block_center(band, primary, width, None).is_none_or(|c| channel_mhz(band, c) == center)
    };
    match raw.width_mhz.filter(|&w| w > 20) {
        Some(width) => {
            if let Some(center) = raw.center_mhz.filter(|&c| fits(width, c) && aligned(width, c)) {
                return (width, center);
            }
            if let Some((w, c)) = from_ie
                && w == width
            {
                return (w, c);
            }
            let secondary = info.ht.as_ref().map(|h| h.secondary).filter(|&s| s != 0);
            block_center(band, primary, width, secondary)
                .map(|c| channel_mhz(band, c))
                .filter(|&c| fits(width, c))
                .map_or((20, primary_mhz), |c| (width, c))
        }
        None if raw.width_mhz.is_some() => (20, primary_mhz),
        None => from_ie.unwrap_or((20, primary_mhz)),
    }
}

/// Primary channel of a network. On 2.4 GHz a beacon can be received on a
/// neighboring channel (Windows reports the frequency it was heard on), so
/// the channel the AP announces in its DS Parameter Set or HT Operation
/// element wins when it is close.
fn primary_channel(band: Band, reported: u32, info: &ie::IeInfo) -> u32 {
    if band != Band::G2 {
        return reported;
    }
    info.ds_channel
        .or(info.ht.map(|h| h.primary))
        .filter(|&c| (1..=14).contains(&c) && c.abs_diff(reported) <= 4)
        .unwrap_or(reported)
}

/// Turns one OS scan into networks: channel span, names, security, and the
/// connected flag. Networks outside 2.4/5/6 GHz are dropped.
pub fn normalize(scan: &RawScan) -> Vec<Network> {
    let mut out: Vec<Network> = Vec::with_capacity(scan.networks.len());
    let mut ids: HashMap<String, u32> = HashMap::new();
    for (index, raw) in scan.networks.iter().enumerate() {
        let Some(band) = Band::of_mhz(raw.primary_mhz) else {
            continue;
        };
        let info = raw.ies.as_deref().map(ie::parse).unwrap_or_default();
        let primary = primary_channel(band, mhz_channel(band, raw.primary_mhz), &info);
        let primary_mhz = channel_mhz(band, primary);
        let (width, center) = channel_span(raw, band, primary, primary_mhz, &info);
        let ssid = clean_ssid(raw.ssid.as_deref()).or_else(|| clean_ssid(info.ssid.as_deref()));
        let bssid = clean_bssid(raw.bssid.as_deref());
        let base_id = match (&bssid, &ssid) {
            (Some(b), _) => b.clone(),
            (None, Some(s)) => format!("{s}@{primary_mhz}"),
            (None, None) => format!("#{index}@{primary_mhz}"),
        };
        let n = ids.entry(base_id.clone()).or_insert(0);
        *n += 1;
        let id = if *n == 1 { base_id } else { format!("{base_id}~{n}") };
        let security = raw
            .security
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| info.security(raw.privacy));
        out.push(Network {
            id,
            ssid,
            bssid,
            // Keeps the power sums finite whatever a driver reports.
            rssi_dbm: raw.rssi_dbm.clamp(-120, 0),
            band,
            channel: primary,
            width_mhz: width,
            center_mhz: center,
            low_mhz: center - width / 2,
            high_mhz: center + width / 2,
            security,
            generation: raw.generation.or_else(|| info.generation()),
            connected: false,
            missed: 0,
            cochannel: 0,
            overlapping: 0,
            primary_mhz,
        });
    }
    if let Some(i) = connected_index(scan, &out) {
        out[i].connected = true;
    }
    out
}

/// Finds the connected network: by BSSID, else by name and channel, else by
/// channel and the signal closest to the link's.
fn connected_index(scan: &RawScan, networks: &[Network]) -> Option<usize> {
    let cur = scan.current.as_ref()?;
    if let Some(b) = clean_bssid(cur.bssid.as_deref())
        && let Some(i) = networks.iter().position(|n| n.bssid.as_deref() == Some(b.as_str()))
    {
        return Some(i);
    }
    // Windows only knows the channel number, which is ambiguous between bands.
    let on_link = |n: &Network| match (cur.primary_mhz, cur.channel) {
        (Some(mhz), _) => n.primary_mhz == mhz,
        (None, Some(ch)) => n.channel == ch,
        (None, None) => false,
    };
    if cur.primary_mhz.is_none() && cur.channel.is_none() {
        return None;
    }
    let ssid = clean_ssid(cur.ssid.as_deref());
    let same_channel = || networks.iter().enumerate().filter(move |(_, n)| on_link(n));
    if let Some(s) = &ssid {
        let named: Vec<_> = same_channel().filter(|(_, n)| n.ssid.as_ref() == Some(s)).collect();
        if !named.is_empty() {
            return closest(named, cur.rssi_dbm);
        }
        // A known name that is not on that channel: better no guess than a wrong one.
        if networks.iter().any(|n| n.ssid.is_some()) {
            return None;
        }
    }
    closest(same_channel().collect(), cur.rssi_dbm)
}

fn closest(candidates: Vec<(usize, &Network)>, rssi: Option<i32>) -> Option<usize> {
    candidates
        .into_iter()
        .min_by_key(|(_, n)| match rssi {
            Some(r) => (n.rssi_dbm - r).abs(),
            // Without the link's signal, the strongest one.
            None => -n.rssi_dbm,
        })
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::super::CurrentLink;
    use super::*;

    fn raw(mhz: u32, rssi: i32) -> RawBss {
        RawBss {
            rssi_dbm: rssi,
            primary_mhz: mhz,
            ..Default::default()
        }
    }

    fn one(r: RawBss) -> Network {
        normalize(&RawScan {
            networks: vec![r],
            ..Default::default()
        })
        .remove(0)
    }

    #[test]
    fn channel_numbers_and_frequencies() {
        assert_eq!(channel_mhz(Band::G2, 1), 2412);
        assert_eq!(channel_mhz(Band::G2, 14), 2484);
        assert_eq!(mhz_channel(Band::G2, 2484), 14);
        assert_eq!(mhz_channel(Band::G2, 2437), 6);
        assert_eq!(mhz_channel(Band::G5, 5745), 149);
        assert_eq!(mhz_channel(Band::G6, 5955), 1);
        assert_eq!(mhz_channel(Band::G6, 5935), 2);
        assert_eq!(Band::of_mhz(5955), Some(Band::G6));
        assert_eq!(Band::of_mhz(5825), Some(Band::G5));
        assert_eq!(Band::of_mhz(60_480), None);
    }

    #[test]
    fn standard_blocks() {
        assert_eq!(block_center(Band::G5, 44, 80, None), Some(42));
        assert_eq!(block_center(Band::G5, 64, 160, None), Some(50));
        assert_eq!(block_center(Band::G5, 140, 80, None), Some(138));
        assert_eq!(block_center(Band::G5, 157, 80, None), Some(155));
        assert_eq!(block_center(Band::G5, 40, 40, None), Some(38));
        assert_eq!(block_center(Band::G6, 37, 160, None), Some(47));
        assert_eq!(block_center(Band::G6, 5, 80, None), Some(7));
        assert_eq!(block_center(Band::G2, 1, 40, None), Some(3));
        assert_eq!(block_center(Band::G2, 11, 40, None), Some(9));
        assert_eq!(block_center(Band::G2, 6, 40, Some(1)), Some(8));
        assert_eq!(block_center(Band::G2, 6, 80, None), None);
    }

    #[test]
    fn os_width_without_center_uses_the_block() {
        let n = one(RawBss {
            width_mhz: Some(80),
            ..raw(5220, -60) // channel 44
        });
        assert_eq!((n.channel, n.center_mhz, n.low_mhz, n.high_mhz), (44, 5210, 5170, 5250));
    }

    #[test]
    fn os_center_that_does_not_contain_the_primary_is_ignored() {
        let n = one(RawBss {
            width_mhz: Some(80),
            center_mhz: Some(5530),
            ..raw(5180, -60)
        });
        assert_eq!((n.low_mhz, n.high_mhz), (5170, 5250));
    }

    #[test]
    fn os_center_off_the_standard_block_is_replaced() {
        // 160 MHz on channel 52 reported with the 80 MHz segment center (58).
        let n = one(RawBss {
            width_mhz: Some(160),
            center_mhz: Some(5290),
            ..raw(5260, -60)
        });
        assert_eq!((n.center_mhz, n.low_mhz, n.high_mhz), (5250, 5170, 5330));
    }

    #[test]
    fn bssid_and_ssid_cleanup() {
        let n = one(RawBss {
            ssid: Some("\0\0".into()),
            bssid: Some("AA-BB-CC-DD-EE-0F".into()),
            ..raw(2412, -40)
        });
        assert_eq!(n.ssid, None);
        assert_eq!(n.bssid.as_deref(), Some("aa:bb:cc:dd:ee:0f"));
        assert_eq!(n.id, "aa:bb:cc:dd:ee:0f");
        let n = one(RawBss {
            bssid: Some("02:00:00:00:00:00".into()),
            ..raw(2412, -40)
        });
        assert_eq!(n.bssid, None);
    }

    #[test]
    fn duplicate_ids_get_a_suffix() {
        let r = RawBss {
            ssid: Some("Cafe".into()),
            ..raw(2437, -60)
        };
        let list = normalize(&RawScan {
            networks: vec![r.clone(), r],
            ..Default::default()
        });
        assert_eq!(list[0].id, "Cafe@2437");
        assert_eq!(list[1].id, "Cafe@2437~2");
    }

    #[test]
    fn connected_by_channel_and_signal_when_names_are_hidden() {
        let scan = RawScan {
            networks: vec![raw(5180, -70), raw(5180, -45), raw(2412, -44)],
            current: Some(CurrentLink {
                primary_mhz: Some(5180),
                rssi_dbm: Some(-47),
                ..Default::default()
            }),
            names_hidden: true,
            ..Default::default()
        };
        let list = normalize(&scan);
        assert!(list[1].connected);
        assert_eq!(list.iter().filter(|n| n.connected).count(), 1);
    }

    #[test]
    fn ds_parameter_set_fixes_a_beacon_heard_on_the_next_channel() {
        let n = one(RawBss {
            ies: Some(vec![3, 1, 6]),
            ..raw(2432, -60) // received on channel 5
        });
        assert_eq!((n.channel, n.low_mhz, n.high_mhz), (6, 2427, 2447));
        // A far-off value is not trusted.
        let n = one(RawBss {
            ies: Some(vec![3, 1, 13]),
            ..raw(2412, -60)
        });
        assert_eq!(n.channel, 1);
    }

    #[test]
    fn channels_stay_inside_the_band() {
        // Channel 13 claiming a secondary channel above would reach 2502 MHz.
        let n = one(RawBss {
            width_mhz: Some(40),
            ies: Some(vec![61, 2, 13, 0x05]),
            ..raw(2472, -60)
        });
        assert_eq!((n.width_mhz, n.high_mhz), (20, 2482));
        assert_eq!(block_center(Band::G6, 197, 320, None), Some(191));
        assert_eq!(block_center(Band::G6, 37, 320, None), Some(31));
        assert_eq!(block_center(Band::G6, 0, 80, None), None);
    }

    #[test]
    fn bssid_without_leading_zeros_is_padded() {
        let n = one(RawBss {
            bssid: Some("0:1a:2b:3c:4d:5".into()),
            ..raw(2412, -40)
        });
        assert_eq!(n.bssid.as_deref(), Some("00:1a:2b:3c:4d:05"));
        assert_eq!(bssid_bytes("00:1a:2b:3c:4d:05"), Some([0, 0x1a, 0x2b, 0x3c, 0x4d, 5]));
    }

    #[test]
    fn signal_is_clamped() {
        assert_eq!(one(raw(2412, -1_000_000)).rssi_dbm, -120);
    }

    #[test]
    fn connected_by_channel_number_when_the_bssid_is_unknown() {
        let named = |s: &str, mhz, rssi| RawBss {
            ssid: Some(s.into()),
            bssid: Some("a0:00:00:00:00:01".into()),
            ..raw(mhz, rssi)
        };
        let scan = RawScan {
            networks: vec![named("Kantor", 5955, -70), named("Kantor", 2412, -48)],
            current: Some(CurrentLink {
                bssid: Some("b0:00:00:00:00:09".into()),
                ssid: Some("Kantor".into()),
                channel: Some(1),
                rssi_dbm: Some(-50),
                ..Default::default()
            }),
            ..Default::default()
        };
        let list = normalize(&scan);
        assert!(list[1].connected && !list[0].connected);
    }

    #[test]
    fn connected_by_name_on_the_same_channel() {
        let named = |s: &str, mhz, rssi| RawBss {
            ssid: Some(s.into()),
            ..raw(mhz, rssi)
        };
        let scan = RawScan {
            networks: vec![named("Tetangga", 2437, -40), named("Rumah", 2437, -62)],
            current: Some(CurrentLink {
                ssid: Some("Rumah".into()),
                primary_mhz: Some(2437),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(normalize(&scan)[1].connected);
    }
}
