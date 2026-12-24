package app.natelefon.vpn.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.natelefon.vpn.core.RustCore
import app.natelefon.vpn.data.AppRepository
import app.natelefon.vpn.model.AppSettings
import app.natelefon.vpn.model.BypassMode
import app.natelefon.vpn.model.DnsMode
import app.natelefon.vpn.model.InstalledApp
import app.natelefon.vpn.model.LogEntry
import app.natelefon.vpn.model.LogLevel
import app.natelefon.vpn.model.SourceEntry
import app.natelefon.vpn.model.SourcesConfig
import app.natelefon.vpn.model.SplitTunnelMode
import app.natelefon.vpn.model.VpnNode
import app.natelefon.vpn.model.VpnRuntimeState
import app.natelefon.vpn.model.VpnStatus
import app.natelefon.vpn.vpn.NatelefonVpnService
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.util.UUID

class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = AppRepository.get(application)

    val settings: StateFlow<AppSettings> = repo.settings
    val nodes: StateFlow<List<VpnNode>> = repo.nodes
    val sources: StateFlow<SourcesConfig> = repo.sources
    val logs: StateFlow<List<LogEntry>> = repo.logs
    val vpnState: StateFlow<VpnRuntimeState> = repo.vpnState

    private val _isRefreshing = MutableStateFlow(false)
    val isRefreshing: StateFlow<Boolean> = _isRefreshing.asStateFlow()

    private val _scanSummary = MutableStateFlow("")
    val scanSummary: StateFlow<String> = _scanSummary.asStateFlow()

    private val _installedApps = MutableStateFlow<List<InstalledApp>>(emptyList())
    val installedApps: StateFlow<List<InstalledApp>> = _installedApps.asStateFlow()

    private val _snackbar = MutableStateFlow<String?>(null)
    val snackbar: StateFlow<String?> = _snackbar.asStateFlow()

    fun consumeSnackbar() {
        _snackbar.value = null
    }

    fun setBypassMode(mode: BypassMode) {
        repo.updateSettings { it.copy(bypassMode = mode) }
        repo.log(LogLevel.INFO, "Режим обхода: ${mode.labelRu}")
    }

    fun setAutoReconnect(enabled: Boolean) {
        repo.updateSettings { it.copy(autoReconnect = enabled) }
        repo.log(LogLevel.INFO, if (enabled) "Авто-переподключение включено" else "Авто-переподключение выключено")
    }

    fun setDnsMode(mode: DnsMode) {
        repo.updateSettings { it.copy(dnsMode = mode) }
    }

    fun setCustomDnsUrl(url: String) {
        repo.updateSettings { it.copy(customDnsUrl = url.trim()) }
    }

    fun setFakeIp(enabled: Boolean) {
        repo.updateSettings { it.copy(useFakeIp = enabled) }
    }

    fun setStrictSafeMode(enabled: Boolean) {
        repo.updateSettings { it.copy(strictSafeMode = enabled) }
        repo.log(
            LogLevel.INFO,
            if (enabled) "Защита от утечек включена (блок SMB/FTP/RDP/P2P + LAN)" else "Защита от утечек выключена"
        )
    }

    fun setHideInsecureNodes(enabled: Boolean) {
        repo.updateSettings { it.copy(hideInsecureNodes = enabled) }
    }

    fun setConcurrency(value: Int) {
        repo.updateSettings { it.copy(checkConcurrency = value.coerceIn(8, 64)) }
    }

    fun setTimeoutMs(value: Int) {
        repo.updateSettings { it.copy(checkTimeoutMs = value.coerceIn(1000, 6000)) }
    }

    fun setSplitTunnelMode(mode: SplitTunnelMode) {
        repo.updateSettings { it.copy(splitTunnelMode = mode) }
    }

    fun toggleSplitPackage(pkg: String) {
        repo.updateSettings { current ->
            val next = current.splitTunnelPackages.toMutableSet()
            if (!next.add(pkg)) next.remove(pkg)
            current.copy(splitTunnelPackages = next)
        }
    }

    fun loadInstalledAppsIfNeeded() {
        if (_installedApps.value.isNotEmpty()) return
        viewModelScope.launch {
            _installedApps.value = repo.loadInstalledApps()
        }
    }

    fun selectNode(nodeId: String) {
        repo.updateSettings { it.copy(selectedNodeId = nodeId) }
        val node = repo.nodes.value.firstOrNull { it.id == nodeId }
        if (node != null) {
            repo.log(LogLevel.INFO, "Выбрана нода: «${node.name}» (${node.protocolBadge})")
        }
    }

    fun refreshAndCheck(onComplete: ((VpnNode?) -> Unit)? = null) {
        if (_isRefreshing.value) return
        viewModelScope.launch {
            _isRefreshing.value = true
            _scanSummary.value = "Загрузка подписок..."
            repo.updateVpnState {
                if (it.status == VpnStatus.DISCONNECTED || it.status == VpnStatus.ERROR) {
                    it.copy(status = VpnStatus.SCANNING, statusMessage = "Поиск и парсинг подписок...")
                } else it
            }

            val s = repo.settings.value
            val srcCfg = repo.sources.value
            val fetchRes = RustCore.fetchAndParse(srcCfg, s.customLinksText, s.maxNodes)

            val report = fetchRes.getOrElse { err ->
                repo.log(LogLevel.ERROR, "Ошибка загрузки подписок: ${err.message}")
                _scanSummary.value = "Ошибка загрузки"
                _snackbar.value = "Ошибка загрузки подписок: ${err.message}"
                _isRefreshing.value = false
                repo.updateVpnState {
                    if (it.status == VpnStatus.SCANNING) {
                        it.copy(status = VpnStatus.DISCONNECTED, statusMessage = "Ошибка обновления")
                    } else it
                }
                onComplete?.invoke(null)
                return@launch
            }

            report.sourceResults.forEach { sr ->
                if (sr.ok) {
                    repo.log(LogLevel.OK, "Источник «${sr.name}»: найдено ${sr.found}")
                } else {
                    repo.log(LogLevel.WARN, "Источник «${sr.name}»: ${sr.error}")
                }
            }
            repo.log(
                LogLevel.INFO,
                "Парсинг: всего ${report.totalRaw}, валидных ${report.parsedOk}, дублей удалено ${report.duplicatesRemoved}, отсеяно ${report.rejected}"
            )

            // Preserve existing custom nodes even if user cleared multiline text box
            val keptCustom = repo.nodes.value.filter { it.isCustom }
            val merged = (keptCustom + report.nodes).distinctBy { it.id }

            if (merged.isEmpty()) {
                _scanSummary.value = "Ноды не найдены"
                _snackbar.value = "Не найдено рабочих ссылок в источниках"
                _isRefreshing.value = false
                repo.updateVpnState {
                    if (it.status == VpnStatus.SCANNING) {
                        it.copy(status = VpnStatus.DISCONNECTED, statusMessage = "Пустой список нод")
                    } else it
                }
                onComplete?.invoke(null)
                return@launch
            }

            _scanSummary.value = "Этап 1/2: быстрый TCP/UDP отсев (${merged.size} нод)..."
            repo.updateVpnState {
                if (it.status == VpnStatus.SCANNING) {
                    it.copy(statusMessage = "Этап 1/2: проверка ${merged.size} нод...")
                } else it
            }

            val preferAntiDpi = s.bypassMode != BypassMode.STANDARD
            val stage1 = RustCore.checkNodes(
                nodes = merged,
                concurrency = s.checkConcurrency,
                timeoutMs = s.checkTimeoutMs,
                preferAntiDpi = preferAntiDpi
            ).getOrElse {
                repo.log(LogLevel.ERROR, "Ошибка TCP-проверки: ${it.message}")
                merged
            }

            val tcpReachable = stage1.filter { it.health?.alive == true }
            val tcpDead = stage1.filter { it.health?.alive != true }
            repo.log(LogLevel.INFO, "Этап 1 (TCP/UDP): доступно ${tcpReachable.size} из ${stage1.size}")

            val probeCandidates = tcpReachable.take(360)
            val probeRest = tcpReachable.drop(360)

            _scanSummary.value = "Этап 2/2: реальный тест ${probeCandidates.size} нод через sing-box..."
            repo.updateVpnState {
                if (it.status == VpnStatus.SCANNING) {
                    it.copy(statusMessage = "Этап 2/2: HTTP 204 тест (${probeCandidates.size})...")
                } else it
            }

            val probeUrl = srcCfg.probeUrls.firstOrNull() ?: "https://www.gstatic.com/generate_204"
            val verifiedRes = if (probeCandidates.isNotEmpty()) {
                repo.verifyNodesViaSingBox(
                    candidates = probeCandidates,
                    probeUrl = probeUrl,
                    timeoutMs = 4000,
                    concurrency = 48,
                    preferAntiDpi = preferAntiDpi
                )
            } else {
                Result.success(emptyList())
            }

            val verifiedPart = verifiedRes.getOrElse { err ->
                repo.log(LogLevel.ERROR, "Ошибка E2E-проверки sing-box: ${err.message}")
                probeCandidates
            }

            val finalNodes = (verifiedPart + probeRest + tcpDead)
            repo.replaceNodes(finalNodes)

            val realAlive = verifiedPart.count { it.health?.alive == true && it.health?.tlsMs != null }
            val best = verifiedPart.firstOrNull { it.health?.alive == true && it.health?.tlsMs != null }
                ?: finalNodes.firstOrNull { it.health?.alive == true }

            val summary = if (verifiedRes.isSuccess) {
                "Проверено E2E: $realAlive рабочих из ${probeCandidates.size}"
            } else {
                "TCP доступно: ${tcpReachable.size} (E2E не удался)"
            }
            _scanSummary.value = summary
            repo.log(if (realAlive > 0) LogLevel.OK else LogLevel.WARN, summary)
            if (best != null) {
                repo.log(
                    LogLevel.INFO,
                    "Лучшая нода: «${best.name}» (${best.protocolBadge}, ${best.health?.latencyMs ?: 0} мс)"
                )
            } else {
                repo.log(LogLevel.WARN, "В текущем пуле нет рабочих нод — попробуйте включить больше источников в Настройках или добавить свои ссылки")
            }

            _isRefreshing.value = false
            repo.updateVpnState {
                if (it.status == VpnStatus.SCANNING) {
                    it.copy(status = VpnStatus.DISCONNECTED, statusMessage = summary)
                } else it
            }
            onComplete?.invoke(best)
        }
    }

    fun recheckCachedNodes() {
        val current = repo.nodes.value
        if (current.isEmpty()) {
            refreshAndCheck()
            return
        }
        if (_isRefreshing.value) return
        viewModelScope.launch {
            _isRefreshing.value = true
            _scanSummary.value = "Повторная проверка ${current.size} нод..."
            val s = repo.settings.value
            val preferAntiDpi = s.bypassMode != BypassMode.STANDARD
            val stage1 = RustCore.checkNodes(
                nodes = current,
                concurrency = s.checkConcurrency,
                timeoutMs = s.checkTimeoutMs,
                preferAntiDpi = preferAntiDpi
            ).getOrDefault(current)

            val candidates = stage1.filter { it.health?.alive == true }.take(360)
            val rest = stage1.filterNot { c -> candidates.any { it.id == c.id } }
            val probeUrl = repo.sources.value.probeUrls.firstOrNull() ?: "https://www.gstatic.com/generate_204"
            _scanSummary.value = "Реальный тест ${candidates.size} нод через sing-box..."
            val verified = if (candidates.isNotEmpty()) {
                repo.verifyNodesViaSingBox(candidates, probeUrl, 4000, 48, preferAntiDpi)
                    .getOrDefault(candidates)
            } else emptyList()

            val combined = verified + rest
            repo.replaceNodes(combined)
            val alive = verified.count { it.health?.alive == true && it.health?.tlsMs != null }
            _scanSummary.value = "Проверено E2E: $alive рабочих из ${candidates.size}"
            repo.log(if (alive > 0) LogLevel.OK else LogLevel.WARN, _scanSummary.value)
            _isRefreshing.value = false
        }
    }

    fun addCustomLinks(rawText: String) {
        val clean = rawText.trim()
        if (clean.isEmpty()) return
        repo.updateSettings { it.copy(customLinksText = clean) }
        viewModelScope.launch {
            val lines = clean.lines().map { it.trim() }.filter { it.isNotEmpty() }
            val addedNodes = mutableListOf<VpnNode>()
            var urlCount = 0
            for (line in lines) {
                if (line.startsWith("http://", true) || line.startsWith("https://", true)) {
                    urlCount++
                } else {
                    RustCore.parseSingleUri(line).onSuccess { addedNodes.add(it) }
                }
            }
            if (addedNodes.isNotEmpty()) {
                val merged = (addedNodes + repo.nodes.value).distinctBy { it.id }
                repo.replaceNodes(merged)
                repo.log(LogLevel.OK, "Добавлено ${addedNodes.size} своих нод")
            }
            if (urlCount > 0) {
                _snackbar.value = "Найдено $urlCount подписок — нажмите «Обновить»"
                refreshAndCheck()
            } else if (addedNodes.isNotEmpty()) {
                _snackbar.value = "Добавлено ${addedNodes.size} нод"
                recheckCachedNodes()
            } else {
                _snackbar.value = "Не удалось распознать ссылки"
            }
        }
    }

    fun deleteNode(nodeId: String) {
        viewModelScope.launch {
            val next = repo.nodes.value.filterNot { it.id == nodeId }
            repo.replaceNodes(next)
            if (repo.settings.value.selectedNodeId == nodeId) {
                repo.updateSettings { it.copy(selectedNodeId = "") }
            }
        }
    }

    fun toggleSource(id: String) {
        viewModelScope.launch {
            val cfg = repo.sources.value
            val updated = cfg.copy(
                sources = cfg.sources.map { if (it.id == id) it.copy(enabled = !it.enabled) else it }
            )
            repo.saveSources(updated)
        }
    }

    fun addSource(name: String, url: String) {
        val cleanUrl = url.trim()
        if (!cleanUrl.startsWith("http://", true) && !cleanUrl.startsWith("https://", true)) {
            _snackbar.value = "Введите корректный http(s):// URL"
            return
        }
        val cleanName = name.trim().ifEmpty { "Источник ${repo.sources.value.sources.size + 1}" }
        val kind = if (cleanUrl.contains("github.com", true)) "github" else "subscription"
        val entry = SourceEntry(
            id = "src-${UUID.randomUUID().toString().take(8)}",
            name = cleanName,
            url = cleanUrl,
            enabled = true,
            kind = kind
        )
        viewModelScope.launch {
            val cfg = repo.sources.value
            repo.saveSources(cfg.copy(sources = cfg.sources + entry))
            repo.log(LogLevel.OK, "Добавлен источник: $cleanName")
            _snackbar.value = "Источник добавлен"
        }
    }

    fun removeSource(id: String) {
        viewModelScope.launch {
            val cfg = repo.sources.value
            repo.saveSources(cfg.copy(sources = cfg.sources.filterNot { it.id == id }))
        }
    }

    fun resetSources() {
        viewModelScope.launch {
            repo.resetSourcesToBundled()
            _snackbar.value = "sources.json восстановлен"
        }
    }

    fun clearLogs() {
        repo.clearLogs()
    }

    fun startVpn(nodeId: String = "") {
        NatelefonVpnService.start(getApplication(), nodeId)
    }

    fun stopVpn() {
        NatelefonVpnService.stop(getApplication())
    }

    fun nextNodeFallback() {
        NatelefonVpnService.nextNode(getApplication())
    }
}
