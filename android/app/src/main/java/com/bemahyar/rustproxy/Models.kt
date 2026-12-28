package com.bemahyar.rustproxy

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

data class Profile(
    val name: String,
    val uri: String,
    val protocol: String,
    val server: String,
    val port: Int,
    var pingMs: Int = -1,
    val subUrl: String? = null,
    val country: String = "GL"
)

data class SubInfo(
    val url: String,
    val title: String,
    val upload: Long = 0L,
    val download: Long = 0L,
    val total: Long = 0L,
    val expire: Long = 0L
)

enum class ThemeMode { BLACK, DARK, LIGHT }

data class AppState(
    val profiles: MutableList<Profile> = mutableListOf(),
    val subscriptions: MutableList<String> = mutableListOf(),
    val subInfos: MutableList<SubInfo> = mutableListOf(),
    var selectedIndex: Int = -1,
    var bypassIran: Boolean = true,
    var theme: ThemeMode = ThemeMode.BLACK
)

object ConfigStore {
    private const val PREF_NAME = "rustproxy_store"
    private const val KEY_JSON = "state_json"

    fun load(context: Context): AppState {
        val sp = context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
        val raw = sp.getString(KEY_JSON, null) ?: return AppState()
        return try {
            val root = JSONObject(raw)
            val state = AppState(
                selectedIndex = root.optInt("selectedIndex", -1),
                bypassIran = root.optBoolean("bypassIran", true),
                theme = try {
                    ThemeMode.valueOf(root.optString("theme", "BLACK"))
                } catch (_: Exception) {
                    ThemeMode.BLACK
                }
            )
            val pArr = root.optJSONArray("profiles") ?: JSONArray()
            for (i in 0 until pArr.length()) {
                val o = pArr.getJSONObject(i)
                state.profiles.add(
                    Profile(
                        name = o.optString("name", "Node"),
                        uri = o.optString("uri", ""),
                        protocol = o.optString("protocol", ""),
                        server = o.optString("server", ""),
                        port = o.optInt("port", 443),
                        pingMs = o.optInt("pingMs", -1),
                        subUrl = o.optString("subUrl", "").ifEmpty { null },
                        country = o.optString("country", "GL")
                    )
                )
            }
            val sArr = root.optJSONArray("subscriptions") ?: JSONArray()
            for (i in 0 until sArr.length()) {
                state.subscriptions.add(sArr.getString(i))
            }
            val infoArr = root.optJSONArray("subInfos") ?: JSONArray()
            for (i in 0 until infoArr.length()) {
                val o = infoArr.getJSONObject(i)
                state.subInfos.add(
                    SubInfo(
                        url = o.optString("url", ""),
                        title = o.optString("title", "Subscription"),
                        upload = o.optLong("upload", 0L),
                        download = o.optLong("download", 0L),
                        total = o.optLong("total", 0L),
                        expire = o.optLong("expire", 0L)
                    )
                )
            }
            state
        } catch (_: Exception) {
            AppState()
        }
    }

    fun save(context: Context, state: AppState) {
        val root = JSONObject()
        root.put("selectedIndex", state.selectedIndex)
        root.put("bypassIran", state.bypassIran)
        root.put("theme", state.theme.name)

        val pArr = JSONArray()
        for (p in state.profiles) {
            val o = JSONObject()
            o.put("name", p.name)
            o.put("uri", p.uri)
            o.put("protocol", p.protocol)
            o.put("server", p.server)
            o.put("port", p.port)
            o.put("pingMs", p.pingMs)
            o.put("subUrl", p.subUrl ?: "")
            o.put("country", p.country)
            pArr.put(o)
        }
        root.put("profiles", pArr)

        val sArr = JSONArray()
        for (u in state.subscriptions) sArr.put(u)
        root.put("subscriptions", sArr)

        val infoArr = JSONArray()
        for (info in state.subInfos) {
            val o = JSONObject()
            o.put("url", info.url)
            o.put("title", info.title)
            o.put("upload", info.upload)
            o.put("download", info.download)
            o.put("total", info.total)
            o.put("expire", info.expire)
            infoArr.put(o)
        }
        root.put("subInfos", infoArr)

        context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_JSON, root.toString())
            .apply()
    }
}
