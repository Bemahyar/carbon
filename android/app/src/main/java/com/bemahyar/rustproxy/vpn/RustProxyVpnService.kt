package com.bemahyar.rustproxy.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import com.bemahyar.rustproxy.ConfigParser
import com.bemahyar.rustproxy.MainActivity
import com.bemahyar.rustproxy.R
import hev.htproxy.TProxyService
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.net.Inet4Address
import java.util.Collections

class RustProxyVpnService : VpnService() {

    companion object {
        const val ACTION_START = "com.bemahyar.rustproxy.START"
        const val ACTION_STOP = "com.bemahyar.rustproxy.STOP"
        const val ACTION_QUERY = "com.bemahyar.rustproxy.QUERY"
        const val ACTION_STATE = "com.bemahyar.rustproxy.STATE"

        const val EXTRA_URI = "uri"
        const val EXTRA_NAME = "name"
        const val EXTRA_BYPASS_IRAN = "bypass_iran"
        const val EXTRA_RUNNING = "running"
        const val EXTRA_STATUS = "status"
        const val EXTRA_LOGS = "logs"

        private const val CHANNEL_ID = "rustproxy_vpn_ch"
        private const val NOTIF_ID = 1001
        private const val LOCAL_PORT = 10808
    }

    private var vpnInterface: ParcelFileDescriptor? = null
    private var coreProcess: Process? = null
    private var isRunning = false
    private var activeName = ""
    private var lastStatus = "Disconnected"
    private val logLines = Collections.synchronizedList(mutableListOf<String>())

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_START -> {
                val uri = intent.getStringExtra(EXTRA_URI) ?: ""
                val name = intent.getStringExtra(EXTRA_NAME) ?: "Node"
                val bypassIran = intent.getBooleanExtra(EXTRA_BYPASS_IRAN, true)
                startTunnel(uri, name, bypassIran)
            }
            ACTION_STOP -> {
                stopTunnel("Disconnected")
            }
            ACTION_QUERY -> {
                broadcastState()
            }
        }
        return START_NOT_STICKY
    }

    private fun startTunnel(uri: String, name: String, bypassIran: Boolean) {
        stopTunnelInternal()
        logLines.clear()
        activeName = name
        startAsForeground("Connecting to $name...")

        try {
            val directDns = detectSystemDns()
            val configJson = ConfigParser.buildSingBoxConfig(uri, LOCAL_PORT, bypassIran, directDns)
            val sbConfigFile = File(filesDir, "singbox.json")
            sbConfigFile.writeText(configJson)

            val binPath = File(applicationInfo.nativeLibraryDir, "libsingbox.so")
            if (!binPath.exists()) {
                throw IllegalStateException("libsingbox.so not found")
            }

            val pb = ProcessBuilder(binPath.absolutePath, "run", "-c", sbConfigFile.absolutePath)
            pb.directory(filesDir)
            pb.redirectErrorStream(true)
            // Strict RAM caps for old phones & battery longevity
            pb.environment()["GOGC"] = "20"
            pb.environment()["GOMEMLIMIT"] = "24MiB"

            val proc = pb.start()
            coreProcess = proc
            appendLog("Core started (DNS: $directDns)")

            Thread {
                try {
                    BufferedReader(InputStreamReader(proc.inputStream)).use { reader ->
                        var line: String?
                        while (reader.readLine().also { line = it } != null) {
                            appendLog(stripAnsi(line!!))
                        }
                    }
                } catch (_: Exception) {
                }
                if (isRunning && coreProcess === proc) {
                    stopTunnel("Core exited — check Logs")
                }
            }.apply {
                isDaemon = true
                start()
            }

            val builder = Builder()
                .setSession("RustProxy")
                .setMtu(8500)
                .addAddress("10.10.10.1", 30)
                .addRoute("0.0.0.0", 0)
                .addDnsServer("1.1.1.1")

            try {
                builder.addDisallowedApplication(packageName)
            } catch (_: Exception) {
            }

            val pfd = builder.establish()
                ?: throw IllegalStateException("VPN permission not granted")
            vpnInterface = pfd

            val tproxyConf = File(filesDir, "tproxy.yml")
            tproxyConf.writeText(
                """
                tunnel:
                  mtu: 8500
                  ipv4: 10.10.10.1
                socks5:
                  port: $LOCAL_PORT
                  address: 127.0.0.1
                  udp: 'udp'
                misc:
                  task-stack-size: 20480
                  connect-timeout: 5000
                  read-write-timeout: 60000
                  log-level: error
                """.trimIndent()
            )

            TProxyService.TProxyStartService(tproxyConf.absolutePath, pfd.fd)
            isRunning = true
            lastStatus = "Connected: $name"
            startAsForeground("Connected: $name")
            broadcastState()
        } catch (e: Exception) {
            appendLog("ERROR: ${e.message}")
            stopTunnel("Error: ${e.message}")
        }
    }

    private fun stopTunnelInternal() {
        isRunning = false
        try {
            TProxyService.TProxyStopService()
        } catch (_: Exception) {
        }
        try {
            vpnInterface?.close()
        } catch (_: Exception) {
        }
        vpnInterface = null

        try {
            coreProcess?.destroy()
        } catch (_: Exception) {
        }
        coreProcess = null
    }

    private fun stopTunnel(reason: String) {
        stopTunnelInternal()
        lastStatus = reason
        broadcastState()
        if (Build.VERSION.SDK_INT >= 24) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        stopSelf()
    }

    override fun onRevoke() {
        stopTunnel("VPN revoked")
        super.onRevoke()
    }

    override fun onDestroy() {
        stopTunnelInternal()
        super.onDestroy()
    }

    private fun detectSystemDns(): String {
        try {
            if (Build.VERSION.SDK_INT >= 23) {
                val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
                val lp = cm.getLinkProperties(cm.activeNetwork)
                val dns = lp?.dnsServers?.firstOrNull { it is Inet4Address }?.hostAddress
                if (!dns.isNullOrBlank() && !dns.startsWith("10.10.10.")) {
                    return dns
                }
            }
        } catch (_: Exception) {
        }
        return "8.8.8.8"
    }

    private fun appendLog(line: String) {
        synchronized(logLines) {
            logLines.add(line)
            if (logLines.size > 60) {
                logLines.removeAt(0)
            }
        }
    }

    private fun stripAnsi(s: String): String {
        return s.replace(Regex("\u001B\\[[;\\d]*[A-Za-z]"), "")
    }

    private fun broadcastState() {
        val logsCopy = synchronized(logLines) { logLines.joinToString("\n") }
        val intent = Intent(ACTION_STATE).apply {
            setPackage(packageName)
            putExtra(EXTRA_RUNNING, isRunning)
            putExtra(EXTRA_STATUS, lastStatus)
            putExtra(EXTRA_NAME, activeName)
            putExtra(EXTRA_LOGS, logsCopy)
        }
        sendBroadcast(intent)
    }

    private fun startAsForeground(contentText: String) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= 26) {
            val ch = NotificationChannel(
                CHANNEL_ID,
                "RustProxy VPN",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                setShowBadge(false)
            }
            nm.createNotificationChannel(ch)
        }

        val openIntent = Intent(this, MainActivity::class.java)
        val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= 23) PendingIntent.FLAG_IMMUTABLE else 0
        val pendingOpen = PendingIntent.getActivity(this, 0, openIntent, piFlags)

        val stopIntent = Intent(this, RustProxyVpnService::class.java).apply { action = ACTION_STOP }
        val pendingStop = PendingIntent.getService(this, 1, stopIntent, piFlags)

        val builder = if (Build.VERSION.SDK_INT >= 26) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }

        @Suppress("DEPRECATION")
        val notif = builder
            .setSmallIcon(R.mipmap.ic_launcher)
            .setContentTitle("RustProxy")
            .setContentText(contentText)
            .setContentIntent(pendingOpen)
            .setOngoing(true)
            .addAction(0, "Disconnect", pendingStop)
            .build()

        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIF_ID, notif)
        }
    }
}
