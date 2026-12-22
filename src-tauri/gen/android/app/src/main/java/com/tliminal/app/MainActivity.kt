package com.tliminal.app

import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.Settings
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import org.json.JSONArray
import org.json.JSONObject
import java.net.Inet4Address
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.ArrayDeque

class MainActivity : TauriActivity() {
  private var multicastLock: WifiManager.MulticastLock? = null
  private var webViewRef: WebView? = null
  @Volatile private var pendingDeepLink: String? = null
  private var nsdManager: NsdManager? = null
  private var discoveryListener: NsdManager.DiscoveryListener? = null
  private val resolveQueue = ArrayDeque<NsdServiceInfo>()
  @Volatile private var isResolving = false
  private var autoRequestedLocalNet = false
  private val LOCAL_NETWORK_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"

  private val localNetPermissionLauncher = registerForActivityResult(
    ActivityResultContracts.RequestPermission()
  ) { granted ->
    dispatchJs("window.__TLIMINAL_ON_LOCAL_NET_PERM__ && window.__TLIMINAL_ON_LOCAL_NET_PERM__($granted)")
  }

  private fun hasLocalNetworkPermissionInternal(): Boolean {
    return try {
      // Only enforced on Android versions that define ACCESS_LOCAL_NETWORK (Android 16/17+)
      packageManager.getPermissionInfo(LOCAL_NETWORK_PERMISSION, 0)
      ContextCompat.checkSelfPermission(this, LOCAL_NETWORK_PERMISSION) ==
        PackageManager.PERMISSION_GRANTED
    } catch (_: PackageManager.NameNotFoundException) {
      true
    } catch (_: Exception) {
      true
    }
  }

  private fun requestLocalNetworkPermissionInternal() {
    if (hasLocalNetworkPermissionInternal()) {
      dispatchJs("window.__TLIMINAL_ON_LOCAL_NET_PERM__ && window.__TLIMINAL_ON_LOCAL_NET_PERM__(true)")
      return
    }
    try {
      localNetPermissionLauncher.launch(LOCAL_NETWORK_PERMISSION)
    } catch (_: Exception) {
      openAppSettingsInternal()
    }
  }

  private fun openAppSettingsInternal() {
    try {
      val i = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
        data = Uri.fromParts("package", packageName, null)
      }
      startActivity(i)
    } catch (_: Exception) {}
  }

  private val qrScannerLauncher = registerForActivityResult(ScanContract()) { result ->
    val contents = result.contents?.trim()
    if (!contents.isNullOrEmpty()) {
      dispatchJs("window.__TLIMINAL_ON_QR_RESULT__ && window.__TLIMINAL_ON_QR_RESULT__(${JSONObject.quote(contents)})")
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    captureIntent(intent)
    super.onCreate(savedInstanceState)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    val link = captureIntent(intent)
    if (link != null) {
      dispatchJs("window.__TLIMINAL_ON_DEEP_LINK__ && window.__TLIMINAL_ON_DEEP_LINK__(${JSONObject.quote(link)})")
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webViewRef = webView
    webView.addJavascriptInterface(AndroidBridge(), "TliminalAndroid")
  }

  private fun captureIntent(intent: Intent?): String? {
    val data = intent?.dataString?.trim() ?: return null
    val looksLikePair =
      data.startsWith("tliminal://", ignoreCase = true) ||
        data.startsWith("intent://", ignoreCase = true) ||
        ((data.startsWith("http://", ignoreCase = true) || data.startsWith("https://", ignoreCase = true)) &&
          (data.contains("/pair") || data.contains("host=")))
    if (looksLikePair) {
      pendingDeepLink = data
      return data
    }
    return null
  }

  private fun dispatchJs(script: String) {
    val wv = webViewRef ?: return
    runOnUiThread {
      wv.evaluateJavascript(script, null)
    }
  }

  override fun onResume() {
    super.onResume()
    try {
      val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
      if (multicastLock == null && wifi != null) {
        multicastLock = wifi.createMulticastLock("tliminal-mdns").apply {
          setReferenceCounted(false)
        }
      }
      if (multicastLock?.isHeld == false) {
        multicastLock?.acquire()
      }
    } catch (_: Exception) {
      // UDP & subnet sweep fallbacks still work if MulticastLock is unavailable
    }
    dispatchJs("window.__TLIMINAL_ON_NETWORK_CHANGED__ && window.__TLIMINAL_ON_NETWORK_CHANGED__()")
    if (!autoRequestedLocalNet && !hasLocalNetworkPermissionInternal()) {
      autoRequestedLocalNet = true
      requestLocalNetworkPermissionInternal()
    }
  }

  override fun onPause() {
    stopNsdInternal()
    try {
      if (multicastLock?.isHeld == true) {
        multicastLock?.release()
      }
    } catch (_: Exception) {}
    super.onPause()
  }

  private fun isUsableLanIpv4(addr: Inet4Address): Boolean {
    return !addr.isLoopbackAddress &&
      !addr.isAnyLocalAddress &&
      !addr.isLinkLocalAddress &&
      !addr.isMulticastAddress
  }

  private fun computeBroadcast(addr: Inet4Address, prefixLen: Short): String? {
    val p = prefixLen.toInt()
    if (p !in 1..30) return null
    val raw = addr.address
    val ipInt = ((raw[0].toInt() and 0xff) shl 24) or
      ((raw[1].toInt() and 0xff) shl 16) or
      ((raw[2].toInt() and 0xff) shl 8) or
      (raw[3].toInt() and 0xff)
    val mask = (-1 shl (32 - p))
    val bcast = ipInt or mask.inv()
    return "${(bcast ushr 24) and 0xff}.${(bcast ushr 16) and 0xff}.${(bcast ushr 8) and 0xff}.${bcast and 0xff}"
  }

  private fun readLanInfoJson(): String {
    val wifiIps = mutableListOf<String>()
    val otherIps = mutableListOf<String>()
    val wifiBcasts = mutableListOf<String>()
    val otherBcasts = mutableListOf<String>()

    try {
      val ifaces = NetworkInterface.getNetworkInterfaces()
      while (ifaces != null && ifaces.hasMoreElements()) {
        val ni = ifaces.nextElement()
        if (!ni.isUp || ni.isLoopback) continue
        val name = (ni.name ?: "").lowercase()
        val isWifiLike = name.startsWith("wlan") || name.startsWith("eth") || name.startsWith("ap") || name.startsWith("swlan") || name.startsWith("rndis")
        val isCellular = name.startsWith("rmnet") || name.startsWith("ccmni") || name.startsWith("pdp")
        if (isCellular) continue

        for (ia in ni.interfaceAddresses) {
          val addr = ia.address
          if (addr is Inet4Address && isUsableLanIpv4(addr)) {
            val ip = addr.hostAddress ?: continue
            val bcast = ia.broadcast?.hostAddress ?: computeBroadcast(addr, ia.networkPrefixLength)
            if (isWifiLike) {
              if (!wifiIps.contains(ip)) wifiIps.add(ip)
              if (bcast != null && !wifiBcasts.contains(bcast)) wifiBcasts.add(bcast)
            } else {
              if (!otherIps.contains(ip)) otherIps.add(ip)
              if (bcast != null && !otherBcasts.contains(bcast)) otherBcasts.add(bcast)
            }
          }
        }
      }
    } catch (_: Exception) {}

    val json = JSONObject()
    json.put("ips", JSONArray(wifiIps + otherIps))
    json.put("broadcasts", JSONArray(wifiBcasts + otherBcasts))
    return json.toString()
  }

  private fun drainResolveQueue() {
    if (isResolving) return
    val mgr = nsdManager ?: return
    val next = synchronized(resolveQueue) {
      if (resolveQueue.isEmpty()) return
      resolveQueue.removeFirst()
    }
    isResolving = true
    resolveSingleService(mgr, next)
  }

  @Suppress("DEPRECATION")
  private fun resolveSingleService(mgr: NsdManager, service: NsdServiceInfo) {
    try {
      mgr.resolveService(service, object : NsdManager.ResolveListener {
        override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) {
          isResolving = false
          runOnUiThread { drainResolveQueue() }
        }

        override fun onServiceResolved(resolved: NsdServiceInfo) {
          try {
            val attrs = resolved.attributes
            fun attrStr(key: String): String? {
              val bytes = attrs[key] ?: return null
              return String(bytes, StandardCharsets.UTF_8).takeIf { it.isNotEmpty() }
            }
            val txtIp = attrStr("ip")
            val hostAddr = resolved.host
            val resolvedIp = if (txtIp != null && !txtIp.startsWith("127.") && !txtIp.startsWith("169.254.")) {
              txtIp
            } else if (hostAddr is Inet4Address && isUsableLanIpv4(hostAddr)) {
              hostAddr.hostAddress
            } else {
              null
            }
            if (resolvedIp != null) {
              val port = resolved.port
              val hostId = attrStr("id") ?: "$resolvedIp:$port"
              val hostName = attrStr("name") ?: resolved.serviceName
              val mac = attrStr("mac")
              val bcast = attrStr("bcast")
              val requirePin = attrStr("pin") == "1"

              val obj = JSONObject()
                .put("host_id", hostId)
                .put("host_name", hostName)
                .put("ip", resolvedIp)
                .put("ws_port", port)
                .put("mac_address", mac ?: JSONObject.NULL)
                .put("broadcast_ip", bcast ?: JSONObject.NULL)
                .put("require_pin", requirePin)
                .put("source", "bonjour")
                .put("is_saved", false)

              dispatchJs("window.__TLIMINAL_ON_HOST_FOUND__ && window.__TLIMINAL_ON_HOST_FOUND__(${JSONObject.quote(obj.toString())})")
            }
          } catch (_: Exception) {
          } finally {
            isResolving = false
            runOnUiThread { drainResolveQueue() }
          }
        }
      })
    } catch (_: Exception) {
      isResolving = false
      runOnUiThread { drainResolveQueue() }
    }
  }

  private fun startNsdInternal() {
    stopNsdInternal()
    val mgr = getSystemService(Context.NSD_SERVICE) as? NsdManager ?: return
    nsdManager = mgr

    val listener = object : NsdManager.DiscoveryListener {
      override fun onDiscoveryStarted(regType: String) {}
      override fun onServiceFound(service: NsdServiceInfo) {
        if (!service.serviceType.contains("_tliminal._tcp")) return
        synchronized(resolveQueue) {
          resolveQueue.addLast(service)
        }
        runOnUiThread { drainResolveQueue() }
      }

      override fun onServiceLost(service: NsdServiceInfo) {}
      override fun onDiscoveryStopped(serviceType: String) {}
      override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
        stopNsdInternal()
      }
      override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
    }

    discoveryListener = listener
    try {
      mgr.discoverServices("_tliminal._tcp.", NsdManager.PROTOCOL_DNS_SD, listener)
    } catch (_: Exception) {
      discoveryListener = null
    }
  }

  private fun stopNsdInternal() {
    synchronized(resolveQueue) {
      resolveQueue.clear()
    }
    isResolving = false
    val mgr = nsdManager
    val listener = discoveryListener
    discoveryListener = null
    if (mgr != null && listener != null) {
      try {
        mgr.stopServiceDiscovery(listener)
      } catch (_: Exception) {}
    }
  }

  inner class AndroidBridge {
    @JavascriptInterface
    fun consumePendingDeepLink(): String? {
      val link = pendingDeepLink
      pendingDeepLink = null
      return link
    }

    @JavascriptInterface
    fun getLanInfo(): String = readLanInfoJson()

    @JavascriptInterface
    fun hasLocalNetworkPermission(): Boolean = hasLocalNetworkPermissionInternal()

    @JavascriptInterface
    fun requestLocalNetworkPermission() {
      runOnUiThread { requestLocalNetworkPermissionInternal() }
    }

    @JavascriptInterface
    fun openAppSettings() {
      runOnUiThread { openAppSettingsInternal() }
    }

    @JavascriptInterface
    fun vibrate(durationMs: Int) {
      try {
        val ms = durationMs.coerceIn(1, 80).toLong()
        val vib = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
          val vm = getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
          vm?.defaultVibrator
        } else {
          @Suppress("DEPRECATION")
          getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
          vib?.vibrate(VibrationEffect.createOneShot(ms, VibrationEffect.DEFAULT_AMPLITUDE))
        } else {
          @Suppress("DEPRECATION")
          vib?.vibrate(ms)
        }
      } catch (_: Exception) {}
    }

    @JavascriptInterface
    fun setKeepScreenOn(enabled: Boolean) {
      runOnUiThread {
        try {
          if (enabled) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
          } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
          }
        } catch (_: Exception) {}
      }
    }

    @JavascriptInterface
    fun setLandscape(enabled: Boolean) {
      runOnUiThread {
        try {
          requestedOrientation = if (enabled) {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
          } else {
            ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
          }
        } catch (_: Exception) {}
      }
    }

    @JavascriptInterface
    fun getNetworkDiag(): String {
      val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      var hasWifi = false
      var hasCellular = false
      var hasVpn = false
      var hasEthernet = false
      try {
        cm?.allNetworks?.forEach { net ->
          val caps = cm.getNetworkCapabilities(net) ?: return@forEach
          if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) hasWifi = true
          if (caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)) hasCellular = true
          if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) hasVpn = true
          if (caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)) hasEthernet = true
        }
      } catch (_: Exception) {}
      val lan = JSONObject(readLanInfoJson())
      return JSONObject()
        .put("hasWifi", hasWifi)
        .put("hasCellular", hasCellular)
        .put("hasVpn", hasVpn)
        .put("hasEthernet", hasEthernet)
        .put("ips", lan.optJSONArray("ips") ?: JSONArray())
        .put("broadcasts", lan.optJSONArray("broadcasts") ?: JSONArray())
        .toString()
    }

    @JavascriptInterface
    fun testWifiSocket(host: String, port: Int): String {
      val start = System.currentTimeMillis()
      val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      val wifiNet = try {
        cm?.allNetworks?.firstOrNull { net ->
          cm.getNetworkCapabilities(net)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true
        }
      } catch (_: Exception) {
        null
      }
      var via = "default"
      var socket: Socket? = null
      return try {
        val created = if (wifiNet != null) {
          via = "android-wifi-net"
          wifiNet.socketFactory.createSocket()
        } else {
          Socket()
        }
        socket = created
        created.connect(InetSocketAddress(host.trim(), port), 2500)
        val elapsed = System.currentTimeMillis() - start
        JSONObject()
          .put("ok", true)
          .put("via", via)
          .put("elapsedMs", elapsed)
          .toString()
      } catch (ex: Exception) {
        val elapsed = System.currentTimeMillis() - start
        JSONObject()
          .put("ok", false)
          .put("via", via)
          .put("elapsedMs", elapsed)
          .put("error", "${ex.javaClass.simpleName}: ${ex.message ?: "failed"}")
          .toString()
      } finally {
        try {
          socket?.close()
        } catch (_: Exception) {}
      }
    }

    @JavascriptInterface
    fun getDeviceName(): String {
      val manu = Build.MANUFACTURER?.trim().orEmpty()
      val model = Build.MODEL?.trim().orEmpty()
      if (model.isEmpty()) return "Android Phone"
      return if (model.lowercase().startsWith(manu.lowercase())) {
        model
      } else {
        "$manu $model".replaceFirstChar { it.uppercase() }.trim()
      }
    }

    @JavascriptInterface
    fun startNsdDiscovery() {
      runOnUiThread { startNsdInternal() }
    }

    @JavascriptInterface
    fun stopNsdDiscovery() {
      runOnUiThread { stopNsdInternal() }
    }

    @JavascriptInterface
    fun scanQrCode() {
      runOnUiThread {
        try {
          val options = ScanOptions()
            .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            .setPrompt("Point at the QR code on your Mac")
            .setBeepEnabled(false)
            .setOrientationLocked(false)
            .setBarcodeImageEnabled(false)
          qrScannerLauncher.launch(options)
        } catch (ex: Exception) {
          dispatchJs("window.__TLIMINAL_ON_QR_ERROR__ && window.__TLIMINAL_ON_QR_ERROR__(${JSONObject.quote(ex.message ?: "Scanner unavailable")})")
        }
      }
    }
  }
}
