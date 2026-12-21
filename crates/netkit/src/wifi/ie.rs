//! 802.11 information elements: channel width and center, security, and
//! Wi-Fi generation from the tagged parameters of a beacon.

use super::model::Band;

const EID_SSID: u8 = 0;
const EID_DS_PARAMS: u8 = 3;
const EID_RSN: u8 = 48;
const EID_HT_OPERATION: u8 = 61;
const EID_VHT_OPERATION: u8 = 192;
const EID_VENDOR: u8 = 221;
const EID_EXTENSION: u8 = 255;
const EXT_HE_CAPABILITIES: u8 = 35;
const EXT_HE_OPERATION: u8 = 36;
const EXT_EHT_OPERATION: u8 = 106;
const EXT_EHT_CAPABILITIES: u8 = 108;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ht {
    pub primary: u32,
    /// +1 secondary channel above, -1 below, 0 none.
    pub secondary: i8,
    /// STA channel width bit: 40 MHz may be used.
    pub any_width: bool,
    /// Channel Center Frequency Segment 2 (802.11-2020 extended NSS bandwidth):
    /// the 160 MHz center of a VHT AP that leaves CCFS1 at 0. 0 = not used.
    pub ccfs2: u32,
}

/// A width code with the two channel center frequency segments (channel numbers).
/// The meaning of `width` depends on the element it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChanOp {
    pub width: u8,
    pub ccfs0: u32,
    pub ccfs1: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct IeInfo {
    pub ssid: Option<String>,
    pub ds_channel: Option<u32>,
    pub ht: Option<Ht>,
    pub vht: Option<ChanOp>,
    pub he: bool,
    /// HE Operation, 6 GHz Operation Information (width 0=20, 1=40, 2=80, 3=160).
    pub he_6ghz: Option<ChanOp>,
    pub eht: bool,
    /// EHT Operation Information (width 0=20 ... 3=160, 4=320).
    pub eht_op: Option<ChanOp>,
    /// AKM suite types of the RSN element with the IEEE OUI.
    pub rsn_akms: Option<Vec<u8>>,
    pub wpa: bool,
}

/// Parses tagged parameters. Truncated or malformed elements end the parse
/// but keep what was read before them.
pub fn parse(data: &[u8]) -> IeInfo {
    let mut info = IeInfo::default();
    let mut i = 0;
    while i + 2 <= data.len() {
        let id = data[i];
        let len = data[i + 1] as usize;
        let Some(body) = data.get(i + 2..i + 2 + len) else {
            break;
        };
        i += 2 + len;
        match id {
            EID_SSID if info.ssid.is_none() && body.iter().any(|&b| b != 0) => {
                info.ssid = Some(String::from_utf8_lossy(body).into_owned());
            }
            EID_DS_PARAMS if !body.is_empty() => info.ds_channel = Some(u32::from(body[0])),
            EID_HT_OPERATION if body.len() >= 2 => {
                info.ht = Some(Ht {
                    primary: u32::from(body[0]),
                    secondary: match body[1] & 0x03 {
                        1 => 1,
                        3 => -1,
                        _ => 0,
                    },
                    any_width: body[1] & 0x04 != 0,
                    // Bits 13-20 of the HT Operation Information = bits 5-12 of its second subset.
                    ccfs2: body
                        .get(2..4)
                        .map_or(0, |s| (u32::from(u16::from_le_bytes([s[0], s[1]])) & 0x1fe0) >> 5),
                });
            }
            EID_VHT_OPERATION if body.len() >= 3 => info.vht = Some(chan_op(body[0], body[1], body[2])),
            EID_RSN => info.rsn_akms = Some(rsn_akms(body)),
            EID_VENDOR if body.len() >= 4 && body[..4] == [0x00, 0x50, 0xf2, 0x01] => info.wpa = true,
            EID_EXTENSION if !body.is_empty() => parse_extension(body[0], &body[1..], &mut info),
            _ => {}
        }
    }
    info
}

/// Two center segments: 160 MHz when the second is the 160 MHz center 8
/// channels from the first; otherwise 80+80 MHz, shown as the 80 MHz segment
/// that carries the primary channel (the first one).
fn wide(seg0: u32, seg1: u32) -> (u32, u32) {
    if seg1.abs_diff(seg0) == 8 {
        (160, seg1)
    } else {
        (80, seg0)
    }
}

fn chan_op(width: u8, ccfs0: u8, ccfs1: u8) -> ChanOp {
    ChanOp {
        width,
        ccfs0: u32::from(ccfs0),
        ccfs1: u32::from(ccfs1),
    }
}

fn parse_extension(ext: u8, d: &[u8], info: &mut IeInfo) {
    match ext {
        EXT_HE_CAPABILITIES => info.he = true,
        EXT_HE_OPERATION => {
            info.he = true;
            // HE Operation Parameters (3), BSS Color (1), Basic HE-MCS and NSS Set (2).
            if d.len() < 6 {
                return;
            }
            let params = u32::from(d[0]) | u32::from(d[1]) << 8 | u32::from(d[2]) << 16;
            let mut pos = 6;
            if params & (1 << 14) != 0 {
                // VHT Operation Information, for 5 GHz APs without a VHT Operation element.
                if let Some(v) = d.get(pos..pos + 3)
                    && info.vht.is_none()
                {
                    info.vht = Some(chan_op(v[0], v[1], v[2]));
                }
                pos += 3;
            }
            if params & (1 << 15) != 0 {
                pos += 1; // Max Co-Hosted BSSID Indicator
            }
            if params & (1 << 17) != 0
                && let Some(op) = d.get(pos..pos + 5)
            {
                // Primary Channel, Control, CCFS0, CCFS1, Minimum Rate.
                info.he_6ghz = Some(chan_op(op[1] & 0x03, op[2], op[3]));
            }
        }
        EXT_EHT_OPERATION => {
            info.eht = true;
            // EHT Operation Parameters (1), Basic EHT-MCS and NSS Set (4), then
            // EHT Operation Information (Control, CCFS0, CCFS1) when bit 0 is set.
            if let Some(&params) = d.first()
                && params & 0x01 != 0
                && let Some(op) = d.get(5..8)
            {
                info.eht_op = Some(chan_op(op[0] & 0x07, op[1], op[2]));
            }
        }
        EXT_EHT_CAPABILITIES => info.eht = true,
        _ => {}
    }
}

/// AKM suite types (OUI 00-0F-AC) of an RSN element; empty when the list is missing.
fn rsn_akms(b: &[u8]) -> Vec<u8> {
    let u16_at = |p: usize| b.get(p..p + 2).map(|s| usize::from(u16::from_le_bytes([s[0], s[1]])));
    // Version (2), group cipher (4), pairwise count (2) and list.
    let Some(pairwise) = u16_at(6) else {
        return Vec::new();
    };
    let akm_pos = 8 + 4 * pairwise;
    let Some(count) = u16_at(akm_pos) else {
        return Vec::new();
    };
    (0..count)
        .filter_map(|k| b.get(akm_pos + 2 + 4 * k..akm_pos + 6 + 4 * k))
        .filter(|s| s[..3] == [0x00, 0x0f, 0xac])
        .map(|s| s[3])
        .collect()
}

impl IeInfo {
    pub fn generation(&self) -> Option<u8> {
        if self.eht {
            Some(7)
        } else if self.he {
            Some(6)
        } else if self.vht.is_some() {
            Some(5)
        } else if self.ht.is_some() {
            Some(4)
        } else {
            None
        }
    }

    /// Security label from the RSN/WPA elements and the capability privacy bit.
    pub fn security(&self, privacy: Option<bool>) -> Option<String> {
        let label = if let Some(akms) = &self.rsn_akms {
            let any = |set: &[u8]| akms.iter().any(|a| set.contains(a));
            // 802.1X variants, FILS (14-17) and the SHA-384 suites of WPA3-Enterprise (22, 23).
            if any(&[1, 3, 5, 11, 12, 13, 14, 15, 16, 17, 22, 23]) {
                "Enterprise"
            } else if any(&[8, 9, 24, 25]) {
                if any(&[2, 4, 6]) { "WPA2/WPA3" } else { "WPA3" }
            } else if any(&[18]) {
                "OWE"
            } else {
                "WPA2"
            }
        } else if self.wpa {
            "WPA"
        } else {
            match privacy? {
                true => "WEP",
                false => "Open",
            }
        };
        Some(label.to_string())
    }

    /// Width (MHz) and center channel number announced by the operation elements.
    pub fn width_center(&self, band: Band, primary: u32) -> Option<(u32, u32)> {
        if band == Band::G6 {
            if let Some(e) = self.eht_op
                && e.width == 4
                && e.ccfs1 != 0
            {
                return Some((320, e.ccfs1));
            }
            let op = self.he_6ghz?;
            return Some(match op.width {
                0 => (20, primary),
                1 => (40, op.ccfs0),
                2 => (80, op.ccfs0),
                _ if op.ccfs1 == 0 => (160, op.ccfs0),
                _ => wide(op.ccfs0, op.ccfs1),
            });
        }
        if band == Band::G5
            && let Some(v) = self.vht
        {
            // Extended NSS bandwidth APs put the 160 MHz center in the HT element's CCFS2.
            let seg1 = if v.ccfs1 != 0 {
                v.ccfs1
            } else {
                self.ht.map_or(0, |h| h.ccfs2)
            };
            match v.width {
                1 if seg1 != 0 => return Some(wide(v.ccfs0, seg1)),
                1 | 3 => return Some((80, v.ccfs0)),
                2 => return Some((160, v.ccfs0)),
                _ => {}
            }
        }
        let ht = self.ht?;
        if ht.any_width && ht.secondary != 0 {
            let center = primary.checked_add_signed(2 * i32::from(ht.secondary))?;
            return Some((40, center));
        }
        Some((20, primary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![id, body.len() as u8];
        v.extend_from_slice(body);
        v
    }

    fn ies(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn ht_40_below_on_2_4_ghz() {
        let info = parse(&ies(&[
            el(EID_SSID, b"Rumah"),
            el(EID_HT_OPERATION, &[11, 0x07, 0, 0, 0]),
        ]));
        assert_eq!(info.ssid.as_deref(), Some("Rumah"));
        assert_eq!(info.width_center(Band::G2, 11), Some((40, 9)));
        assert_eq!(info.generation(), Some(4));
    }

    #[test]
    fn ht_without_width_permission_stays_20() {
        let info = parse(&el(EID_HT_OPERATION, &[6, 0x01]));
        assert_eq!(info.width_center(Band::G2, 6), Some((20, 6)));
    }

    #[test]
    fn vht_80_and_160() {
        let ht = el(EID_HT_OPERATION, &[44, 0x05]);
        let info = parse(&ies(&[ht.clone(), el(EID_VHT_OPERATION, &[1, 42, 0, 0, 0])]));
        assert_eq!(info.width_center(Band::G5, 44), Some((80, 42)));
        assert_eq!(info.generation(), Some(5));
        // 160 MHz the 802.11-2016 way: CCFS0 = 80 MHz segment, CCFS1 = 160 MHz center.
        let info = parse(&ies(&[ht.clone(), el(EID_VHT_OPERATION, &[1, 42, 50, 0, 0])]));
        assert_eq!(info.width_center(Band::G5, 44), Some((160, 50)));
        // Deprecated width code 2.
        let info = parse(&ies(&[ht, el(EID_VHT_OPERATION, &[2, 50, 0, 0, 0])]));
        assert_eq!(info.width_center(Band::G5, 44), Some((160, 50)));
    }

    #[test]
    fn he_6ghz_operation() {
        // Params with bit 17 (6 GHz Operation Information present), BSS color, MCS set,
        // then primary 37, control = 3 (160 MHz), CCFS0 39, CCFS1 47, min rate.
        let he = el(
            EID_EXTENSION,
            &[
                EXT_HE_OPERATION,
                0x00,
                0x00,
                0x02,
                0x01,
                0xfc,
                0xff,
                37,
                0x03,
                39,
                47,
                6,
            ],
        );
        let info = parse(&he);
        assert!(info.he);
        assert_eq!(info.width_center(Band::G6, 37), Some((160, 47)));
        assert_eq!(info.generation(), Some(6));
    }

    #[test]
    fn he_operation_with_vht_info_and_cohosted_bssid() {
        // Bits 14 and 15 set: VHT info (3 bytes) and co-hosted indicator (1 byte).
        let he = el(
            EID_EXTENSION,
            &[EXT_HE_OPERATION, 0x00, 0xc0, 0x00, 0x01, 0xfc, 0xff, 1, 155, 0, 0],
        );
        let info = parse(&he);
        assert_eq!(
            info.vht,
            Some(ChanOp {
                width: 1,
                ccfs0: 155,
                ccfs1: 0
            })
        );
        assert_eq!(info.width_center(Band::G5, 149), Some((80, 155)));
    }

    #[test]
    fn vht_160_from_ht_ccfs2() {
        // Extended NSS bandwidth: VHT CCFS1 = 0, the 160 MHz center (50) sits in
        // bits 5-12 of the HT Operation Information's second subset.
        let ht = el(EID_HT_OPERATION, &[36, 0x05, 0x40, 0x06, 0, 0]);
        let info = parse(&ies(&[ht, el(EID_VHT_OPERATION, &[1, 42, 0, 0, 0])]));
        assert_eq!(info.ht.map(|h| h.ccfs2), Some(50));
        assert_eq!(info.width_center(Band::G5, 36), Some((160, 50)));
    }

    #[test]
    fn six_ghz_80_plus_80_shows_the_primary_segment() {
        let he = el(
            EID_EXTENSION,
            &[EXT_HE_OPERATION, 0x00, 0x00, 0x02, 0x01, 0xfc, 0xff, 1, 0x03, 7, 71, 6],
        );
        assert_eq!(parse(&he).width_center(Band::G6, 1), Some((80, 7)));
    }

    #[test]
    fn eht_320() {
        let eht = el(EID_EXTENSION, &[EXT_EHT_OPERATION, 0x01, 0, 0, 0, 0, 0x04, 15, 31]);
        let info = parse(&eht);
        assert_eq!(info.generation(), Some(7));
        assert_eq!(info.width_center(Band::G6, 1), Some((320, 31)));
    }

    #[test]
    fn rsn_labels() {
        let rsn = |akms: &[u8]| {
            let mut b = vec![1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4];
            b.extend_from_slice(&(akms.len() as u16).to_le_bytes());
            for a in akms {
                b.extend_from_slice(&[0x00, 0x0f, 0xac, *a]);
            }
            parse(&el(EID_RSN, &b)).security(Some(true))
        };
        assert_eq!(rsn(&[2]).as_deref(), Some("WPA2"));
        assert_eq!(rsn(&[2, 8]).as_deref(), Some("WPA2/WPA3"));
        assert_eq!(rsn(&[8]).as_deref(), Some("WPA3"));
        assert_eq!(rsn(&[1]).as_deref(), Some("Enterprise"));
        assert_eq!(rsn(&[23]).as_deref(), Some("Enterprise"));
        assert_eq!(rsn(&[18]).as_deref(), Some("OWE"));
    }

    #[test]
    fn wpa_wep_open() {
        let wpa = parse(&el(EID_VENDOR, &[0x00, 0x50, 0xf2, 0x01, 1, 0]));
        assert_eq!(wpa.security(Some(true)).as_deref(), Some("WPA"));
        let none = parse(&[]);
        assert_eq!(none.security(Some(true)).as_deref(), Some("WEP"));
        assert_eq!(none.security(Some(false)).as_deref(), Some("Open"));
        assert_eq!(none.security(None), None);
    }

    #[test]
    fn truncated_elements_keep_what_was_read() {
        let mut data = el(EID_SSID, b"Kantor");
        data.extend_from_slice(&[EID_HT_OPERATION, 22, 1]);
        let info = parse(&data);
        assert_eq!(info.ssid.as_deref(), Some("Kantor"));
        assert_eq!(info.ht, None);
    }
}
