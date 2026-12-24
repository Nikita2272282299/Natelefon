package app.natelefon.vpn.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class RealityParams(
    @SerialName("public_key") val publicKey: String = "",
    @SerialName("short_id") val shortId: String = "",
    @SerialName("spider_x") val spiderX: String = ""
)

@Serializable
data class AmneziaParams(
    val jc: Int? = null,
    val jmin: Int? = null,
    val jmax: Int? = null,
    val s1: Int? = null,
    val s2: Int? = null,
    val h1: Long? = null,
    val h2: Long? = null,
    val h3: Long? = null,
    val h4: Long? = null
)

@Serializable
data class NodeHealth(
    val alive: Boolean = false,
    @SerialName("latency_ms") val latencyMs: Int = 0,
    @SerialName("tcp_ms") val tcpMs: Int? = null,
    @SerialName("tls_ms") val tlsMs: Int? = null,
    @SerialName("jitter_ms") val jitterMs: Int = 0,
    @SerialName("packet_loss_pct") val packetLossPct: Int = 100,
    @SerialName("stability_score") val stabilityScore: Float = 0f,
    @SerialName("rank_score") val rankScore: Float = 99999f,
    @SerialName("last_checked_epoch") val lastCheckedEpoch: Long = 0L,
    val error: String = "",
    @SerialName("dpi_suspected") val dpiSuspected: Boolean = false,
    @SerialName("success_count") val successCount: Int = 0,
    @SerialName("fail_count") val failCount: Int = 0
)

@Serializable
data class VpnNode(
    val id: String = "",
    val name: String = "",
    val protocol: String = "vless",
    val host: String = "",
    val port: Int = 443,
    val credential: String = "",
    val method: String = "",
    val transport: String = "tcp",
    val security: String = "none",
    val sni: String = "",
    val path: String = "",
    @SerialName("host_header") val hostHeader: String = "",
    @SerialName("service_name") val serviceName: String = "",
    val flow: String = "",
    val alpn: List<String> = emptyList(),
    val fingerprint: String = "",
    @SerialName("allow_insecure") val allowInsecure: Boolean = false,
    val reality: RealityParams? = null,
    val obfs: String = "",
    @SerialName("obfs_password") val obfsPassword: String = "",
    val mport: String = "",
    @SerialName("alter_id") val alterId: Int = 0,
    @SerialName("wg_address") val wgAddress: List<String> = emptyList(),
    @SerialName("wg_peer_public_key") val wgPeerPublicKey: String = "",
    @SerialName("wg_preshared_key") val wgPresharedKey: String = "",
    @SerialName("wg_reserved") val wgReserved: List<Int> = emptyList(),
    @SerialName("wg_mtu") val wgMtu: Int? = null,
    val amnezia: AmneziaParams? = null,
    val plugin: String = "",
    @SerialName("plugin_opts") val pluginOpts: String = "",
    @SerialName("raw_uri") val rawUri: String = "",
    @SerialName("source_id") val sourceId: String = "",
    @SerialName("is_custom") val isCustom: Boolean = false,
    val tags: List<String> = emptyList(),
    val health: NodeHealth? = null
) {
    val protocolBadge: String
        get() = when (protocol.lowercase()) {
            "vless" -> "VLESS"
            "vmess" -> "VMess"
            "trojan" -> "Trojan"
            "shadowsocks" -> if (method.startsWith("2022-")) "SS-2022" else "SS"
            "hysteria2" -> "HY2"
            "wireguard" -> if (amnezia != null) "AWG" else "WG"
            else -> protocol.uppercase()
        }
}

@Serializable
data class SourceEntry(
    val id: String = "",
    val name: String = "",
    val url: String = "",
    val enabled: Boolean = true,
    val kind: String = "subscription",
    val note: String = ""
)

@Serializable
data class SourcesConfig(
    val version: Int = 1,
    val sources: List<SourceEntry> = emptyList(),
    @SerialName("probe_urls") val probeUrls: List<String> = listOf(
        "https://cp.cloudflare.com/generate_204",
        "https://www.gstatic.com/generate_204"
    ),
    @SerialName("fallback_ports") val fallbackPorts: List<Int> = listOf(443, 8443, 2053, 2083, 2087, 2096)
)

@Serializable
data class SourceFetchResult(
    @SerialName("source_id") val sourceId: String = "",
    val name: String = "",
    val url: String = "",
    @SerialName("resolved_url") val resolvedUrl: String = "",
    val ok: Boolean = false,
    val found: Int = 0,
    val error: String = ""
)

@Serializable
data class FetchReport(
    @SerialName("total_raw") val totalRaw: Int = 0,
    @SerialName("parsed_ok") val parsedOk: Int = 0,
    val rejected: Int = 0,
    @SerialName("duplicates_removed") val duplicatesRemoved: Int = 0,
    @SerialName("source_results") val sourceResults: List<SourceFetchResult> = emptyList(),
    val nodes: List<VpnNode> = emptyList()
)

@Serializable
data class ProxyProbeResult(
    val ok: Boolean = false,
    @SerialName("latency_ms") val latencyMs: Int = 0,
    @SerialName("status_code") val statusCode: Int = 0,
    @SerialName("tls_ok") val tlsOk: Boolean = false,
    @SerialName("dpi_suspected") val dpiSuspected: Boolean = false,
    val error: String = ""
)

@Serializable
data class FallbackPlan(
    val found: Boolean = false,
    @SerialName("node_id") val nodeId: String = "",
    @SerialName("node_name") val nodeName: String = "",
    val strategy: String = "tls_fragment",
    @SerialName("strategy_label") val strategyLabel: String = "",
    @SerialName("override_port") val overridePort: Int = 0,
    @SerialName("dns_mode") val dnsMode: String = "doh_cloudflare",
    val key: String = "",
    @SerialName("reason_ru") val reasonRu: String = ""
)

@Serializable
data class ProbeConfigBundle(
    val config: String = "",
    @SerialName("tag_to_id") val tagToId: Map<String, String> = emptyMap()
)

enum class SplitTunnelMode(val id: String, val labelRu: String) {
    OFF("off", "Выключено"),
    EXCLUDE("exclude", "Обходить выбранные"),
    INCLUDE("include", "Только выбранные");

    companion object {
        fun fromId(id: String): SplitTunnelMode = entries.firstOrNull { it.id == id } ?: OFF
    }
}

enum class BypassMode(val id: String, val labelRu: String, val strategyKey: String) {
    AUTO("auto", "Авто (обход)", "tls_fragment"),
    STANDARD("standard", "Обычный", "standard"),
    FRAGMENT("tls_fragment", "Фрагментация", "tls_fragment"),
    REALITY_QUIC("reality_or_quic", "Reality / QUIC", "reality_or_quic"),
    MAX("max_bypass", "Макс. обход", "max_bypass");

    companion object {
        fun fromId(id: String): BypassMode = entries.firstOrNull { it.id == id } ?: AUTO
    }
}

enum class DnsMode(val id: String, val labelRu: String) {
    DOH_CLOUDFLARE("doh_cloudflare", "DoH Cloudflare (1.1.1.1)"),
    DOH_QUAD9("doh_quad9", "DoH Quad9 (9.9.9.9)"),
    DOH_GOOGLE("doh_google", "DoH Google (8.8.8.8)"),
    DOT_GOOGLE("dot_google", "DoT Google (:853)"),
    DOT_CLOUDFLARE("dot_cloudflare", "DoT Cloudflare (:853)"),
    SYSTEM("system", "UDP DNS через туннель"),
    CUSTOM("custom", "Свой DoH / DoT")
}

data class AppSettings(
    val bypassMode: BypassMode = BypassMode.AUTO,
    val autoReconnect: Boolean = true,
    val dnsMode: DnsMode = DnsMode.DOH_CLOUDFLARE,
    val customDnsUrl: String = "",
    val checkConcurrency: Int = 64,
    val checkTimeoutMs: Int = 1600,
    val maxNodes: Int = 600,
    val splitTunnelMode: SplitTunnelMode = SplitTunnelMode.OFF,
    val splitTunnelPackages: Set<String> = emptySet(),
    val selectedNodeId: String = "",
    val customLinksText: String = "",
    val useFakeIp: Boolean = false,
    val strictSafeMode: Boolean = true,
    val hideInsecureNodes: Boolean = false
)

enum class VpnStatus {
    DISCONNECTED,
    SCANNING,
    CONNECTING,
    CONNECTED,
    RECONNECTING,
    ERROR
}

data class VpnRuntimeState(
    val status: VpnStatus = VpnStatus.DISCONNECTED,
    val activeNodeId: String = "",
    val activeNodeName: String = "",
    val activeProtocol: String = "",
    val activeEndpoint: String = "",
    val activeStrategy: String = "",
    val activeStrategyLabel: String = "",
    val activeDnsLabel: String = "",
    val activePort: Int = 0,
    val pingMs: Int? = null,
    val jitterMs: Int? = null,
    val failoverCount: Int = 0,
    val statusMessage: String = "Готово к поиску и подключению",
    val dpiWarning: Boolean = false,
    val connectedSinceEpochMs: Long = 0L
)

data class LogEntry(
    val timestamp: String,
    val level: LogLevel,
    val message: String
)

enum class LogLevel {
    INFO,
    OK,
    WARN,
    ERROR
}

data class InstalledApp(
    val packageName: String,
    val label: String,
    val isSystem: Boolean
)
