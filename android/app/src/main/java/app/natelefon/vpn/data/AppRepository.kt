package app.natelefon.vpn.data

import android.content.Context
import android.content.pm.ApplicationInfo
import app.natelefon.vpn.core.RustCore
import app.natelefon.vpn.model.AppSettings
import app.natelefon.vpn.model.BypassMode
import app.natelefon.vpn.model.DnsMode
import app.natelefon.vpn.model.InstalledApp
import app.natelefon.vpn.model.LogEntry
import app.natelefon.vpn.model.LogLevel
import app.natelefon.vpn.model.SourcesConfig
import app.natelefon.vpn.model.SplitTunnelMode
import app.natelefon.vpn.model.VpnNode
import app.natelefon.vpn.model.VpnRuntimeState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.net.InetSocketAddress
import java.net.Socket
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.TimeUnit

class AppRepository private constructor(private val context: Context) {
    private val prefs = context.getSharedPreferences("natelefon_prefs", Context.MODE_PRIVATE)
    private val timeFmt = SimpleDateFormat("HH:mm:ss", Locale.getDefault())

    private val _settings = MutableStateFlow(loadSettings())
    val settings: StateFlow<AppSettings> = _settings.asStateFlow()

    private val _nodes = MutableStateFlow<List<VpnNode>>(emptyList())
    val nodes: StateFlow<List<VpnNode>> = _nodes.asStateFlow()

    private val _sources = MutableStateFlow(SourcesConfig())
    val sources: StateFlow<SourcesConfig> = _sources.asStateFlow()

    private val _logs = MutableStateFlow<List<LogEntry>>(emptyList())
    val logs: StateFlow<List<LogEntry>> = _logs.asStateFlow()

    private val _vpnState = MutableStateFlow(VpnRuntimeState())
    val vpnState: StateFlow<VpnRuntimeState> = _vpnState.asStateFlow()

    val dataDir: File = File(context.filesDir, "core").apply { mkdirs() }

    init {
        ensureDefaultSourcesFile()
        val initRes = RustCore.init(dataDir.absolutePath)
        if (initRes.isSuccess) {
            log(LogLevel.OK, "Rust-ядро v${RustCore.version()} инициализировано")
        } else {
            log(LogLevel.ERROR, "Ошибка Rust-ядра: ${initRes.exceptionOrNull()?.message}")
        }
    }

    private fun ensureDefaultSourcesFile() {
        val target = File(dataDir, "sources.json")
        runCatching {
            val bundledRaw = context.assets.open("sources.json").bufferedReader().use { it.readText() }
            if (!target.exists()) {
                target.writeText(bundledRaw)
                return
            }
            val bundled = RustCore.json.decodeFromString<SourcesConfig>(bundledRaw)
            val existing = runCatching {
                RustCore.json.decodeFromString<SourcesConfig>(target.readText())
            }.getOrNull()
            // Auto-upgrade old schema v1 sources.json while preserving any custom user URLs
            if (existing == null || existing.version < bundled.version) {
                val bundledUrls = bundled.sources.map { it.url }.toSet()
                val customKept = existing?.sources
                    ?.filter { it.url !in bundledUrls && !it.url.contains("OWNER/REPO") }
                    .orEmpty()
                val merged = bundled.copy(sources = bundled.sources + customKept)
                target.writeText(RustCore.json.encodeToString(merged))
            }
        }
    }

    suspend fun hydrate() {
        val cachedNodes = RustCore.getCachedNodes()
        val loadedSources = RustCore.getSources()
        _nodes.value = cachedNodes
        _sources.value = loadedSources
        if (cachedNodes.isNotEmpty()) {
            val alive = cachedNodes.count { it.health?.alive == true }
            log(LogLevel.INFO, "Загружен кэш: ${cachedNodes.size} нод (рабочих: $alive)")
        }
    }

    fun updateVpnState(transform: (VpnRuntimeState) -> VpnRuntimeState) {
        _vpnState.update(transform)
    }

    fun log(level: LogLevel, message: String) {
        val ts = synchronized(timeFmt) { timeFmt.format(Date()) }
        _logs.update { current ->
            (current + LogEntry(ts, level, message)).takeLast(250)
        }
    }

    fun clearLogs() {
        _logs.value = emptyList()
    }

    private fun loadSettings(): AppSettings {
        val bypass = BypassMode.fromId(prefs.getString("bypass_mode", BypassMode.AUTO.id) ?: "auto")
        val dns = DnsMode.entries.firstOrNull { it.id == prefs.getString("dns_mode", DnsMode.DOH_CLOUDFLARE.id) }
            ?: DnsMode.DOH_CLOUDFLARE
        val splitMode = SplitTunnelMode.fromId(prefs.getString("split_mode", SplitTunnelMode.OFF.id) ?: "off")
        val splitPkgs = prefs.getStringSet("split_pkgs", emptySet())?.toSet() ?: emptySet()
        return AppSettings(
            bypassMode = bypass,
            autoReconnect = prefs.getBoolean("auto_reconnect", true),
            dnsMode = dns,
            customDnsUrl = prefs.getString("custom_dns_url", "") ?: "",
            checkConcurrency = prefs.getInt("check_concurrency", 36),
            checkTimeoutMs = prefs.getInt("check_timeout_ms", 2400),
            maxNodes = prefs.getInt("max_nodes", 200),
            splitTunnelMode = splitMode,
            splitTunnelPackages = splitPkgs,
            selectedNodeId = prefs.getString("selected_node_id", "") ?: "",
            customLinksText = prefs.getString("custom_links_text", "") ?: "",
            useFakeIp = prefs.getBoolean("use_fake_ip", false),
            strictSafeMode = prefs.getBoolean("strict_safe_mode", true),
            hideInsecureNodes = prefs.getBoolean("hide_insecure_nodes", false)
        )
    }

    fun updateSettings(transform: (AppSettings) -> AppSettings) {
        val updated = transform(_settings.value)
        _settings.value = updated
        prefs.edit()
            .putString("bypass_mode", updated.bypassMode.id)
            .putBoolean("auto_reconnect", updated.autoReconnect)
            .putString("dns_mode", updated.dnsMode.id)
            .putString("custom_dns_url", updated.customDnsUrl)
            .putInt("check_concurrency", updated.checkConcurrency)
            .putInt("check_timeout_ms", updated.checkTimeoutMs)
            .putInt("max_nodes", updated.maxNodes)
            .putString("split_mode", updated.splitTunnelMode.id)
            .putStringSet("split_pkgs", updated.splitTunnelPackages)
            .putString("selected_node_id", updated.selectedNodeId)
            .putString("custom_links_text", updated.customLinksText)
            .putBoolean("use_fake_ip", updated.useFakeIp)
            .putBoolean("strict_safe_mode", updated.strictSafeMode)
            .putBoolean("hide_insecure_nodes", updated.hideInsecureNodes)
            .apply()
    }

    suspend fun replaceNodes(list: List<VpnNode>) {
        _nodes.value = list
        RustCore.saveNodes(list)
    }

    suspend fun saveSources(config: SourcesConfig) {
        _sources.value = config
        RustCore.saveSources(config)
    }

    suspend fun resetSourcesToBundled() {
        val target = File(dataDir, "sources.json")
        runCatching {
            val bundled = context.assets.open("sources.json").bufferedReader().use { it.readText() }
            target.writeText(bundled)
            val parsed = RustCore.json.decodeFromString<SourcesConfig>(bundled)
            _sources.value = parsed
            log(LogLevel.INFO, "sources.json сброшен к настройкам по умолчанию")
        }.onFailure {
            log(LogLevel.ERROR, "Ошибка сброса sources.json: ${it.message}")
        }
    }

    fun exportSourcesJson(): String = RustCore.json.encodeToString(_sources.value)

    suspend fun loadInstalledApps(): List<InstalledApp> = withContext(Dispatchers.IO) {
        val pm = context.packageManager
        val selfPkg = context.packageName
        pm.getInstalledApplications(0)
            .asSequence()
            .filter { it.packageName != selfPkg }
            .map { info ->
                val isSystem = (info.flags and ApplicationInfo.FLAG_SYSTEM) != 0
                val label = runCatching { pm.getApplicationLabel(info).toString() }
                    .getOrDefault(info.packageName)
                InstalledApp(
                    packageName = info.packageName,
                    label = label,
                    isSystem = isSystem
                )
            }
            .sortedWith(compareBy<InstalledApp> { it.isSystem }.thenBy { it.label.lowercase() })
            .toList()
    }

    fun pickBestNode(preferAntiDpi: Boolean = true): VpnNode? {
        val s = _settings.value
        val list = if (s.hideInsecureNodes) {
            _nodes.value.filterNot { it.allowInsecure && it.reality == null }
        } else _nodes.value
        val selectedId = s.selectedNodeId
        if (selectedId.isNotEmpty()) {
            val chosen = list.firstOrNull { it.id == selectedId && (it.health?.alive != false) }
            if (chosen != null) return chosen
        }
        val e2eVerified = list.filter { it.health?.alive == true && it.health?.tlsMs != null }
        val alive = list.filter { it.health?.alive == true }
        val pool = when {
            e2eVerified.isNotEmpty() -> e2eVerified
            alive.isNotEmpty() -> alive
            else -> list
        }
        if (pool.isEmpty()) return null
        return if (preferAntiDpi) {
            pool.minByOrNull { it.health?.rankScore ?: 9999f }
        } else {
            pool.minByOrNull { it.health?.latencyMs?.takeIf { ms -> ms > 0 } ?: 9999 }
        }
    }

    /**
     * Stage-2 REAL end-to-end verification: runs a temporary sing-box instance with clash_api
     * and tests candidate nodes concurrently against a real HTTPS generate_204 endpoint.
     */
    suspend fun verifyNodesViaSingBox(
        candidates: List<VpnNode>,
        probeUrl: String = "https://www.gstatic.com/generate_204",
        timeoutMs: Int = 4500,
        concurrency: Int = 32,
        preferAntiDpi: Boolean = true
    ): Result<List<VpnNode>> = withContext(Dispatchers.IO) {
        val singBoxBin = File(context.applicationInfo.nativeLibraryDir, "libsingbox.so")
        if (!singBoxBin.exists()) {
            return@withContext Result.failure(IllegalStateException("libsingbox.so не найден"))
        }
        if (!singBoxBin.canExecute()) {
            singBoxBin.setExecutable(true, true)
        }

        val apiPort = 19090
        val socksPort = 19808
        val bundle = RustCore.buildProbeConfig(candidates, apiPort, socksPort).getOrElse {
            return@withContext Result.failure(it)
        }
        if (bundle.tagToId.isEmpty()) {
            return@withContext Result.success(candidates)
        }

        val cfgFile = File(dataDir, "sing-box-probe.json")
        cfgFile.writeText(bundle.config)

        var proc: Process? = null
        try {
            proc = ProcessBuilder(singBoxBin.absolutePath, "run", "-c", cfgFile.absolutePath)
                .directory(dataDir)
                .redirectErrorStream(true)
                .start()

            val sbOut = StringBuilder()
            val readerThread = Thread {
                runCatching {
                    BufferedReader(InputStreamReader(proc.inputStream)).useLines { lines ->
                        lines.forEach { line ->
                            if (sbOut.length < 1500) sbOut.appendLine(line)
                        }
                    }
                }
            }.apply { isDaemon = true; start() }

            val deadline = System.currentTimeMillis() + 5000L
            var ready = false
            while (System.currentTimeMillis() < deadline && proc.isAlive) {
                try {
                    Socket().use { s ->
                        s.connect(InetSocketAddress("127.0.0.1", apiPort), 200)
                        ready = true
                    }
                    break
                } catch (_: Throwable) {
                    Thread.sleep(100)
                }
            }
            if (!ready) {
                readerThread.join(300)
                val details = sbOut.toString().trim().ifEmpty { "процесс завершился до старта API" }
                return@withContext Result.failure(IllegalStateException("sing-box probe: $details"))
            }

            RustCore.probeClashApiDelays(
                apiBase = "http://127.0.0.1:$apiPort",
                nodes = candidates,
                tagToId = bundle.tagToId,
                probeUrl = probeUrl,
                timeoutMs = timeoutMs,
                concurrency = concurrency,
                preferAntiDpi = preferAntiDpi
            )
        } catch (t: Throwable) {
            Result.failure(t)
        } finally {
            proc?.let { p ->
                runCatching { p.destroy() }
                runCatching {
                    p.waitFor(700, TimeUnit.MILLISECONDS)
                    if (p.isAlive) p.destroyForcibly()
                }
            }
        }
    }

    companion object {
        @Volatile
        private var INSTANCE: AppRepository? = null

        fun get(context: Context): AppRepository {
            return INSTANCE ?: synchronized(this) {
                INSTANCE ?: AppRepository(context.applicationContext).also { INSTANCE = it }
            }
        }
    }
}
