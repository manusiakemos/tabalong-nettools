//! Windows scanner (Native Wifi).
//!
//! `WlanScan` only starts a scan, so a round asks every interface to scan,
//! waits, then reads the BSS list. Each blocking step opens its own handle
//! because raw handles are not `Send`.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::mem::{offset_of, size_of};
use std::ptr::{addr_of, null, null_mut};
use std::time::Duration;

use futures::future::BoxFuture;
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_NOT_READY, ERROR_SERVICE_NOT_ACTIVE, ERROR_SUCCESS, HANDLE,
};
use windows_sys::Win32::NetworkManagement::WiFi::{
    DOT11_SSID, WLAN_BSS_ENTRY, WLAN_BSS_LIST, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO,
    WLAN_INTERFACE_INFO_LIST, WLAN_INTF_OPCODE, WLAN_RADIO_STATE, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory,
    WlanGetNetworkBssList, WlanOpenHandle, WlanQueryInterface, WlanScan, dot11_BSS_type_any, dot11_radio_state_off,
    wlan_interface_state_connected, wlan_intf_opcode_channel_number, wlan_intf_opcode_current_connection,
    wlan_intf_opcode_radio_state,
};
use windows_sys::core::GUID;

use super::{CurrentLink, ERR_LOCATION_OFF, ERR_NO_ADAPTER, ERR_WIFI_OFF, RawBss, RawScan, Scanner, coded_error};
use crate::{Error, Result, util};

/// Drivers must finish a requested scan within this time.
const SCAN_WAIT: Duration = Duration::from_secs(4);
/// Privacy bit of the 802.11 capability field.
const CAP_PRIVACY: u16 = 0x0010;

pub(super) struct NativeWifi;

impl Scanner for NativeWifi {
    fn scan<'a>(&'a self, cancel: &'a CancellationToken) -> BoxFuture<'a, Result<RawScan>> {
        Box::pin(async move {
            blocking(cancel, request_scan).await?;
            if util::sleep_or_cancel(SCAN_WAIT, cancel).await {
                return Err(Error::Cancelled);
            }
            blocking(cancel, read_results).await
        })
    }
}

/// Runs a blocking step; on cancel the thread is left to finish on its own.
async fn blocking<T: Send + 'static>(cancel: &CancellationToken, step: fn() -> Result<T>) -> Result<T> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let task = tokio::task::spawn_blocking(step);
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(Error::Cancelled),
        result = task => result.map_err(|e| Error::Other(format!("Wi-Fi scan failed: {e}")))?,
    }
}

fn win_error(code: u32) -> Error {
    match code {
        ERROR_ACCESS_DENIED => coded_error(
            ERR_LOCATION_OFF,
            "Windows hides Wi-Fi networks until Location services and \"Let desktop apps access your location\" are turned on",
        ),
        ERROR_SERVICE_NOT_ACTIVE => coded_error(ERR_NO_ADAPTER, "The WLAN AutoConfig service is not running"),
        ERROR_NOT_READY => coded_error(ERR_WIFI_OFF, "Wi-Fi is turned off"),
        _ => Error::Other(format!("Wi-Fi scan failed (error {code})")),
    }
}

/// An open WLAN client handle.
struct Client(HANDLE);

impl Client {
    fn open() -> Result<Client> {
        let mut version = 0;
        let mut handle: HANDLE = null_mut();
        // SAFETY: both out-pointers are valid for the duration of the call.
        let code = unsafe { WlanOpenHandle(2, null(), &mut version, &mut handle) };
        if code != ERROR_SUCCESS {
            return Err(win_error(code));
        }
        Ok(Client(handle))
    }

    /// GUIDs of the wireless interfaces; an error when there are none.
    fn interfaces(&self) -> Result<Vec<GUID>> {
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
        // SAFETY: the handle is open and `list` receives a buffer we free below.
        let code = unsafe { WlanEnumInterfaces(self.0, null(), &mut list) };
        if code != ERROR_SUCCESS {
            return Err(win_error(code));
        }
        let list = WlanMemory(list);
        if list.0.is_null() {
            return Err(coded_error(ERR_NO_ADAPTER, "No Wi-Fi adapter was found"));
        }
        // SAFETY: on success the buffer holds `dwNumberOfItems` contiguous
        // entries starting at `InterfaceInfo`; it lives until `list` drops.
        let guids: Vec<GUID> = unsafe {
            let count = (*list.0).dwNumberOfItems as usize;
            let first = addr_of!((*list.0).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
            (0..count).map(|i| (*first.add(i)).InterfaceGuid).collect()
        };
        if guids.is_empty() {
            return Err(coded_error(ERR_NO_ADAPTER, "No Wi-Fi adapter was found"));
        }
        Ok(guids)
    }

    /// Result of `WlanQueryInterface` for an opcode whose data is a `T`.
    fn query<T: Copy>(&self, guid: &GUID, opcode: WLAN_INTF_OPCODE) -> std::result::Result<Option<T>, u32> {
        let mut size = 0u32;
        let mut data: *mut core::ffi::c_void = null_mut();
        // SAFETY: the handle is open, `guid` came from the enumeration and the
        // out-pointers are valid; the returned buffer is freed below.
        let code = unsafe { WlanQueryInterface(self.0, guid, opcode, null(), &mut size, &mut data, null_mut()) };
        if code != ERROR_SUCCESS {
            return Err(code);
        }
        let data = WlanMemory(data.cast::<T>());
        if data.0.is_null() || (size as usize) < size_of::<T>() {
            return Ok(None);
        }
        // SAFETY: the buffer is non-null, holds at least a `T`, and WLAN
        // allocations are suitably aligned.
        Ok(Some(unsafe { data.0.read() }))
    }

    /// True only when the driver says every PHY of the interface is switched off.
    fn radio_off(&self, guid: &GUID) -> bool {
        let Ok(Some(state)) = self.query::<WLAN_RADIO_STATE>(guid, wlan_intf_opcode_radio_state) else {
            return false;
        };
        let phys = &state.PhyRadioState[..(state.dwNumberOfPhys as usize).min(state.PhyRadioState.len())];
        !phys.is_empty()
            && phys.iter().all(|p| {
                p.dot11SoftwareRadioState == dot11_radio_state_off || p.dot11HardwareRadioState == dot11_radio_state_off
            })
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `WlanOpenHandle` and is closed once.
        unsafe { WlanCloseHandle(self.0, null()) };
    }
}

/// A buffer allocated by the WLAN API.
struct WlanMemory<T>(*mut T);

impl<T> Drop for WlanMemory<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer was returned by a WLAN call and is freed once.
            unsafe { WlanFreeMemory(self.0.cast_const().cast()) };
        }
    }
}

fn request_scan() -> Result<()> {
    let client = Client::open()?;
    let guids = client.interfaces()?;
    if guids.iter().all(|g| client.radio_off(g)) {
        return Err(coded_error(ERR_WIFI_OFF, "Wi-Fi is turned off"));
    }
    for guid in &guids {
        // SAFETY: the handle is open and `guid` came from the enumeration; the
        // optional SSID and IE arguments are null.
        let code = unsafe { WlanScan(client.0, guid, null(), null(), null()) };
        // Other failures still leave the cached BSS list to read.
        if code == ERROR_ACCESS_DENIED {
            return Err(win_error(code));
        }
    }
    Ok(())
}

fn read_results() -> Result<RawScan> {
    let client = Client::open()?;
    let guids = client.interfaces()?;
    let mut found: HashMap<[u8; 6], RawBss> = HashMap::new();
    let mut current = None;
    let mut failure = None;
    let mut read_any = false;
    for guid in &guids {
        match read_bss_list(&client, guid, &mut found) {
            Ok(()) => read_any = true,
            Err(ERROR_ACCESS_DENIED) => return Err(win_error(ERROR_ACCESS_DENIED)),
            Err(code) => failure = Some(code),
        }
        match client.query::<WLAN_CONNECTION_ATTRIBUTES>(guid, wlan_intf_opcode_current_connection) {
            Ok(Some(link)) if current.is_none() && link.isState == wlan_interface_state_connected => {
                let assoc = &link.wlanAssociationAttributes;
                // Channel and signal find the link when its BSSID is not in
                // the list (e.g. a Wi-Fi 7 multi-link address).
                let channel = client
                    .query::<u32>(guid, wlan_intf_opcode_channel_number)
                    .ok()
                    .flatten()
                    .filter(|&c| c > 0);
                let quality = assoc.wlanSignalQuality.min(100) as i32;
                current = Some(CurrentLink {
                    bssid: Some(format_mac(&assoc.dot11Bssid)),
                    ssid: ssid_string(&assoc.dot11Ssid),
                    channel,
                    // Windows maps -100..-50 dBm linearly onto 0..100 % quality.
                    rssi_dbm: Some(quality / 2 - 100),
                    rssi_estimated: true,
                    ..Default::default()
                });
            }
            Err(ERROR_ACCESS_DENIED) => return Err(win_error(ERROR_ACCESS_DENIED)),
            // Not connected is reported as an error.
            _ => {}
        }
    }
    if !read_any && let Some(code) = failure {
        return Err(win_error(code));
    }
    Ok(RawScan {
        networks: found.into_values().collect(),
        current,
        stale: false,
        names_hidden: false,
    })
}

/// Adds the BSS list of one interface, keeping the strongest entry per BSSID.
fn read_bss_list(client: &Client, guid: &GUID, found: &mut HashMap<[u8; 6], RawBss>) -> std::result::Result<(), u32> {
    let mut list: *mut WLAN_BSS_LIST = null_mut();
    // SAFETY: the handle is open, `guid` came from the enumeration and `list`
    // receives a buffer freed when `WlanMemory` drops.
    let code = unsafe { WlanGetNetworkBssList(client.0, guid, null(), dot11_BSS_type_any, 0, null(), &mut list) };
    if code != ERROR_SUCCESS {
        return Err(code);
    }
    let list = WlanMemory(list);
    if list.0.is_null() {
        return Ok(());
    }
    // SAFETY: the list header is valid on success.
    let (total, count) = unsafe { ((*list.0).dwTotalSize as usize, (*list.0).dwNumberOfItems as usize) };
    let entries_at = offset_of!(WLAN_BSS_LIST, wlanBssEntries);
    let count = count.min(total.saturating_sub(entries_at) / size_of::<WLAN_BSS_ENTRY>());
    // SAFETY: the pointer is derived from the whole allocation without creating
    // a reference to the one-element array.
    let first = unsafe { addr_of!((*list.0).wlanBssEntries) }.cast::<WLAN_BSS_ENTRY>();
    for i in 0..count {
        // SAFETY: `count` is limited to the entries that fit in `dwTotalSize`.
        let entry_ptr = unsafe { first.add(i) };
        // SAFETY: as above. Fields are copied out one by one without a
        // reference to the whole entry, whose driver-written `bool` field is
        // never read.
        let (ssid, mac, rssi, center_khz, capability, ie_offset, ie_size) = unsafe {
            (
                (&raw const (*entry_ptr).dot11Ssid).read(),
                (&raw const (*entry_ptr).dot11Bssid).read(),
                (&raw const (*entry_ptr).lRssi).read(),
                (&raw const (*entry_ptr).ulChCenterFrequency).read(),
                (&raw const (*entry_ptr).usCapabilityInformation).read(),
                (&raw const (*entry_ptr).ulIeOffset).read() as usize,
                (&raw const (*entry_ptr).ulIeSize).read() as usize,
            )
        };
        let ies = (entries_at + i * size_of::<WLAN_BSS_ENTRY>())
            .checked_add(ie_offset)
            .and_then(|start| start.checked_add(ie_size))
            .filter(|&end| end <= total)
            .map(|_| {
                // SAFETY: the range `ulIeOffset..ulIeOffset + ulIeSize` from the
                // entry was checked to lie inside the list buffer.
                unsafe { std::slice::from_raw_parts(entry_ptr.cast::<u8>().add(ie_offset), ie_size) }.to_vec()
            });
        let bss = RawBss {
            ssid: ssid_string(&ssid),
            bssid: Some(format_mac(&mac)),
            rssi_dbm: rssi,
            primary_mhz: center_khz / 1000,
            ies,
            privacy: Some(capability & CAP_PRIVACY != 0),
            ..Default::default()
        };
        match found.entry(mac) {
            Entry::Vacant(slot) => {
                slot.insert(bss);
            }
            Entry::Occupied(mut slot) if bss.rssi_dbm > slot.get().rssi_dbm => {
                slot.insert(bss);
            }
            Entry::Occupied(_) => {}
        }
    }
    Ok(())
}

fn ssid_string(ssid: &DOT11_SSID) -> Option<String> {
    let bytes = &ssid.ucSSID[..(ssid.uSSIDLength as usize).min(ssid.ucSSID.len())];
    // Hidden networks send an empty or all-zero name.
    bytes
        .iter()
        .any(|&b| b != 0)
        .then(|| String::from_utf8_lossy(bytes).into_owned())
}

fn format_mac(m: &[u8; 6]) -> String {
    format!(
        "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
        m[0], m[1], m[2], m[3], m[4], m[5]
    )
}
