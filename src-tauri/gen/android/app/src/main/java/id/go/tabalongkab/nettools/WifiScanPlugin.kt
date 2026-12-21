package id.go.tabalongkab.nettools

import android.Manifest
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.location.LocationManager
import android.net.Uri
import android.net.wifi.ScanResult
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.core.content.ContextCompat
import androidx.core.location.LocationManagerCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

private const val SCAN_TIMEOUT_MS = 10_000L

@InvokeArg
class OpenSettingsArgs {
  lateinit var page: String
}

@TauriPlugin(
  permissions = [
    Permission(
      strings = [
        Manifest.permission.ACCESS_FINE_LOCATION,
        Manifest.permission.ACCESS_COARSE_LOCATION
      ],
      alias = "location"
    )
  ]
)
class WifiScanPlugin(private val activity: Activity) : Plugin(activity) {
  private val wifiManager: WifiManager
    get() = activity.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager

  @Command
  fun scan(invoke: Invoke) {
    if (hasFineLocation()) {
      startScan(invoke)
    } else {
      requestPermissionForAlias("location", invoke, "afterPermission")
    }
  }

  @PermissionCallback
  fun afterPermission(invoke: Invoke) {
    // Android 12+ lets the user grant only the approximate location, which is not enough.
    if (hasFineLocation()) {
      startScan(invoke)
    } else {
      invoke.reject("location-permission: Wi-Fi scan results need the precise Location permission")
    }
  }

  @Command
  fun openSettings(invoke: Invoke) {
    val args = invoke.parseArgs(OpenSettingsArgs::class.java)
    val intent = if (args.page == "app") {
      Intent(
        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
        Uri.fromParts("package", activity.packageName, null)
      )
    } else {
      Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS)
    }
    try {
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Could not open the system settings: ${e.message}")
    }
  }

  private fun hasFineLocation(): Boolean =
    ContextCompat.checkSelfPermission(activity, Manifest.permission.ACCESS_FINE_LOCATION) ==
      PackageManager.PERMISSION_GRANTED

  @Suppress("DEPRECATION")
  private fun startScan(invoke: Invoke) {
    val locationManager = activity.getSystemService(Context.LOCATION_SERVICE) as LocationManager
    if (!LocationManagerCompat.isLocationEnabled(locationManager)) {
      invoke.reject("location-off: Turn on Location to list Wi-Fi networks")
      return
    }
    val wifi = wifiManager
    if (!wifi.isWifiEnabled && !wifi.isScanAlwaysAvailable) {
      invoke.reject("wifi-off: Wi-Fi is turned off")
      return
    }

    val context = activity.applicationContext
    val handler = Handler(Looper.getMainLooper())
    var done = false
    var receiver: BroadcastReceiver? = null
    var timeout: Runnable? = null

    // The broadcast, the timeout and a refused scan all end here; only the first counts.
    fun finish(stale: Boolean) {
      handler.post {
        if (done) return@post
        done = true
        timeout?.let { handler.removeCallbacks(it) }
        receiver?.let { context.unregisterReceiver(it) }
        try {
          invoke.resolve(payload(stale))
        } catch (e: SecurityException) {
          invoke.reject("location-permission: ${e.message}")
        } catch (e: Exception) {
          invoke.reject("Wi-Fi scan failed: ${e.message}")
        }
      }
    }

    try {
      val scanReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
          finish(!intent.getBooleanExtra(WifiManager.EXTRA_RESULTS_UPDATED, false))
        }
      }
      ContextCompat.registerReceiver(
        context,
        scanReceiver,
        IntentFilter(WifiManager.SCAN_RESULTS_AVAILABLE_ACTION),
        ContextCompat.RECEIVER_NOT_EXPORTED
      )
      receiver = scanReceiver
      // False means the system throttled the request; the cached results are all there is.
      if (wifi.startScan()) {
        val onTimeout = Runnable { finish(true) }
        timeout = onTimeout
        handler.postDelayed(onTimeout, SCAN_TIMEOUT_MS)
      } else {
        finish(true)
      }
    } catch (e: Exception) {
      receiver?.let { context.unregisterReceiver(it) }
      done = true
      invoke.reject("Wi-Fi scan failed: ${e.message}")
    }
  }

  private fun payload(stale: Boolean): JSObject {
    val networks = JSArray()
    for (result in wifiManager.scanResults) {
      networks.put(network(result))
    }
    val out = JSObject()
    out.put("networks", networks)
    currentLink()?.let { out.put("current", it) }
    out.put("stale", stale)
    return out
  }

  @Suppress("DEPRECATION")
  private fun network(result: ScanResult): JSObject {
    val width = when (result.channelWidth) {
      ScanResult.CHANNEL_WIDTH_40MHZ -> 40
      ScanResult.CHANNEL_WIDTH_80MHZ -> 80
      ScanResult.CHANNEL_WIDTH_160MHZ -> 160
      // 80+80 MHz: each segment is 80 MHz wide.
      ScanResult.CHANNEL_WIDTH_80MHZ_PLUS_MHZ -> 80
      // CHANNEL_WIDTH_320MHZ (API 33).
      5 -> 320
      else -> 20
    }
    val out = JSObject()
    val ssid: String? = result.SSID?.takeIf { it.isNotEmpty() }
    out.put("ssid", ssid)
    val bssid: String? = result.BSSID
    out.put("bssid", bssid)
    out.put("rssiDbm", result.level)
    out.put("primaryMhz", result.frequency)
    out.put("widthMhz", width)
    if (width > 20 && result.centerFreq0 > 0) {
      out.put("centerMhz", result.centerFreq0)
    }
    out.put("security", security(result.capabilities.orEmpty()))
    generation(result)?.let { out.put("generation", it) }
    return out
  }

  private fun security(capabilities: String): String = when {
    "EAP" in capabilities -> "Enterprise"
    "SAE" in capabilities && "PSK" in capabilities -> "WPA2/WPA3"
    "SAE" in capabilities -> "WPA3"
    "OWE" in capabilities -> "OWE"
    "RSN" in capabilities || "WPA2" in capabilities -> "WPA2"
    "WPA" in capabilities -> "WPA"
    "WEP" in capabilities -> "WEP"
    else -> "Open"
  }

  private fun generation(result: ScanResult): Int? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return null
    // ScanResult.WIFI_STANDARD_11N, 11AC, 11AX and 11BE.
    return when (result.wifiStandard) {
      4 -> 4
      5 -> 5
      6 -> 6
      8 -> 7
      else -> null
    }
  }

  /** The connected access point, or null when this device is not on Wi-Fi. */
  @Suppress("DEPRECATION")
  private fun currentLink(): JSObject? {
    val info = wifiManager.connectionInfo ?: return null
    // Android reports placeholder addresses when there is no link or it hides it.
    val bssid: String? = info.bssid?.takeIf { it != "02:00:00:00:00:00" && it != "00:00:00:00:00:00" }
    if (info.networkId == -1 && bssid == null) return null
    val ssid: String? = info.ssid
      ?.takeIf { it != "<unknown ssid>" }
      ?.removeSurrounding("\"")
      ?.takeIf { it.isNotEmpty() }
    val out = JSObject()
    out.put("bssid", bssid)
    out.put("ssid", ssid)
    if (info.frequency > 0) {
      out.put("primaryMhz", info.frequency)
    }
    out.put("rssiDbm", info.rssi)
    return out
  }
}
