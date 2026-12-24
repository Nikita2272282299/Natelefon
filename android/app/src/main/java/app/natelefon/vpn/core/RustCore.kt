package app.natelefon.vpn.core

import app.natelefon.vpn.model.FallbackPlan
import app.natelefon.vpn.model.FetchReport
import app.natelefon.vpn.model.ProbeConfigBundle
import app.natelefon.vpn.model.ProxyProbeResult
import app.natelefon.vpn.model.SourcesConfig
import app.natelefon.vpn.model.VpnNode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

object RustCore {
    val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        isLenient = true
    }

    @Volatile
    private var loaded = false

    @Synchronized
    fun ensureLoaded(): Boolean {
        if (loaded) return true
        return try {
            System.loadLibrary("natelefon_core")
            loaded = true
            true
        } catch (t: Throwable) {
            false
        }
    }

    private external fun nativeInit(dataDir: String): String
    private external fun nativeVersion(): String
    private external fun nativeGetCachedNodes(): String
    private external fun nativeSaveNodes(nodesJson: String): String
    private external fun nativeGetSources(): String
    private external fun nativeSaveSources(sourcesJson: String): String
    private external fun nativeFetchAndParse(sourcesJson: String, customInput: String, maxNodes: Int): String
    private external fun nativeCheckNodes(nodesJson: String, concurrency: Int, timeoutMs: Int, preferAntiDpi: Boolean): String
    private external fun nativeParseSingleUri(uri: String): String
    private external fun nativeBuildSingBoxConfig(
        nodeJson: String,
        strategy: String,
        dnsMode: String,
        customDns: String,
        overridePort: Int,
        socksPort: Int,
        httpPort: Int,
        useFakeIp: Boolean,
        strictSafeMode: Boolean
    ): String
    private external fun nativeProbeThroughProxy(proxyUrl: String, targetUrl: String, timeoutMs: Int): String
    private external fun nativePickFallback(
        nodesJson: String,
        currentNodeId: String,
        currentStrategy: String,
        triedKeysJson: String,
        fallbackPortsJson: String,
        reason: String
    ): String
    private external fun nativeBuildProbeConfig(
        nodesJson: String,
        apiPort: Int,
        socksPort: Int
    ): String
    private external fun nativeProbeClashApiDelays(
        apiBase: String,
        nodesJson: String,
        tagMapJson: String,
        probeUrl: String,
        timeoutMs: Int,
        concurrency: Int,
        preferAntiDpi: Boolean
    ): String

    private fun extractError(raw: String): String? {
        return runCatching {
            val obj = json.parseToJsonElement(raw).jsonObject
            obj["error"]?.jsonPrimitive?.content
        }.getOrNull()
    }

    fun init(dataDir: String): Result<String> = runCatching {
        check(ensureLoaded()) { "Не удалось загрузить libnatelefon_core.so" }
        val res = nativeInit(dataDir)
        extractError(res)?.let { error(it) }
        res
    }

    fun version(): String = if (ensureLoaded()) nativeVersion() else "unavailable"

    suspend fun getCachedNodes(): List<VpnNode> = withContext(Dispatchers.IO) {
        if (!ensureLoaded()) return@withContext emptyList()
        runCatching {
            json.decodeFromString<List<VpnNode>>(nativeGetCachedNodes())
        }.getOrDefault(emptyList())
    }

    suspend fun saveNodes(nodes: List<VpnNode>): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val res = nativeSaveNodes(json.encodeToString(nodes))
            val err = extractError(res)
            if (err != null) error(err)
        }
    }

    suspend fun getSources(): SourcesConfig = withContext(Dispatchers.IO) {
        if (!ensureLoaded()) return@withContext SourcesConfig()
        runCatching {
            json.decodeFromString<SourcesConfig>(nativeGetSources())
        }.getOrDefault(SourcesConfig())
    }

    suspend fun saveSources(config: SourcesConfig): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val res = nativeSaveSources(json.encodeToString(config))
            val err = extractError(res)
            if (err != null) error(err)
        }
    }

    suspend fun fetchAndParse(
        sourcesConfig: SourcesConfig,
        customInput: String,
        maxNodes: Int = 200
    ): Result<FetchReport> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val raw = nativeFetchAndParse(json.encodeToString(sourcesConfig), customInput, maxNodes)
            extractError(raw)?.let { error(it) }
            json.decodeFromString<FetchReport>(raw)
        }
    }

    suspend fun checkNodes(
        nodes: List<VpnNode>,
        concurrency: Int,
        timeoutMs: Int,
        preferAntiDpi: Boolean
    ): Result<List<VpnNode>> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val raw = nativeCheckNodes(json.encodeToString(nodes), concurrency, timeoutMs, preferAntiDpi)
            extractError(raw)?.let { error(it) }
            json.decodeFromString<List<VpnNode>>(raw)
        }
    }

    suspend fun parseSingleUri(uri: String): Result<VpnNode> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val raw = nativeParseSingleUri(uri)
            extractError(raw)?.let { error(it) }
            json.decodeFromString<VpnNode>(raw)
        }
    }

    suspend fun buildSingBoxConfig(
        node: VpnNode,
        strategy: String,
        dnsMode: String,
        customDns: String,
        overridePort: Int = 0,
        socksPort: Int = 10808,
        httpPort: Int = 10809,
        useFakeIp: Boolean = false,
        strictSafeMode: Boolean = true
    ): Result<String> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val raw = nativeBuildSingBoxConfig(
                json.encodeToString(node),
                strategy,
                dnsMode,
                customDns,
                overridePort,
                socksPort,
                httpPort,
                useFakeIp,
                strictSafeMode
            )
            extractError(raw)?.let { error(it) }
            raw
        }
    }

    suspend fun probeThroughProxy(
        proxyUrl: String,
        targetUrl: String,
        timeoutMs: Int = 6000
    ): ProxyProbeResult = withContext(Dispatchers.IO) {
        if (!ensureLoaded()) {
            return@withContext ProxyProbeResult(ok = false, error = "Rust ядро не загружено")
        }
        runCatching {
            val raw = nativeProbeThroughProxy(proxyUrl, targetUrl, timeoutMs)
            json.decodeFromString<ProxyProbeResult>(raw)
        }.getOrElse {
            ProxyProbeResult(ok = false, error = it.message ?: "Ошибка проверки")
        }
    }

    suspend fun pickFallback(
        nodes: List<VpnNode>,
        currentNodeId: String,
        currentStrategy: String,
        triedKeys: Set<String>,
        fallbackPorts: List<Int>,
        reason: String
    ): FallbackPlan = withContext(Dispatchers.IO) {
        if (!ensureLoaded()) {
            return@withContext FallbackPlan(found = false, reasonRu = "Rust ядро не загружено")
        }
        runCatching {
            val raw = nativePickFallback(
                json.encodeToString(nodes),
                currentNodeId,
                currentStrategy,
                json.encodeToString(triedKeys.toList()),
                json.encodeToString(fallbackPorts),
                reason
            )
            json.decodeFromString<FallbackPlan>(raw)
        }.getOrElse {
            FallbackPlan(found = false, reasonRu = it.message ?: "Ошибка выбора резерва")
        }
    }

    suspend fun buildProbeConfig(
        nodes: List<VpnNode>,
        apiPort: Int = 19090,
        socksPort: Int = 19808
    ): Result<ProbeConfigBundle> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val raw = nativeBuildProbeConfig(json.encodeToString(nodes), apiPort, socksPort)
            val err = extractError(raw)
            if (err != null) error(err)
            json.decodeFromString<ProbeConfigBundle>(raw)
        }
    }

    suspend fun probeClashApiDelays(
        apiBase: String,
        nodes: List<VpnNode>,
        tagToId: Map<String, String>,
        probeUrl: String,
        timeoutMs: Int = 4500,
        concurrency: Int = 32,
        preferAntiDpi: Boolean = true
    ): Result<List<VpnNode>> = withContext(Dispatchers.IO) {
        runCatching {
            check(ensureLoaded()) { "Rust ядро не загружено" }
            val raw = nativeProbeClashApiDelays(
                apiBase,
                json.encodeToString(nodes),
                json.encodeToString(tagToId),
                probeUrl,
                timeoutMs,
                concurrency,
                preferAntiDpi
            )
            val err = extractError(raw)
            if (err != null) error(err)
            json.decodeFromString<List<VpnNode>>(raw)
        }
    }
}
