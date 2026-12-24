package app.natelefon.vpn.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import app.natelefon.vpn.MainActivity
import app.natelefon.vpn.R
import app.natelefon.vpn.core.RustCore
import app.natelefon.vpn.data.AppRepository
import app.natelefon.vpn.model.BypassMode
import app.natelefon.vpn.model.LogLevel
import app.natelefon.vpn.model.SplitTunnelMode
import app.natelefon.vpn.model.VpnNode
import app.natelefon.vpn.model.VpnStatus
import com.github.shadowsocks.bg.Tun2proxy
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.net.InetSocketAddress
import java.net.Socket

class NatelefonVpnService : VpnService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private lateinit var repo: AppRepository

    @Volatile
    private var tunPfd: ParcelFileDescriptor? = null

    @Volatile
    private var singBoxProcess: Process? = null

    @Volatile
    private var tunThread: Thread? = null

    @Volatile
    private var currentNode: VpnNode? = null

    @Volatile
    private var currentStrategy: String = "tls_fragment"

    @Volatile
    private var currentOverridePort: Int = 0

    @Volatile
    private var currentDnsMode: String = "doh_cloudflare"

    @Volatile
    private var failoverCount: Int = 0

    @Volatile
    private var stopping: Boolean = false

    @Volatile
    private var hasUnderlyingNetwork: Boolean = true

    private var watchdogJob: Job? = null
    private var activeConnectJob: Job? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private val triedKeys = linkedSetOf<String>()

    override fun onCreate() {
        super.onCreate()
        repo = AppRepository.get(this)
        ensureNotificationChannel()
        registerNetworkMonitor()
    }

    private fun registerNetworkMonitor() {
        runCatching {
            val cm = getSystemService(ConnectivityManager::class.java)
            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    hasUnderlyingNetwork = true
                }
                override fun onLost(network: Network) {
                    val active = cm.activeNetwork
                    val caps = if (active != null) cm.getNetworkCapabilities(active) else null
                    hasUnderlyingNetwork = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
                }
            }
            cm.registerDefaultNetworkCallback(cb)
            networkCallback = cb
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                repo.log(LogLevel.INFO, "Остановка VPN по запросу пользователя")
                stopAllAndFinish()
                return START_NOT_STICKY
            }
            ACTION_NEXT_NODE -> {
                scope.launch {
                    triggerFallback("Переключение ноды вручную")
                }
                return START_STICKY
            }
            ACTION_START, null -> {
                val requestedNodeId = intent?.getStringExtra(EXTRA_NODE_ID).orEmpty()
                promoteToForeground("Подключение...")
                activeConnectJob?.cancel()
                activeConnectJob = scope.launch {
                    startVpnSession(requestedNodeId)
                }
                return START_STICKY
            }
            else -> return START_NOT_STICKY
        }
    }

    private suspend fun startVpnSession(requestedNodeId: String) {
        stopping = false
        triedKeys.clear()
        failoverCount = 0

        val node = if (requestedNodeId.isNotEmpty()) {
            repo.nodes.value.firstOrNull { it.id == requestedNodeId }
        } else {
            repo.pickBestNode(preferAntiDpi = true)
        }

        if (node == null) {
            val msg = "Нет доступных нод. Сначала обновите подписки."
            repo.log(LogLevel.ERROR, msg)
            repo.updateVpnState { it.copy(status = VpnStatus.ERROR, statusMessage = msg) }
            stopAllAndFinish()
            return
        }

        val settings = repo.settings.value
        val initialStrategy = resolveInitialStrategy(settings.bypassMode, node)
        currentNode = node
        currentStrategy = initialStrategy
        currentOverridePort = 0
        currentDnsMode = settings.dnsMode.id
        triedKeys.add("${node.id}|$initialStrategy|${node.port}")

        repo.updateVpnState {
            it.copy(
                status = VpnStatus.CONNECTING,
                activeNodeId = node.id,
                activeNodeName = node.name,
                activeProtocol = node.protocolBadge,
                activeEndpoint = "${node.host}:${node.port}",
                activeStrategy = initialStrategy,
                activeStrategyLabel = strategyLabel(initialStrategy),
                activeDnsLabel = settings.dnsMode.labelRu,
                activePort = node.port,
                failoverCount = 0,
                dpiWarning = false,
                statusMessage = "Запуск ядра sing-box (${node.protocolBadge})..."
            )
        }

        val started = launchSingBox(node, initialStrategy, currentDnsMode, 0)
        var verifiedPing: Int? = if (started) verifyActiveProxy() else null

        if (verifiedPing == null) {
            repo.log(
                LogLevel.WARN,
                if (!started) "Не удалось поднять sing-box для «${node.name}», ищу рабочую ноду..."
                else "«${node.name}» не прошёл HTTP 204 проверку, переключаюсь..."
            )
            verifiedPing = triggerFallback("Нет ответа через прокси")
            if (verifiedPing == null) {
                repo.updateVpnState {
                    it.copy(
                        status = VpnStatus.ERROR,
                        statusMessage = "Рабочая нода не найдена. Нажмите «Обновить»."
                    )
                }
                stopAllAndFinish()
                return
            }
        }

        if (!establishTunAndStartForwarder()) {
            repo.updateVpnState {
                it.copy(status = VpnStatus.ERROR, statusMessage = "Не удалось создать TUN-интерфейс")
            }
            stopAllAndFinish()
            return
        }

        val active = currentNode ?: node
        val effectivePort = if (currentOverridePort > 0) currentOverridePort else active.port
        repo.updateVpnState {
            it.copy(
                status = VpnStatus.CONNECTED,
                activeNodeId = active.id,
                activeNodeName = active.name,
                activeProtocol = active.protocolBadge,
                activeEndpoint = "${active.host}:$effectivePort",
                activeStrategy = currentStrategy,
                activeStrategyLabel = strategyLabel(currentStrategy),
                activePort = effectivePort,
                pingMs = verifiedPing,
                connectedSinceEpochMs = System.currentTimeMillis(),
                statusMessage = "Туннель активен · ${verifiedPing} мс"
            )
        }
        updateNotification("${active.name} · ${verifiedPing} мс", "Активно · ${strategyLabel(currentStrategy)}")
        repo.log(
            LogLevel.OK,
            "Подключено (HTTP 204 OK): «${active.name}» (${active.protocolBadge}, порт $effectivePort, ${verifiedPing} мс, ${strategyLabel(currentStrategy)})"
        )

        startWatchdog()
    }

    private suspend fun verifyActiveProxy(timeoutMs: Int = 4500): Int? {
        val urls = repo.sources.value.probeUrls.ifEmpty {
            listOf("https://www.gstatic.com/generate_204", "https://cp.cloudflare.com/generate_204")
        }
        for (url in urls.take(2)) {
            val res = RustCore.probeThroughProxy(
                proxyUrl = "socks5://127.0.0.1:$SOCKS_PORT",
                targetUrl = url,
                timeoutMs = timeoutMs
            )
            if (res.ok) return res.latencyMs
        }
        return null
    }

    private fun resolveInitialStrategy(mode: BypassMode, node: VpnNode): String {
        return when (mode) {
            BypassMode.AUTO -> {
                if (node.reality != null || node.protocol == "hysteria2") "reality_or_quic"
                else "tls_fragment"
            }
            else -> mode.strategyKey
        }
    }

    private suspend fun launchSingBox(
        node: VpnNode,
        strategy: String,
        dnsMode: String,
        overridePort: Int
    ): Boolean {
        stopSingBoxOnly()

        val settings = repo.settings.value
        val configResult = RustCore.buildSingBoxConfig(
            node = node,
            strategy = strategy,
            dnsMode = dnsMode,
            customDns = settings.customDnsUrl,
            overridePort = overridePort,
            socksPort = SOCKS_PORT,
            httpPort = HTTP_PORT,
            useFakeIp = settings.useFakeIp,
            strictSafeMode = settings.strictSafeMode
        )

        val configJson = configResult.getOrElse {
            repo.log(LogLevel.ERROR, "Ошибка генерации конфига: ${it.message}")
            return false
        }

        val configFile = File(repo.dataDir, "sing-box-active.json")
        configFile.writeText(configJson)

        val singBoxBin = File(applicationInfo.nativeLibraryDir, "libsingbox.so")
        if (!singBoxBin.exists()) {
            repo.log(
                LogLevel.ERROR,
                "Бинарник libsingbox.so не найден (${singBoxBin.absolutePath}). Пересоберите APK через build.ps1."
            )
            return false
        }
        if (!singBoxBin.canExecute()) {
            singBoxBin.setExecutable(true, true)
        }

        return try {
            val pb = ProcessBuilder(singBoxBin.absolutePath, "run", "-c", configFile.absolutePath)
                .directory(repo.dataDir)
                .redirectErrorStream(true)
            val proc = pb.start()
            singBoxProcess = proc

            scope.launch {
                runCatching {
                    BufferedReader(InputStreamReader(proc.inputStream)).useLines { lines ->
                        lines.forEach { line ->
                            val clean = line.trim()
                            if (clean.isNotEmpty()) {
                                val lvl = when {
                                    clean.contains("ERROR", true) || clean.contains("FATAL", true) -> LogLevel.ERROR
                                    clean.contains("WARN", true) -> LogLevel.WARN
                                    else -> LogLevel.INFO
                                }
                                repo.log(lvl, "[sing-box] ${clean.take(180)}")
                            }
                        }
                    }
                }
            }

            val ready = waitForLocalPort(SOCKS_PORT, 4500L) { proc.isAlive }
            if (!ready) {
                repo.log(LogLevel.ERROR, "sing-box не открыл локальный SOCKS5-порт $SOCKS_PORT")
                stopSingBoxOnly()
                false
            } else {
                true
            }
        } catch (t: Throwable) {
            repo.log(LogLevel.ERROR, "Не удалось запустить libsingbox.so: ${t.message}")
            stopSingBoxOnly()
            false
        }
    }

    private fun waitForLocalPort(port: Int, timeoutMs: Long, isProcessAlive: () -> Boolean): Boolean {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < deadline && !stopping && isProcessAlive()) {
            try {
                Socket().use { s ->
                    s.connect(InetSocketAddress("127.0.0.1", port), 200)
                    return true
                }
            } catch (_: Throwable) {
                Thread.sleep(120)
            }
        }
        return false
    }

    private fun establishTunAndStartForwarder(): Boolean {
        if (tunPfd != null) return true

        if (!Tun2proxy.ensureLoaded()) {
            repo.log(
                LogLevel.ERROR,
                "libtun2proxy.so не найден. Пересоберите APK через build.ps1 для загрузки движка."
            )
            return false
        }

        val settings = repo.settings.value
        val builder = Builder()
            .setSession("Natelefon VPN")
            .setMtu(TUN_MTU)
            .addAddress("10.10.0.2", 24)
            .addRoute("0.0.0.0", 0)
            .addDnsServer("1.1.1.1")
            .addDnsServer("8.8.8.8")

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            builder.setMetered(false)
        }

        // Split Tunneling: always exclude our own app so sing-box & Rust core bypass the tunnel
        when (settings.splitTunnelMode) {
            SplitTunnelMode.INCLUDE -> {
                val allowed = settings.splitTunnelPackages.filter { it != packageName }
                if (allowed.isEmpty()) {
                    builder.addDisallowedApplication(packageName)
                } else {
                    allowed.forEach { pkg ->
                        runCatching { builder.addAllowedApplication(pkg) }
                    }
                }
            }
            SplitTunnelMode.EXCLUDE -> {
                runCatching { builder.addDisallowedApplication(packageName) }
                settings.splitTunnelPackages.forEach { pkg ->
                    if (pkg != packageName) {
                        runCatching { builder.addDisallowedApplication(pkg) }
                    }
                }
            }
            SplitTunnelMode.OFF -> {
                runCatching { builder.addDisallowedApplication(packageName) }
            }
        }

        val pfd = runCatching { builder.establish() }.getOrElse {
            repo.log(LogLevel.ERROR, "VpnService.Builder.establish ошибка: ${it.message}")
            return false
        } ?: run {
            repo.log(LogLevel.ERROR, "VpnService вернул null TUN (проверьте разрешение VPN)")
            return false
        }

        tunPfd = pfd
        val fd = pfd.fd
        val args = "tun2proxy --tun-fd $fd --close-fd-on-drop false --proxy socks5://127.0.0.1:$SOCKS_PORT --dns virtual --dns-addr 1.1.1.1 --mtu $TUN_MTU --verbosity info"

        val t = Thread({
            repo.log(LogLevel.INFO, "Запуск tun2proxy на TUN fd=$fd → socks5://127.0.0.1:$SOCKS_PORT")
            val rc = runCatching { Tun2proxy.run(args, TUN_MTU.toChar()) }
                .onFailure { repo.log(LogLevel.ERROR, "tun2proxy исключение: ${it.message}") }
                .getOrDefault(-1)
            if (!stopping && rc != 0) {
                repo.log(LogLevel.WARN, "tun2proxy завершился с кодом $rc")
            }
        }, "tun2proxy-loop").apply {
            isDaemon = true
            start()
        }
        tunThread = t
        return true
    }

    private fun startWatchdog() {
        watchdogJob?.cancel()
        watchdogJob = scope.launch {
            var baselineMs: Double? = null
            var consecutiveFails = 0
            var consecutiveSpikes = 0
            var healthyStreak = 0
            var probeIdx = 0

            delay(4000)
            while (isActive && !stopping) {
                if (!hasUnderlyingNetwork) {
                    repo.updateVpnState {
                        it.copy(statusMessage = "Нет сети — мониторинг на паузе")
                    }
                    delay(8000)
                    continue
                }

                val probeUrls = repo.sources.value.probeUrls.ifEmpty {
                    listOf("https://www.gstatic.com/generate_204", "https://cp.cloudflare.com/generate_204")
                }
                val targetUrl = probeUrls[probeIdx % probeUrls.size]
                probeIdx++

                val res = RustCore.probeThroughProxy(
                    proxyUrl = "socks5://127.0.0.1:$SOCKS_PORT",
                    targetUrl = targetUrl,
                    timeoutMs = 5500
                )

                val node = currentNode
                if (res.ok) {
                    val prevBase = baselineMs
                    val isSpike = prevBase != null && res.latencyMs > 650 && res.latencyMs > prevBase * 2.8
                    baselineMs = if (prevBase == null) res.latencyMs.toDouble()
                    else prevBase * 0.7 + res.latencyMs * 0.3

                    val jitter = prevBase?.let { kotlin.math.abs(res.latencyMs - it.toInt()) } ?: 0
                    consecutiveFails = 0
                    consecutiveSpikes = if (isSpike) consecutiveSpikes + 1 else 0
                    healthyStreak = if (isSpike) 0 else healthyStreak + 1

                    repo.updateVpnState {
                        it.copy(
                            status = VpnStatus.CONNECTED,
                            pingMs = res.latencyMs,
                            jitterMs = jitter,
                            dpiWarning = isSpike,
                            statusMessage = if (isSpike) {
                                "Замедление канала: ${res.latencyMs} мс (база ${prevBase?.toInt()} мс)"
                            } else {
                                "Туннель активен · ${res.latencyMs} мс"
                            }
                        )
                    }
                    updateNotification(
                        "${node?.name ?: "VPN"} · ${res.latencyMs} мс",
                        "${strategyLabel(currentStrategy)} · HTTP ${res.statusCode}"
                    )

                    if (consecutiveSpikes >= 2 && repo.settings.value.autoReconnect) {
                        val reason = "Резкий рост пинга (${prevBase?.toInt()}→${res.latencyMs} мс)"
                        consecutiveSpikes = 0
                        healthyStreak = 0
                        baselineMs = null
                        triggerFallback(reason)
                    }
                } else {
                    healthyStreak = 0
                    consecutiveFails++
                    val reason = when {
                        res.dpiSuspected -> "DPI / таймаут TLS-SNI (${res.error.take(60)})"
                        else -> "Сбой проверки: ${res.error.take(60)}"
                    }
                    repo.log(LogLevel.WARN, "[$consecutiveFails/2] $reason")
                    repo.updateVpnState {
                        it.copy(
                            dpiWarning = true,
                            pingMs = null,
                            statusMessage = reason
                        )
                    }
                    if (consecutiveFails >= 2 && repo.settings.value.autoReconnect) {
                        consecutiveFails = 0
                        baselineMs = null
                        triggerFallback(reason)
                    }
                }

                // Adaptive battery-friendly interval: back off to 25s when link is stable
                val nextDelayMs = if (healthyStreak >= 3 && consecutiveFails == 0) 25_000L else 12_000L
                delay(nextDelayMs)
            }
        }
    }

    private suspend fun triggerFallback(reason: String): Int? {
        val node = currentNode ?: return null
        val allNodes = repo.nodes.value
        val ports = repo.sources.value.fallbackPorts

        repo.updateVpnState {
            it.copy(
                status = VpnStatus.RECONNECTING,
                statusMessage = "Обход глушилок: подбор рабочей ноды..."
            )
        }
        updateNotification("Обход глушилок...", reason)

        repeat(6) {
            val plan = RustCore.pickFallback(
                nodes = allNodes,
                currentNodeId = currentNode?.id ?: node.id,
                currentStrategy = currentStrategy,
                triedKeys = triedKeys,
                fallbackPorts = ports,
                reason = reason
            )

            if (!plan.found) {
                repo.log(LogLevel.WARN, plan.reasonRu)
                return null
            }

            triedKeys.add(plan.key)
            val nextNode = allNodes.firstOrNull { it.id == plan.nodeId } ?: return null
            val effectivePort = if (plan.overridePort > 0) plan.overridePort else nextNode.port
            failoverCount++
            repo.log(LogLevel.WARN, "Fallback #$failoverCount: ${plan.reasonRu}")

            val started = launchSingBox(nextNode, plan.strategy, plan.dnsMode, plan.overridePort)
            if (started) {
                val ping = verifyActiveProxy(timeoutMs = 4500)
                if (ping != null) {
                    currentNode = nextNode
                    currentStrategy = plan.strategy
                    currentOverridePort = plan.overridePort
                    currentDnsMode = plan.dnsMode
                    repo.updateVpnState {
                        it.copy(
                            status = VpnStatus.CONNECTED,
                            activeNodeId = nextNode.id,
                            activeNodeName = nextNode.name,
                            activeProtocol = nextNode.protocolBadge,
                            activeEndpoint = "${nextNode.host}:$effectivePort",
                            activeStrategy = plan.strategy,
                            activeStrategyLabel = plan.strategyLabel,
                            activePort = effectivePort,
                            pingMs = ping,
                            failoverCount = failoverCount,
                            dpiWarning = false,
                            statusMessage = "Переключено: ${plan.strategyLabel} · $ping мс"
                        )
                    }
                    repo.log(
                        LogLevel.OK,
                        "Сработал обход (HTTP 204 OK): «${nextNode.name}» порт $effectivePort, $ping мс, «${plan.strategyLabel}»"
                    )
                    updateNotification("${nextNode.name} · $ping мс", "Обход: ${plan.strategyLabel}")
                    return ping
                } else {
                    repo.log(LogLevel.WARN, "«${nextNode.name}» не ответил на HTTP 204, пробую дальше...")
                }
            }
        }
        return null
    }

    private fun strategyLabel(strategy: String): String = when (strategy) {
        "standard" -> "Обычный"
        "tls_fragment" -> "Фрагментация TLS"
        "alt_dns" -> "Альтернативный DoH/DoT"
        "alt_port" -> "Резервный порт"
        "reality_or_quic" -> "Reality / QUIC"
        "max_bypass" -> "Макс. обход DPI"
        else -> strategy
    }

    private fun stopSingBoxOnly() {
        val proc = singBoxProcess
        singBoxProcess = null
        if (proc != null) {
            runCatching { proc.destroy() }
            runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    proc.waitFor(800, java.util.concurrent.TimeUnit.MILLISECONDS)
                    if (proc.isAlive) proc.destroyForcibly()
                }
            }
        }
    }

    private fun stopAllAndFinish() {
        if (stopping) return
        stopping = true
        watchdogJob?.cancel()
        activeConnectJob?.cancel()

        runCatching { Tun2proxy.stop() }
        tunThread?.let { t ->
            runCatching { t.join(1200) }
        }
        tunThread = null

        stopSingBoxOnly()

        runCatching { tunPfd?.close() }
        tunPfd = null

        repo.updateVpnState {
            it.copy(
                status = VpnStatus.DISCONNECTED,
                pingMs = null,
                jitterMs = null,
                dpiWarning = false,
                connectedSinceEpochMs = 0L,
                statusMessage = "Отключено"
            )
        }

        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onRevoke() {
        repo.log(LogLevel.WARN, "Система отозвала VPN-подключение")
        stopAllAndFinish()
        super.onRevoke()
    }

    override fun onDestroy() {
        networkCallback?.let { cb ->
            runCatching { getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(cb) }
        }
        networkCallback = null
        if (!stopping) {
            stopAllAndFinish()
        }
        scope.cancel()
        super.onDestroy()
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val mgr = getSystemService(NotificationManager::class.java)
            val channel = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.vpn_channel_name),
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = getString(R.string.vpn_channel_desc)
                setShowBadge(false)
            }
            mgr.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(title: String, text: String): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val stopIntent = PendingIntent.getService(
            this,
            1,
            Intent(this, NatelefonVpnService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val nextIntent = PendingIntent.getService(
            this,
            2,
            Intent(this, NatelefonVpnService::class.java).setAction(ACTION_NEXT_NODE),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_vpn_tile)
            .setContentTitle(title)
            .setContentText(text)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openIntent)
            .addAction(0, "Другая нода", nextIntent)
            .addAction(0, "Отключить", stopIntent)
            .build()
    }

    private fun promoteToForeground(text: String) {
        val notif = buildNotification("Natelefon VPN", text)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            ServiceCompat.startForeground(
                this,
                NOTIF_ID,
                notif,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
            )
        } else {
            startForeground(NOTIF_ID, notif)
        }
    }

    private fun updateNotification(title: String, text: String) {
        val mgr = getSystemService(NotificationManager::class.java)
        mgr.notify(NOTIF_ID, buildNotification(title, text))
    }

    companion object {
        const val ACTION_START = "app.natelefon.vpn.ACTION_START"
        const val ACTION_STOP = "app.natelefon.vpn.ACTION_STOP"
        const val ACTION_NEXT_NODE = "app.natelefon.vpn.ACTION_NEXT_NODE"
        const val EXTRA_NODE_ID = "node_id"

        const val SOCKS_PORT = 10808
        const val HTTP_PORT = 10809
        const val TUN_MTU = 1420

        private const val CHANNEL_ID = "natelefon_vpn_channel"
        private const val NOTIF_ID = 101

        fun start(context: Context, nodeId: String = "") {
            val intent = Intent(context, NatelefonVpnService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_NODE_ID, nodeId)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stop(context: Context) {
            val intent = Intent(context, NatelefonVpnService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }

        fun nextNode(context: Context) {
            val intent = Intent(context, NatelefonVpnService::class.java).apply {
                action = ACTION_NEXT_NODE
            }
            context.startService(intent)
        }
    }
}
