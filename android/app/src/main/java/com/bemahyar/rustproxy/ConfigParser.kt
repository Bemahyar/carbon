package com.bemahyar.rustproxy

import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLDecoder

object ConfigParser {

    fun decodeBase64(input: String): String? {
        val cleaned = input.filter { !it.isWhitespace() }
        val flags = intArrayOf(
            Base64.DEFAULT,
            Base64.NO_WRAP,
            Base64.URL_SAFE or Base64.NO_PADDING,
            Base64.URL_SAFE
        )
        for (f in flags) {
            try {
                val bytes = Base64.decode(cleaned, f)
                val s = String(bytes, Charsets.UTF_8)
                if (s.isNotEmpty()) return s
            } catch (_: Exception) {
            }
        }
        return null
    }

    fun importInput(raw: String): Pair<List<Profile>, SubInfo?> {
        val trimmed = raw.trim()
        if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
            val conn = (URL(trimmed).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 15000
                readTimeout = 15000
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", "v2rayN/6.45")
                setRequestProperty("Accept", "*/*")
            }
            val code = conn.responseCode
            if (code !in 200..299) {
                conn.disconnect()
                throw IllegalStateException("HTTP error $code")
            }
            val userinfoHdr = conn.getHeaderField("subscription-userinfo")
            val titleHdr = conn.getHeaderField("profile-title")
            val body = BufferedReader(InputStreamReader(conn.inputStream, Charsets.UTF_8)).use {
                it.readText()
            }
            conn.disconnect()

            var profiles = extractProfiles(body, trimmed)
            if (profiles.isEmpty()) {
                val decoded = decodeBase64(body)
                if (decoded != null) {
                    profiles = extractProfiles(decoded, trimmed)
                }
            }
            if (profiles.isEmpty()) {
                throw IllegalStateException("No valid configs found in subscription.")
            }

            val title = parseSubTitle(titleHdr, trimmed)
            val info = parseUserInfo(trimmed, title, userinfoHdr)
            return Pair(profiles, info)
        } else {
            var profiles = extractProfiles(trimmed, null)
            if (profiles.isEmpty()) {
                val decoded = decodeBase64(trimmed)
                if (decoded != null) profiles = extractProfiles(decoded, null)
            }
            if (profiles.isEmpty()) {
                throw IllegalStateException("Unsupported or invalid link.")
            }
            return Pair(profiles, null)
        }
    }

    private fun parseSubTitle(hdr: String?, url: String): String {
        if (!hdr.isNullOrBlank()) {
            if (hdr.startsWith("base64:")) {
                val d = decodeBase64(hdr.removePrefix("base64:"))?.trim()
                if (!d.isNullOrEmpty()) return d
            } else {
                return hdr.trim()
            }
        }
        return try {
            URL(url).host.ifEmpty { "Subscription" }
        } catch (_: Exception) {
            "Subscription"
        }
    }

    private fun parseUserInfo(url: String, title: String, hdr: String?): SubInfo {
        var up = 0L
        var down = 0L
        var total = 0L
        var expire = 0L
        if (!hdr.isNullOrBlank()) {
            for (part in hdr.split(";")) {
                val kv = part.trim().split("=", limit = 2)
                if (kv.size == 2) {
                    val v = kv[1].trim().toLongOrNull() ?: 0L
                    when (kv[0].trim().lowercase()) {
                        "upload" -> up = v
                        "download" -> down = v
                        "total" -> total = v
                        "expire" -> expire = v
                    }
                }
            }
        }
        return SubInfo(url, title, up, down, total, expire)
    }

    private fun extractProfiles(text: String, subUrl: String?): List<Profile> {
        val list = mutableListOf<Profile>()
        for (rawLine in text.lineSequence()) {
            val line = rawLine.trim()
            if (line.isEmpty()) continue
            val p = parseSingleProfile(line, subUrl)
            if (p != null) list.add(p)
        }
        return list
    }

    private fun parseSingleProfile(uri: String, subUrl: String?): Profile? {
        return try {
            when {
                uri.startsWith("vless://") -> parseUrlLike(uri, "VLESS", subUrl)
                uri.startsWith("trojan://") -> parseUrlLike(uri, "TROJAN", subUrl)
                uri.startsWith("vmess://") -> parseVmessProfile(uri, subUrl)
                uri.startsWith("ss://") -> parseSsProfile(uri, subUrl)
                else -> null
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun splitHostPort(raw: String): Pair<String, Int>? {
        val clean = raw.trim()
        if (clean.startsWith("[")) {
            val close = clean.indexOf(']')
            if (close < 0) return null
            val host = clean.substring(1, close)
            val rest = clean.substring(close + 1)
            val port = if (rest.startsWith(":")) rest.substring(1).toIntOrNull() ?: 443 else 443
            return Pair(host, port)
        }
        val idx = clean.lastIndexOf(':')
        return if (idx > 0) {
            val host = clean.substring(0, idx)
            val port = clean.substring(idx + 1).toIntOrNull() ?: 443
            Pair(host, port)
        } else {
            Pair(clean, 443)
        }
    }

    private fun parseUrlLike(uri: String, proto: String, subUrl: String?): Profile? {
        val withoutScheme = uri.substringAfter("://")
        val beforeFrag = withoutScheme.substringBefore("#")
        val frag = if (withoutScheme.contains("#")) percentDecode(withoutScheme.substringAfter("#")) else ""
        val authority = beforeFrag.substringBefore("?").substringBefore("/")
        val hostPart = authority.substringAfterLast("@")
        val (server, port) = splitHostPort(hostPart) ?: return null
        val name = frag.trim().ifEmpty { "$server:$port" }
        val country = detectCountry(name)
        return Profile(cleanDisplayName(name), uri, proto, server, port, -1, subUrl, country)
    }

    private fun parseVmessProfile(uri: String, subUrl: String?): Profile? {
        val decoded = decodeBase64(uri.removePrefix("vmess://")) ?: return null
        val j = JSONObject(decoded)
        val server = j.optString("add", "").trim()
        if (server.isEmpty()) return null
        val port = j.optString("port", "443").toIntOrNull() ?: 443
        val ps = j.optString("ps", "").trim().ifEmpty { "$server:$port" }
        val country = detectCountry(ps)
        return Profile(cleanDisplayName(ps), uri, "VMESS", server, port, -1, subUrl, country)
    }

    private fun parseSsParts(uri: String): List<String>? {
        val rest = uri.removePrefix("ss://")
        val mainPart = rest.substringBefore("#")
        val frag = if (rest.contains("#")) percentDecode(rest.substringAfter("#")) else ""
        val noQuery = mainPart.substringBefore("?")
        val creds: String
        val hostPort: String
        if (noQuery.contains("@")) {
            val left = noQuery.substringBeforeLast("@")
            val right = noQuery.substringAfterLast("@")
            creds = if (left.contains(":")) percentDecode(left) else (decodeBase64(left) ?: percentDecode(left))
            hostPort = right
        } else {
            val full = decodeBase64(noQuery) ?: return null
            if (!full.contains("@")) return null
            creds = full.substringBeforeLast("@")
            hostPort = full.substringAfterLast("@")
        }
        val colon = creds.indexOf(':')
        if (colon <= 0) return null
        val method = creds.substring(0, colon)
        val password = creds.substring(colon + 1)
        val (server, port) = splitHostPort(hostPort) ?: return null
        val name = frag.trim().ifEmpty { "$server:$port" }
        return listOf(name, server, port.toString(), method, password)
    }

    private fun parseSsProfile(uri: String, subUrl: String?): Profile? {
        val parts = parseSsParts(uri) ?: return null
        val country = detectCountry(parts[0])
        return Profile(cleanDisplayName(parts[0]), uri, "SS", parts[1], parts[2].toInt(), -1, subUrl, country)
    }

    private fun parseQueryLower(query: String): Map<String, String> {
        val map = mutableMapOf<String, String>()
        if (query.isEmpty()) return map
        for (pair in query.split("&")) {
            if (pair.isEmpty()) continue
            val idx = pair.indexOf('=')
            if (idx > 0) {
                val k = percentDecode(pair.substring(0, idx)).lowercase()
                val rawVal = pair.substring(idx + 1)
                val v = try {
                    URLDecoder.decode(rawVal.replace("+", "%2B"), "UTF-8")
                } catch (_: Exception) {
                    rawVal
                }
                map[k] = v
            }
        }
        return map
    }

    private fun percentDecode(s: String): String {
        return try {
            URLDecoder.decode(s.replace("+", "%20"), "UTF-8")
        } catch (_: Exception) {
            s
        }
    }

    private fun normalizeRealityPbk(raw: String): String {
        return raw.trim()
            .replace(' ', '+')
            .replace('+', '-')
            .replace('/', '_')
            .trimEnd('=')
    }

    fun buildSingBoxConfig(
        uri: String,
        localPort: Int,
        bypassIran: Boolean,
        directDnsIp: String
    ): String {
        val outbound = uriToOutbound(uri)

        val dnsServers = JSONArray()
            .put(JSONObject().apply {
                put("tag", "remote")
                put("address", "https://1.1.1.1/dns-query")
                put("detour", "proxy")
            })
            .put(JSONObject().apply {
                put("tag", "direct-dns")
                put("address", directDnsIp)
                put("detour", "direct")
            })

        val dnsRules = JSONArray().put(JSONObject().apply {
            put("outbound", "any")
            put("server", "direct-dns")
        })

        val inbounds = JSONArray().put(JSONObject().apply {
            put("type", "mixed")
            put("tag", "mixed-in")
            put("listen", "127.0.0.1")
            put("listen_port", localPort)
        })

        val outbounds = JSONArray()
            .put(outbound)
            .put(JSONObject().apply {
                put("type", "direct")
                put("tag", "direct")
            })

        val routeRules = JSONArray()
            .put(JSONObject().put("action", "sniff"))
            .put(JSONObject().put("protocol", "dns").put("action", "hijack-dns"))
            .put(JSONObject().put("ip_is_private", true).put("outbound", "direct"))

        if (bypassIran) {
            routeRules.put(
                JSONObject()
                    .put("domain_suffix", JSONArray().put(".ir"))
                    .put("outbound", "direct")
            )
        }

        val root = JSONObject().apply {
            put("log", JSONObject().put("level", "warn").put("timestamp", false))
            put("dns", JSONObject().apply {
                put("servers", dnsServers)
                put("rules", dnsRules)
                put("final", "remote")
                put("strategy", "prefer_ipv4")
            })
            put("inbounds", inbounds)
            put("outbounds", outbounds)
            put("route", JSONObject().apply {
                put("rules", routeRules)
                put("final", "proxy")
            })
        }
        return root.toString(2)
    }

    private fun uriToOutbound(uri: String): JSONObject {
        val t = uri.trim()
        return when {
            t.startsWith("vless://") -> vlessOutbound(t)
            t.startsWith("trojan://") -> trojanOutbound(t)
            t.startsWith("vmess://") -> vmessOutbound(t)
            t.startsWith("ss://") -> ssOutbound(t)
            else -> throw IllegalArgumentException("Unsupported protocol")
        }
    }

    private fun buildTls(server: String, security: String, params: Map<String, String>): JSONObject? {
        val sec = security.lowercase()
        if (sec != "tls" && sec != "reality") return null

        val sni = params["sni"]?.trim()?.ifEmpty { null }
            ?: params["host"]?.trim()?.ifEmpty { null }
            ?: server
        val fp = params["fp"]?.trim()?.ifEmpty { null } ?: "chrome"

        val tls = JSONObject().apply {
            put("enabled", true)
            put("server_name", sni)
            put("utls", JSONObject().put("enabled", true).put("fingerprint", fp))
        }

        if (sec == "reality") {
            tls.put("reality", JSONObject().apply {
                put("enabled", true)
                put("public_key", normalizeRealityPbk(params["pbk"] ?: ""))
                put("short_id", (params["sid"] ?: "").trim())
            })
        } else {
            val insec = params["allowinsecure"] ?: params["insecure"]
            if (insec == "1" || insec.equals("true", true)) {
                tls.put("insecure", true)
            }
            val alpn = params["alpn"]?.trim()
            if (!alpn.isNullOrEmpty()) {
                val arr = JSONArray()
                alpn.split(",").map { it.trim() }.filter { it.isNotEmpty() }.forEach { arr.put(it) }
                if (arr.length() > 0) tls.put("alpn", arr)
            }
        }
        return tls
    }

    private fun applyTransport(outbound: JSONObject, netType: String, params: Map<String, String>) {
        when (netType.lowercase()) {
            "ws" -> {
                val ws = JSONObject()
                    .put("type", "ws")
                    .put("path", params["path"] ?: "/")
                val host = params["host"]?.trim()
                if (!host.isNullOrEmpty()) {
                    ws.put("headers", JSONObject().put("Host", host))
                }
                outbound.put("transport", ws)
            }
            "grpc" -> {
                outbound.put(
                    "transport",
                    JSONObject()
                        .put("type", "grpc")
                        .put("service_name", params["servicename"] ?: "")
                )
            }
            "httpupgrade" -> {
                val hu = JSONObject()
                    .put("type", "httpupgrade")
                    .put("path", params["path"] ?: "/")
                val host = params["host"]?.trim()
                if (!host.isNullOrEmpty()) hu.put("host", host)
                outbound.put("transport", hu)
            }
            "http", "h2" -> {
                val http = JSONObject()
                    .put("type", "http")
                    .put("path", params["path"] ?: "/")
                val host = params["host"]?.trim()
                if (!host.isNullOrEmpty()) {
                    val arr = JSONArray()
                    host.split(",").map { it.trim() }.filter { it.isNotEmpty() }.forEach { arr.put(it) }
                    http.put("host", arr)
                }
                outbound.put("transport", http)
            }
        }
    }

    private fun vlessOutbound(uri: String): JSONObject {
        val noScheme = uri.removePrefix("vless://").substringBefore("#")
        val authority = noScheme.substringBefore("?").substringBefore("/")
        val query = if (noScheme.contains("?")) noScheme.substringAfter("?") else ""
        val uuid = percentDecode(authority.substringBeforeLast("@")).trim()
        val (server, port) = splitHostPort(authority.substringAfterLast("@"))
            ?: throw IllegalArgumentException("Invalid VLESS host")
        val params = parseQueryLower(query)

        val out = JSONObject().apply {
            put("type", "vless")
            put("tag", "proxy")
            put("server", server)
            put("server_port", port)
            put("uuid", uuid)
        }
        val flow = params["flow"]?.trim()
        if (!flow.isNullOrEmpty()) out.put("flow", flow)
        buildTls(server, params["security"] ?: "none", params)?.let { out.put("tls", it) }
        applyTransport(out, params["type"] ?: "tcp", params)
        return out
    }

    private fun trojanOutbound(uri: String): JSONObject {
        val noScheme = uri.removePrefix("trojan://").substringBefore("#")
        val authority = noScheme.substringBefore("?").substringBefore("/")
        val query = if (noScheme.contains("?")) noScheme.substringAfter("?") else ""
        val password = percentDecode(authority.substringBeforeLast("@"))
        val (server, port) = splitHostPort(authority.substringAfterLast("@"))
            ?: throw IllegalArgumentException("Invalid Trojan host")
        val params = parseQueryLower(query)

        val out = JSONObject().apply {
            put("type", "trojan")
            put("tag", "proxy")
            put("server", server)
            put("server_port", port)
            put("password", password)
        }
        buildTls(server, params["security"] ?: "tls", params)?.let { out.put("tls", it) }
        applyTransport(out, params["type"] ?: "tcp", params)
        return out
    }

    private fun vmessOutbound(uri: String): JSONObject {
        val decoded = decodeBase64(uri.removePrefix("vmess://"))
            ?: throw IllegalArgumentException("Invalid VMess Base64")
        val v = JSONObject(decoded)
        val server = v.optString("add", "").trim()
        val port = v.optString("port", "443").toIntOrNull() ?: 443
        val uuid = v.optString("id", "").trim()
        val aid = v.optString("aid", "0").toIntOrNull() ?: 0
        val scy = v.optString("scy", "").ifEmpty { "auto" }
        val net = v.optString("net", "tcp").ifEmpty { "tcp" }
        val headerType = v.optString("type", "")
        val host = v.optString("host", "")
        val path = v.optString("path", "")
        val tlsFlag = v.optString("tls", "")
        val sni = v.optString("sni", "")
        val fp = v.optString("fp", "").ifEmpty { "chrome" }

        val out = JSONObject().apply {
            put("type", "vmess")
            put("tag", "proxy")
            put("server", server)
            put("server_port", port)
            put("uuid", uuid)
            put("security", scy)
            put("alter_id", aid)
        }
        if (tlsFlag.equals("tls", true)) {
            val sName = sni.ifEmpty { host.ifEmpty { server } }
            out.put("tls", JSONObject().apply {
                put("enabled", true)
                put("server_name", sName)
                put("utls", JSONObject().put("enabled", true).put("fingerprint", fp))
            })
        }
        val params = mutableMapOf<String, String>()
        if (host.isNotEmpty()) params["host"] = host
        if (path.isNotEmpty()) {
            params["path"] = path
            params["servicename"] = path
        }
        val actualNet = if (net == "tcp" && headerType == "http") "http" else net
        applyTransport(out, actualNet, params)
        return out
    }

    private fun ssOutbound(uri: String): JSONObject {
        val parts = parseSsParts(uri) ?: throw IllegalArgumentException("Invalid SS URI")
        return JSONObject().apply {
            put("type", "shadowsocks")
            put("tag", "proxy")
            put("server", parts[1])
            put("server_port", parts[2].toInt())
            put("method", parts[3])
            put("password", parts[4])
        }
    }

    fun detectCountry(name: String): String {
        val cps = mutableListOf<Int>()
        var i = 0
        while (i < name.length) {
            val cp = name.codePointAt(i)
            cps.add(cp)
            i += Character.charCount(cp)
        }
        for (j in 0 until cps.size - 1) {
            if (cps[j] in 0x1F1E6..0x1F1FF && cps[j + 1] in 0x1F1E6..0x1F1FF) {
                val c1 = (cps[j] - 0x1F1E6 + 'A'.code).toChar()
                val c2 = (cps[j + 1] - 0x1F1E6 + 'A'.code).toChar()
                return "$c1$c2"
            }
        }
        val lower = name.lowercase()
        val kw = listOf(
            "DE" to listOf("germany", "frankfurt", "berlin", "nuremberg", "falkenstein", "آلمان"),
            "NL" to listOf("netherlands", "holland", "amsterdam", "هلند"),
            "US" to listOf("united states", "america", "usa", "new york", "los angeles", "dallas", "آمریکا"),
            "GB" to listOf("united kingdom", "britain", "england", "london", "انگلیس"),
            "FR" to listOf("france", "paris", "فرانسه"),
            "FI" to listOf("finland", "helsinki", "فنلاند"),
            "TR" to listOf("turkey", "istanbul", "ترکیه"),
            "SE" to listOf("sweden", "stockholm", "سوئد"),
            "CH" to listOf("switzerland", "zurich", "سوئیس"),
            "AE" to listOf("dubai", "uae", "emirates", "امارات", "دبی"),
            "SG" to listOf("singapore", "سنگاپور"),
            "JP" to listOf("japan", "tokyo", "ژاپن"),
            "CA" to listOf("canada", "toronto", "کانادا"),
            "AT" to listOf("austria", "vienna", "اتریش"),
            "PL" to listOf("poland", "warsaw", "لهستان"),
            "IT" to listOf("italy", "milan", "ایتالیا"),
            "ES" to listOf("spain", "madrid", "اسپانیا"),
            "RU" to listOf("russia", "moscow", "روسیه"),
            "IR" to listOf("iran", "tehran", "ایران")
        )
        for ((code, words) in kw) {
            if (words.any { lower.contains(it) }) return code
        }
        val valid = setOf("DE", "NL", "US", "GB", "UK", "FR", "FI", "TR", "SE", "CH", "AE", "SG", "JP", "CA", "AT", "PL", "IT", "ES", "RU", "IR")
        for (tok in name.split(Regex("[^A-Za-z]+"))) {
            if (tok.length == 2) {
                val up = tok.uppercase()
                if (up in valid) return if (up == "UK") "GB" else up
            }
        }
        return "GL"
    }

    fun cleanDisplayName(name: String): String {
        val sb = StringBuilder()
        var i = 0
        while (i < name.length) {
            val cp = name.codePointAt(i)
            if (cp !in 0x1F1E6..0x1F1FF && cp != 0xFE0F) {
                sb.appendCodePoint(cp)
            }
            i += Character.charCount(cp)
        }
        return sb.toString().trim().ifEmpty { name.trim() }
    }

    fun countryToFlagEmoji(code: String): String {
        if (code.length != 2 || code == "GL") return "\uD83C\uDF10"
        val c1 = 0x1F1E6 + (code[0].uppercaseChar().code - 'A'.code)
        val c2 = 0x1F1E6 + (code[1].uppercaseChar().code - 'A'.code)
        return StringBuilder().appendCodePoint(c1).appendCodePoint(c2).toString()
    }
}
