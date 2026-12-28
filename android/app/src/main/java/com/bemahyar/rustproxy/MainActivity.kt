package com.bemahyar.rustproxy

import android.Manifest
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import com.bemahyar.rustproxy.vpn.RustProxyVpnService
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.Executors

class MainActivity : Activity() {

    private data class Pal(
        val bgMain: Int,
        val bgSurface: Int,
        val bgInput: Int,
        val bgSelected: Int,
        val border: Int,
        val textMain: Int,
        val textMuted: Int,
        val accent: Int,
        val accentText: Int,
        val green: Int,
        val amber: Int,
        val red: Int
    )

    private fun palFor(mode: ThemeMode): Pal = when (mode) {
        ThemeMode.BLACK -> Pal(
            bgMain = Color.rgb(7, 7, 9),
            bgSurface = Color.rgb(15, 15, 18),
            bgInput = Color.rgb(11, 11, 14),
            bgSelected = Color.rgb(28, 28, 34),
            border = Color.rgb(36, 36, 42),
            textMain = Color.rgb(244, 244, 246),
            textMuted = Color.rgb(138, 138, 148),
            accent = Color.rgb(244, 244, 246),
            accentText = Color.rgb(10, 10, 12),
            green = Color.rgb(22, 185, 129),
            amber = Color.rgb(245, 158, 11),
            red = Color.rgb(239, 68, 68)
        )
        ThemeMode.DARK -> Pal(
            bgMain = Color.rgb(22, 23, 27),
            bgSurface = Color.rgb(30, 32, 38),
            bgInput = Color.rgb(18, 19, 23),
            bgSelected = Color.rgb(44, 47, 56),
            border = Color.rgb(52, 55, 65),
            textMain = Color.rgb(238, 240, 244),
            textMuted = Color.rgb(148, 152, 164),
            accent = Color.rgb(238, 240, 244),
            accentText = Color.rgb(20, 21, 25),
            green = Color.rgb(22, 185, 129),
            amber = Color.rgb(245, 158, 11),
            red = Color.rgb(239, 68, 68)
        )
        ThemeMode.LIGHT -> Pal(
            bgMain = Color.rgb(245, 246, 248),
            bgSurface = Color.rgb(255, 255, 255),
            bgInput = Color.rgb(248, 249, 251),
            bgSelected = Color.rgb(234, 237, 242),
            border = Color.rgb(222, 225, 232),
            textMain = Color.rgb(20, 22, 26),
            textMuted = Color.rgb(112, 118, 128),
            accent = Color.rgb(24, 24, 28),
            accentText = Color.rgb(255, 255, 255),
            green = Color.rgb(16, 158, 110),
            amber = Color.rgb(217, 119, 6),
            red = Color.rgb(220, 38, 38)
        )
    }

    private lateinit var state: AppState
    private var showSettings = false
    private var vpnRunning = false
    private var statusText = "Ready"
    private var coreLogs = ""
    private var isBusy = false
    private var pendingConnectProfile: Profile? = null

    private val mainHandler = Handler(Looper.getMainLooper())
    // Max 4 threads so old CPUs never lag or overheat during ping
    private val pingPool = Executors.newFixedThreadPool(4)
    private val ioPool = Executors.newSingleThreadExecutor()

    private val stateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == RustProxyVpnService.ACTION_STATE) {
                vpnRunning = intent.getBooleanExtra(RustProxyVpnService.EXTRA_RUNNING, false)
                statusText = intent.getStringExtra(RustProxyVpnService.EXTRA_STATUS) ?: statusText
                coreLogs = intent.getStringExtra(RustProxyVpnService.EXTRA_LOGS) ?: coreLogs
                renderUi()
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        state = ConfigStore.load(this)
        if (Build.VERSION.SDK_INT >= 33) {
            if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 101)
            }
        }
        renderUi()
    }

    override fun onStart() {
        super.onStart()
        val filter = IntentFilter(RustProxyVpnService.ACTION_STATE)
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(stateReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @Suppress("UnspecifiedRegisterReceiverFlag")
            registerReceiver(stateReceiver, filter)
        }
        val q = Intent(this, RustProxyVpnService::class.java).apply {
            action = RustProxyVpnService.ACTION_QUERY
        }
        try {
            startService(q)
        } catch (_: Exception) {
        }
    }

    override fun onStop() {
        super.onStop()
        try {
            unregisterReceiver(stateReceiver)
        } catch (_: Exception) {
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == 200 && resultCode == RESULT_OK) {
            pendingConnectProfile?.let { startVpnService(it) }
            pendingConnectProfile = null
        }
    }

    private fun dp(v: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()

    private fun roundBg(fill: Int, strokeColor: Int, radiusDp: Int = 8, strokeDp: Int = 1): GradientDrawable {
        return GradientDrawable().apply {
            setColor(fill)
            cornerRadius = dp(radiusDp).toFloat()
            if (strokeDp > 0) setStroke(dp(strokeDp), strokeColor)
        }
    }

    private fun renderUi() {
        val pal = palFor(state.theme)
        window.statusBarColor = pal.bgSurface
        window.navigationBarColor = pal.bgMain

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(pal.bgMain)
        }

        // Top Bar
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(pal.bgSurface)
            setPadding(dp(16), dp(12), dp(16), dp(12))
        }

        val dot = View(this).apply {
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(if (vpnRunning) pal.green else pal.textMuted)
            }
        }
        topBar.addView(dot, LinearLayout.LayoutParams(dp(9), dp(9)).apply { marginEnd = dp(8) })

        val title = TextView(this).apply {
            text = "RustProxy"
            setTextColor(pal.textMain)
            textSize = 16f
            typeface = Typeface.DEFAULT_BOLD
        }
        topBar.addView(title, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        topBar.addView(navButton("Home", !showSettings, pal) {
            showSettings = false
            renderUi()
        })
        topBar.addView(View(this), LinearLayout.LayoutParams(dp(6), 1))
        topBar.addView(navButton("Settings", showSettings, pal) {
            showSettings = true
            if (vpnRunning) {
                try {
                    startService(Intent(this, RustProxyVpnService::class.java).apply {
                        action = RustProxyVpnService.ACTION_QUERY
                    })
                } catch (_: Exception) {
                }
            }
            renderUi()
        })

        root.addView(topBar, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        root.addView(View(this).apply { setBackgroundColor(pal.border) }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)))

        val scroll = ScrollView(this).apply {
            isFillViewport = true
        }
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(14), dp(14), dp(14), dp(14))
        }

        if (!showSettings) {
            buildHome(body, pal)
        } else {
            buildSettings(body, pal)
        }

        scroll.addView(body, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        root.addView(scroll, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        setContentView(root)
    }

    private fun navButton(label: String, active: Boolean, pal: Pal, onClick: () -> Unit): Button {
        return Button(this).apply {
            text = label
            isAllCaps = false
            textSize = 13f
            setTextColor(if (active) pal.textMain else pal.textMuted)
            background = roundBg(if (active) pal.bgSelected else Color.TRANSPARENT, Color.TRANSPARENT, 6, 0)
            minHeight = 0
            minimumHeight = 0
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(12), dp(6), dp(12), dp(6))
            setOnClickListener { onClick() }
        }
    }

    private fun buildHome(body: LinearLayout, pal: Pal) {
        val selected = state.profiles.getOrNull(state.selectedIndex)

        // 1. Connection Card
        val connCard = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = roundBg(pal.bgSurface, pal.border, 10, 1)
            setPadding(dp(14), dp(14), dp(14), dp(14))
        }

        val infoCol = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val nodeTitle = TextView(this).apply {
            text = if (selected != null) {
                "${ConfigParser.countryToFlagEmoji(selected.country)}  ${selected.name}"
            } else {
                "No server selected"
            }
            setTextColor(pal.textMain)
            textSize = 15f
            typeface = Typeface.DEFAULT_BOLD
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        val nodeMeta = TextView(this).apply {
            text = if (selected != null) {
                val pingPart = if (selected.pingMs >= 0) " • ${selected.pingMs} ms" else ""
                "VPN • ${selected.protocol}$pingPart"
            } else {
                "Paste a link below to get started"
            }
            setTextColor(pal.textMuted)
            textSize = 12f
        }
        infoCol.addView(nodeTitle)
        infoCol.addView(nodeMeta)
        connCard.addView(infoCol, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
            marginEnd = dp(10)
        })

        val connBtn = Button(this).apply {
            text = if (vpnRunning) "Disconnect" else "Connect"
            isAllCaps = false
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(Color.WHITE)
            background = roundBg(if (vpnRunning) pal.red else pal.green, Color.TRANSPARENT, 8, 0)
            minHeight = 0
            minimumHeight = 0
            setPadding(dp(16), dp(10), dp(16), dp(10))
            setOnClickListener {
                if (vpnRunning) {
                    stopVpnService()
                } else if (selected != null) {
                    prepareAndConnect(selected)
                } else {
                    statusText = "Select a server first."
                    renderUi()
                }
            }
        }
        connCard.addView(connBtn)
        body.addView(connCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        // 2. Import Row
        val importRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val importInput = EditText(this).apply {
            hint = "Paste config or subscription link..."
            setHintTextColor(pal.textMuted)
            setTextColor(pal.textMain)
            textSize = 13f
            isSingleLine = true
            background = roundBg(pal.bgInput, pal.border, 8, 1)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        val importBtn = Button(this).apply {
            text = if (isBusy) "..." else "Import"
            isEnabled = !isBusy
            isAllCaps = false
            textSize = 13f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(pal.accentText)
            background = roundBg(pal.accent, Color.TRANSPARENT, 8, 0)
            minHeight = 0
            minimumHeight = 0
            setPadding(dp(14), dp(10), dp(14), dp(10))
            setOnClickListener {
                val txt = importInput.text.toString().trim()
                if (txt.isNotEmpty()) runImport(txt)
            }
        }
        importRow.addView(importInput, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
            marginEnd = dp(8)
        })
        importRow.addView(importBtn)
        body.addView(importRow, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(12)
        })

        // 3. Servers Toolbar
        val listHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val listLabel = TextView(this).apply {
            text = "Servers (${state.profiles.size})"
            setTextColor(pal.textMuted)
            textSize = 12.5f
            typeface = Typeface.DEFAULT_BOLD
        }
        listHeader.addView(listLabel, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))

        if (state.subscriptions.isNotEmpty()) {
            listHeader.addView(smallBtn("Update", pal, !isBusy) { runUpdateSubs() })
            listHeader.addView(View(this), LinearLayout.LayoutParams(dp(6), 1))
        }
        listHeader.addView(smallBtn("Ping", pal, !isBusy && state.profiles.isNotEmpty()) { runPingAll() })

        body.addView(listHeader, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(14)
            bottomMargin = dp(6)
        })

        // 4. Clean Server List
        val listCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = roundBg(pal.bgSurface, pal.border, 10, 1)
            setPadding(dp(6), dp(6), dp(6), dp(6))
        }

        if (state.profiles.isEmpty()) {
            listCard.addView(TextView(this).apply {
                text = "No servers yet."
                setTextColor(pal.textMuted)
                textSize = 13f
                gravity = Gravity.CENTER
                setPadding(dp(12), dp(28), dp(12), dp(28))
            })
        } else {
            for (i in state.profiles.indices) {
                val p = state.profiles[i]
                val isSel = i == state.selectedIndex
                val row = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    background = roundBg(
                        if (isSel) pal.bgSelected else Color.TRANSPARENT,
                        if (isSel) pal.border else Color.TRANSPARENT,
                        7,
                        if (isSel) 1 else 0
                    )
                    setPadding(dp(10), dp(10), dp(8), dp(10))
                    setOnClickListener {
                        state.selectedIndex = i
                        ConfigStore.save(this@MainActivity, state)
                        renderUi()
                    }
                }

                val nameTv = TextView(this).apply {
                    text = "${ConfigParser.countryToFlagEmoji(p.country)}  ${p.name}"
                    setTextColor(pal.textMain)
                    textSize = 13.5f
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }
                row.addView(nameTv, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
                    marginEnd = dp(8)
                })

                if (p.pingMs >= 0) {
                    val pingCol = when {
                        p.pingMs < 200 -> pal.green
                        p.pingMs < 550 -> pal.amber
                        else -> pal.red
                    }
                    row.addView(TextView(this).apply {
                        text = "${p.pingMs} ms"
                        setTextColor(pingCol)
                        textSize = 12f
                        typeface = Typeface.MONOSPACE
                        setPadding(0, 0, dp(8), 0)
                    })
                }

                row.addView(TextView(this).apply {
                    text = "×"
                    setTextColor(pal.textMuted)
                    textSize = 16f
                    setPadding(dp(8), dp(2), dp(6), dp(2))
                    setOnClickListener {
                        state.profiles.removeAt(i)
                        if (state.selectedIndex == i) state.selectedIndex = -1
                        else if (state.selectedIndex > i) state.selectedIndex--
                        ConfigStore.save(this@MainActivity, state)
                        renderUi()
                    }
                })

                listCard.addView(row, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            }
        }
        body.addView(listCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        // 5. Subtle Status Footer
        body.addView(TextView(this).apply {
            text = statusText
            setTextColor(pal.textMuted)
            textSize = 12f
            setPadding(dp(2), dp(10), dp(2), dp(4))
        })
    }

    private fun buildSettings(body: LinearLayout, pal: Pal) {
        // 1. Theme Card
        val themeCard = cardBox(pal)
        themeCard.addView(sectionTitle("Theme", pal))
        val themeRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((mode, lbl) in listOf(ThemeMode.BLACK to "Black", ThemeMode.DARK to "Dark", ThemeMode.LIGHT to "Light")) {
            val active = state.theme == mode
            val b = Button(this).apply {
                text = lbl
                isAllCaps = false
                textSize = 13f
                setTextColor(if (active) pal.accentText else pal.textMain)
                background = roundBg(if (active) pal.accent else pal.bgInput, if (active) pal.accent else pal.border, 7, 1)
                minHeight = 0
                minimumHeight = 0
                setPadding(dp(8), dp(8), dp(8), dp(8))
                setOnClickListener {
                    state.theme = mode
                    ConfigStore.save(this@MainActivity, state)
                    renderUi()
                }
            }
            themeRow.addView(b, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginEnd = if (mode != ThemeMode.LIGHT) dp(6) else 0
            })
        }
        themeCard.addView(themeRow)
        body.addView(themeCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        // 2. Routing Card
        val routeCard = cardBox(pal)
        routeCard.addView(sectionTitle("Routing", pal))
        val bypassCb = CheckBox(this).apply {
            text = "Bypass .ir domains & local network"
            isChecked = state.bypassIran
            setTextColor(pal.textMain)
            textSize = 13f
            setOnCheckedChangeListener { _, checked ->
                state.bypassIran = checked
                ConfigStore.save(this@MainActivity, state)
            }
        }
        routeCard.addView(bypassCb)
        body.addView(routeCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(10)
        })

        // 3. Subscriptions & Tools Card
        val subCard = cardBox(pal)
        val subHdr = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        subHdr.addView(TextView(this).apply {
            text = "Subscriptions (${state.subscriptions.size})"
            setTextColor(pal.textMain)
            textSize = 13.5f
            typeface = Typeface.DEFAULT_BOLD
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        subHdr.addView(smallBtn("Sort Ping", pal, true) {
            state.profiles.sortBy { if (it.pingMs < 0) Int.MAX_VALUE else it.pingMs }
            if (state.profiles.isNotEmpty()) state.selectedIndex = 0
            ConfigStore.save(this, state)
            statusText = "Sorted by ping."
            renderUi()
        })
        subHdr.addView(View(this), LinearLayout.LayoutParams(dp(6), 1))
        subHdr.addView(smallBtn("Clear All", pal, true) {
            stopVpnService()
            state.profiles.clear()
            state.selectedIndex = -1
            ConfigStore.save(this, state)
            renderUi()
        })
        subCard.addView(subHdr)

        if (state.subscriptions.isEmpty()) {
            subCard.addView(TextView(this).apply {
                text = "No subscriptions saved."
                setTextColor(pal.textMuted)
                textSize = 12.5f
                setPadding(0, dp(8), 0, 0)
            })
        } else {
            for (url in state.subscriptions.toList()) {
                val info = state.subInfos.find { it.url == url }
                val row = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(0, dp(10), 0, 0)
                }
                val col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
                col.addView(TextView(this).apply {
                    text = info?.title ?: "Subscription"
                    setTextColor(pal.textMain)
                    textSize = 13f
                })
                if (info != null && info.total > 0) {
                    val used = info.upload + info.download
                    val expTxt = formatExpire(info.expire)
                    val extra = if (expTxt != null) " • $expTxt" else ""
                    col.addView(TextView(this).apply {
                        text = "${formatBytes(used)} / ${formatBytes(info.total)}$extra"
                        setTextColor(pal.textMuted)
                        textSize = 11.5f
                    })
                }
                row.addView(col, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
                row.addView(TextView(this).apply {
                    text = "Remove"
                    setTextColor(pal.red)
                    textSize = 12f
                    setPadding(dp(8), dp(4), dp(4), dp(4))
                    setOnClickListener {
                        state.subscriptions.remove(url)
                        state.subInfos.removeAll { it.url == url }
                        state.profiles.removeAll { it.subUrl == url }
                        state.selectedIndex = if (state.profiles.isEmpty()) -1 else 0
                        ConfigStore.save(this@MainActivity, state)
                        renderUi()
                    }
                })
                subCard.addView(row)
            }
        }
        body.addView(subCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(10)
        })

        // 4. Core Logs Card
        val logCard = cardBox(pal)
        val logHdr = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        logHdr.addView(TextView(this).apply {
            text = "Core Logs"
            setTextColor(pal.textMain)
            textSize = 13.5f
            typeface = Typeface.DEFAULT_BOLD
        }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        logHdr.addView(smallBtn("Copy", pal, coreLogs.isNotEmpty()) {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("RustProxy Logs", coreLogs))
            statusText = "Logs copied."
            renderUi()
        })
        logCard.addView(logHdr)

        logCard.addView(TextView(this).apply {
            text = coreLogs.ifBlank { "No logs yet." }
            setTextColor(pal.textMuted)
            textSize = 11f
            typeface = Typeface.MONOSPACE
            background = roundBg(pal.bgInput, pal.border, 6, 1)
            setPadding(dp(10), dp(10), dp(10), dp(10))
        }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(8)
        })
        body.addView(logCard, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            topMargin = dp(10)
        })
    }

    private fun cardBox(pal: Pal): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = roundBg(pal.bgSurface, pal.border, 10, 1)
        setPadding(dp(14), dp(12), dp(14), dp(12))
    }

    private fun sectionTitle(txt: String, pal: Pal): TextView = TextView(this).apply {
        text = txt
        setTextColor(pal.textMain)
        textSize = 13.5f
        typeface = Typeface.DEFAULT_BOLD
        setPadding(0, 0, 0, dp(8))
    }

    private fun smallBtn(label: String, pal: Pal, enabled: Boolean, onClick: () -> Unit): Button {
        return Button(this).apply {
            text = label
            isEnabled = enabled
            isAllCaps = false
            textSize = 12f
            setTextColor(if (enabled) pal.textMain else pal.textMuted)
            background = roundBg(pal.bgSurface, pal.border, 6, 1)
            minHeight = 0
            minimumHeight = 0
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(10), dp(5), dp(10), dp(5))
            setOnClickListener { onClick() }
        }
    }

    private fun prepareAndConnect(profile: Profile) {
        val prep = VpnService.prepare(this)
        if (prep != null) {
            pendingConnectProfile = profile
            @Suppress("DEPRECATION")
            startActivityForResult(prep, 200)
        } else {
            startVpnService(profile)
        }
    }

    private fun startVpnService(profile: Profile) {
        val intent = Intent(this, RustProxyVpnService::class.java).apply {
            action = RustProxyVpnService.ACTION_START
            putExtra(RustProxyVpnService.EXTRA_URI, profile.uri)
            putExtra(RustProxyVpnService.EXTRA_NAME, profile.name)
            putExtra(RustProxyVpnService.EXTRA_BYPASS_IRAN, state.bypassIran)
        }
        if (Build.VERSION.SDK_INT >= 26) {
            startForegroundService(intent)
        } else {
            startService(intent)
        }
    }

    private fun stopVpnService() {
        val intent = Intent(this, RustProxyVpnService::class.java).apply {
            action = RustProxyVpnService.ACTION_STOP
        }
        try {
            startService(intent)
        } catch (_: Exception) {
        }
    }

    private fun runImport(input: String) {
        isBusy = true
        statusText = "Importing..."
        renderUi()
        ioPool.execute {
            try {
                val (profiles, subInfo) = ConfigParser.importInput(input)
                mainHandler.post {
                    if (subInfo != null) {
                        state.profiles.removeAll { it.subUrl == subInfo.url }
                        if (!state.subscriptions.contains(subInfo.url)) {
                            state.subscriptions.add(subInfo.url)
                        }
                        state.subInfos.removeAll { it.url == subInfo.url }
                        state.subInfos.add(subInfo)
                    }
                    state.profiles.addAll(profiles)
                    if (state.selectedIndex < 0 && state.profiles.isNotEmpty()) {
                        state.selectedIndex = 0
                    }
                    ConfigStore.save(this, state)
                    statusText = "Imported ${profiles.size} server(s)."
                    isBusy = false
                    renderUi()
                }
            } catch (e: Exception) {
                mainHandler.post {
                    statusText = e.message ?: "Import failed"
                    isBusy = false
                    renderUi()
                }
            }
        }
    }

    private fun runUpdateSubs() {
        val urls = state.subscriptions.toList()
        if (urls.isEmpty()) return
        isBusy = true
        statusText = "Updating subscriptions..."
        renderUi()
        ioPool.execute {
            val updatedProfiles = mutableListOf<Profile>()
            val updatedInfos = mutableListOf<SubInfo>()
            var okCount = 0
            for (u in urls) {
                try {
                    val (pList, info) = ConfigParser.importInput(u)
                    updatedProfiles.addAll(pList)
                    if (info != null) updatedInfos.add(info)
                    okCount++
                } catch (_: Exception) {
                }
            }
            mainHandler.post {
                if (okCount > 0) {
                    state.profiles.removeAll { it.subUrl != null }
                    state.profiles.addAll(updatedProfiles)
                    state.subInfos.clear()
                    state.subInfos.addAll(updatedInfos)
                    if (state.profiles.isNotEmpty()) state.selectedIndex = 0
                    ConfigStore.save(this, state)
                    statusText = "Updated $okCount sub(s) • ${state.profiles.size} servers"
                } else {
                    statusText = "Failed to update subscriptions."
                }
                isBusy = false
                renderUi()
            }
        }
    }

    private fun runPingAll() {
        val snapshot = state.profiles.toList()
        if (snapshot.isEmpty()) return
        isBusy = true
        statusText = "Testing ping..."
        renderUi()
        val remaining = java.util.concurrent.atomic.AtomicInteger(snapshot.size)
        for (i in snapshot.indices) {
            val p = snapshot[i]
            pingPool.execute {
                val ms = tcpPing(p.server, p.port)
                mainHandler.post {
                    if (i < state.profiles.size && state.profiles[i].uri == p.uri) {
                        state.profiles[i].pingMs = ms
                    }
                    if (remaining.decrementAndGet() == 0) {
                        ConfigStore.save(this, state)
                        statusText = "Ping test complete."
                        isBusy = false
                    }
                    renderUi()
                }
            }
        }
    }

    private fun tcpPing(host: String, port: Int): Int {
        return try {
            val start = System.currentTimeMillis()
            Socket().use { s ->
                s.connect(InetSocketAddress(host, port), 2000)
            }
            (System.currentTimeMillis() - start).toInt()
        } catch (_: Exception) {
            -1
        }
    }

    private fun formatBytes(bytes: Long): String {
        val gb = 1024.0 * 1024.0 * 1024.0
        val mb = 1024.0 * 1024.0
        return if (bytes >= gb) String.format("%.2f GB", bytes / gb)
        else String.format("%.1f MB", bytes / mb)
    }

    private fun formatExpire(expire: Long): String? {
        if (expire <= 0L) return null
        val now = System.currentTimeMillis() / 1000L
        if (expire <= now) return "Expired"
        val days = (expire - now) / 86400L
        return if (days == 0L) "< 1d" else "${days}d left"
    }
}
