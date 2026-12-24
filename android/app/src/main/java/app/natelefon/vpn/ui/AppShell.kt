package app.natelefon.vpn.ui

import android.app.Activity
import android.net.VpnService
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Dns
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.natelefon.vpn.model.VpnStatus
import app.natelefon.vpn.ui.theme.NatelefonColors

@Composable
fun AppShell(vm: MainViewModel = viewModel()) {
    val context = LocalContext.current
    val settings by vm.settings.collectAsStateWithLifecycle()
    val nodes by vm.nodes.collectAsStateWithLifecycle()
    val sources by vm.sources.collectAsStateWithLifecycle()
    val logs by vm.logs.collectAsStateWithLifecycle()
    val vpnState by vm.vpnState.collectAsStateWithLifecycle()
    val isRefreshing by vm.isRefreshing.collectAsStateWithLifecycle()
    val scanSummary by vm.scanSummary.collectAsStateWithLifecycle()
    val installedApps by vm.installedApps.collectAsStateWithLifecycle()
    val snackbarMsg by vm.snackbar.collectAsStateWithLifecycle()

    var selectedTab by remember { mutableIntStateOf(0) }
    var pendingNodeId by remember { mutableStateOf("") }
    val snackbarHostState = remember { SnackbarHostState() }

    LaunchedEffect(snackbarMsg) {
        val msg = snackbarMsg
        if (msg != null) {
            snackbarHostState.showSnackbar(msg)
            vm.consumeSnackbar()
        }
    }

    val vpnPermissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            vm.startVpn(pendingNodeId)
        }
    }

    fun requestStartVpn(nodeId: String) {
        pendingNodeId = nodeId
        val prepareIntent = VpnService.prepare(context)
        if (prepareIntent != null) {
            vpnPermissionLauncher.launch(prepareIntent)
        } else {
            vm.startVpn(nodeId)
        }
    }

    fun onPrimaryConnectClick() {
        when (vpnState.status) {
            VpnStatus.CONNECTED, VpnStatus.CONNECTING, VpnStatus.RECONNECTING -> vm.stopVpn()
            VpnStatus.SCANNING -> Unit
            VpnStatus.DISCONNECTED, VpnStatus.ERROR -> {
                val hasVerified = nodes.any { it.health?.alive == true && it.health?.tlsMs != null }
                val hasSelected = settings.selectedNodeId.isNotEmpty() && nodes.any { it.id == settings.selectedNodeId }
                if (nodes.isEmpty() || (!hasVerified && !hasSelected)) {
                    vm.refreshAndCheck { best ->
                        if (best != null && best.health?.alive == true && best.health?.tlsMs != null) {
                            requestStartVpn(best.id)
                        }
                    }
                } else {
                    requestStartVpn(settings.selectedNodeId)
                }
            }
        }
    }

    Scaffold(
        containerColor = NatelefonColors.Background,
        snackbarHost = { SnackbarHost(snackbarHostState) },
        bottomBar = {
            NavigationBar(containerColor = ColorNavBar) {
                NavigationBarItem(
                    selected = selectedTab == 0,
                    onClick = { selectedTab = 0 },
                    icon = { Icon(Icons.Rounded.Shield, contentDescription = "Главная") },
                    label = { Text("Главная") },
                    colors = navItemColors()
                )
                NavigationBarItem(
                    selected = selectedTab == 1,
                    onClick = { selectedTab = 1 },
                    icon = { Icon(Icons.Rounded.Dns, contentDescription = "Ноды") },
                    label = { Text("Ноды") },
                    colors = navItemColors()
                )
                NavigationBarItem(
                    selected = selectedTab == 2,
                    onClick = { selectedTab = 2 },
                    icon = { Icon(Icons.Rounded.Settings, contentDescription = "Настройки") },
                    label = { Text("Настройки") },
                    colors = navItemColors()
                )
            }
        }
    ) { padding ->
        Box(modifier = Modifier.padding(padding)) {
            when (selectedTab) {
                0 -> HomeScreen(
                    vpnState = vpnState,
                    settings = settings,
                    nodes = nodes,
                    logs = logs,
                    isRefreshing = isRefreshing,
                    scanSummary = scanSummary,
                    onPrimaryClick = ::onPrimaryConnectClick,
                    onModeChange = vm::setBypassMode,
                    onAutoReconnectChange = vm::setAutoReconnect,
                    onRefreshClick = { vm.refreshAndCheck() },
                    onNextNodeClick = vm::nextNodeFallback,
                    onOpenNodes = { selectedTab = 1 }
                )
                1 -> NodesScreen(
                    nodes = nodes,
                    selectedNodeId = settings.selectedNodeId,
                    activeNodeId = if (vpnState.status == VpnStatus.CONNECTED) vpnState.activeNodeId else "",
                    isRefreshing = isRefreshing,
                    scanSummary = scanSummary,
                    onRefreshSubscriptions = { vm.refreshAndCheck() },
                    onRecheckPing = vm::recheckCachedNodes,
                    onConnectNode = { node ->
                        vm.selectNode(node.id)
                        requestStartVpn(node.id)
                        selectedTab = 0
                    },
                    onDeleteNode = vm::deleteNode
                )
                2 -> SettingsScreen(
                    settings = settings,
                    sources = sources,
                    logs = logs,
                    installedApps = installedApps,
                    onLoadApps = vm::loadInstalledAppsIfNeeded,
                    onAddCustomLinks = vm::addCustomLinks,
                    onToggleSource = vm::toggleSource,
                    onAddSource = vm::addSource,
                    onRemoveSource = vm::removeSource,
                    onResetSources = vm::resetSources,
                    onDnsModeChange = vm::setDnsMode,
                    onCustomDnsChange = vm::setCustomDnsUrl,
                    onFakeIpChange = vm::setFakeIp,
                    onStrictSafeModeChange = vm::setStrictSafeMode,
                    onHideInsecureChange = vm::setHideInsecureNodes,
                    onConcurrencyChange = vm::setConcurrency,
                    onTimeoutChange = vm::setTimeoutMs,
                    onSplitModeChange = vm::setSplitTunnelMode,
                    onToggleSplitPkg = vm::toggleSplitPackage,
                    onClearLogs = vm::clearLogs
                )
            }
        }
    }
}

private val ColorNavBar = androidx.compose.ui.graphics.Color(0xFF0F141D)

@Composable
private fun navItemColors() = NavigationBarItemDefaults.colors(
    selectedIconColor = NatelefonColors.Accent,
    selectedTextColor = NatelefonColors.Accent,
    unselectedIconColor = NatelefonColors.TextMuted,
    unselectedTextColor = NatelefonColors.TextMuted,
    indicatorColor = NatelefonColors.Accent.copy(alpha = 0.14f)
)
