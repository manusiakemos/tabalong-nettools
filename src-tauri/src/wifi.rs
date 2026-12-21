//! Platform side of the Wi-Fi Analyzer: the Android scanner plugin, the macOS
//! Location permission and the shortcut to the system settings pages.

use tauri::AppHandle;

#[cfg(target_os = "android")]
pub use android::init;

#[cfg(target_os = "android")]
mod android {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::time::Duration;

    use netkit::wifi::{RawScan, Scanner};
    use netkit::{CancellationToken, Error};
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::{PluginHandle, TauriPlugin};
    use tauri::{Manager, Wry};

    /// The registered Kotlin plugin, kept for `wifi_open_settings`.
    pub struct Plugin(pub PluginHandle<Wry>);

    struct AndroidScanner(PluginHandle<Wry>);

    /// The Kotlin rejection message as is, so the `ERR_*` prefix stays first.
    pub fn message(error: PluginInvokeError) -> String {
        match error {
            PluginInvokeError::InvokeRejected(e) if e.message.is_some() => e.message.unwrap_or_default(),
            e => e.to_string(),
        }
    }

    impl Scanner for AndroidScanner {
        fn scan<'a>(
            &'a self,
            cancel: &'a CancellationToken,
        ) -> Pin<Box<dyn Future<Output = netkit::Result<RawScan>> + Send + 'a>> {
            Box::pin(async move {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(Error::Cancelled),
                    result = self.0.run_mobile_plugin_async::<RawScan>("scan", ()) => {
                        result.map_err(|e| Error::Other(message(e)))
                    }
                }
            })
        }

        // Android allows a foreground app 4 scans in 2 minutes.
        fn min_interval(&self) -> Duration {
            Duration::from_secs(30)
        }
    }

    pub fn init() -> TauriPlugin<Wry> {
        tauri::plugin::Builder::<Wry>::new("wifiscan")
            .setup(|app, api| {
                // A failure only leaves Wi-Fi unsupported; an error here would stop the app.
                match api.register_android_plugin("id.go.tabalongkab.nettools", "WifiScanPlugin") {
                    Ok(handle) => {
                        netkit::wifi::set_scanner(Arc::new(AndroidScanner(handle.clone())));
                        app.manage(Plugin(handle));
                    }
                    Err(e) => eprintln!("Wi-Fi scanner plugin not registered: {e}"),
                }
                Ok(())
            })
            .build()
    }
}

/// Asks for Location access if the user has not decided yet. Without it macOS
/// hides network names and BSSIDs from CoreWLAN.
#[cfg(target_os = "macos")]
pub fn request_location(app: &AppHandle) {
    use std::cell::OnceCell;

    use objc2::rc::Retained;
    use objc2_core_location::{CLAuthorizationStatus, CLLocationManager};

    thread_local! {
        // Releasing the manager dismisses the permission prompt.
        static MANAGER: OnceCell<Retained<CLLocationManager>> = const { OnceCell::new() };
    }

    let _ = app.run_on_main_thread(|| {
        MANAGER.with(|cell| {
            // SAFETY: plain CoreLocation calls on the main thread, which has
            // the run loop the manager needs.
            unsafe {
                let manager = cell.get_or_init(|| CLLocationManager::new());
                if manager.authorizationStatus() == CLAuthorizationStatus::NotDetermined {
                    manager.requestWhenInUseAuthorization();
                }
            }
        });
    });
}

/// Opens the system page where the user can fix what blocks a scan:
/// `location` (Location services) or `app` (this app's permissions).
#[tauri::command]
pub async fn wifi_open_settings(app: AppHandle, page: String) -> Result<(), String> {
    if !matches!(page.as_str(), "location" | "app") {
        return Err(format!("unknown settings page: {page}"));
    }
    open_settings(app, page).await
}

#[cfg(target_os = "android")]
async fn open_settings(app: AppHandle, page: String) -> Result<(), String> {
    use tauri::Manager;

    let plugin = app
        .try_state::<android::Plugin>()
        .ok_or_else(|| "Wi-Fi Analyzer is not available".to_string())?;
    plugin
        .0
        .run_mobile_plugin_async::<()>("openSettings", serde_json::json!({ "page": page }))
        .await
        .map_err(android::message)
}

// Desktop systems keep the app permission on the Location page too.
#[cfg(windows)]
async fn open_settings(_app: AppHandle, _page: String) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-location")
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
async fn open_settings(_app: AppHandle, _page: String) -> Result<(), String> {
    // Waiting for `open` reaps it; a spawned child would stay a zombie.
    tauri::async_runtime::spawn_blocking(|| {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices")
            .status()
    })
    .await
    .map_err(|e| e.to_string())?
    .map(drop)
    .map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "android", target_os = "macos", windows)))]
async fn open_settings(_app: AppHandle, _page: String) -> Result<(), String> {
    Err("not available on this platform".into())
}
