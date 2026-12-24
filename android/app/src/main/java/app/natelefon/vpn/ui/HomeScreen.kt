package app.natelefon.vpn.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoMode
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.natelefon.vpn.BuildConfig
import app.natelefon.vpn.model.AppSettings
import app.natelefon.vpn.model.BypassMode
import app.natelefon.vpn.model.LogEntry
import app.natelefon.vpn.model.LogLevel
import app.natelefon.vpn.model.VpnNode
import app.natelefon.vpn.model.VpnRuntimeState
import app.natelefon.vpn.model.VpnStatus
import app.natelefon.vpn.ui.components.DarkCard
import app.natelefon.vpn.ui.components.PingBadge
import app.natelefon.vpn.ui.components.PowerConnectButton
import app.natelefon.vpn.ui.components.TagChip
import app.natelefon.vpn.ui.components.protocolAccent
import app.natelefon.vpn.ui.components.tvFocusRing
import app.natelefon.vpn.ui.theme.NatelefonColors

@Composable
fun HomeScreen(
    vpnState: VpnRuntimeState,
    settings: AppSettings,
    nodes: List<VpnNode>,
    logs: List<LogEntry>,
    isRefreshing: Boolean,
    scanSummary: String,
    onPrimaryClick: () -> Unit,
    onModeChange: (BypassMode) -> Unit,
    onAutoReconnectChange: (Boolean) -> Unit,
    onRefreshClick: () -> Unit,
    onNextNodeClick: () -> Unit,
    onOpenNodes: () -> Unit
) {
    val selectedNode = nodes.firstOrNull { it.id == settings.selectedNodeId }
        ?: nodes.firstOrNull { it.health?.alive == true && it.health?.tlsMs != null }
        ?: nodes.firstOrNull { it.health?.alive == true }
        ?: nodes.firstOrNull()
    val aliveCount = nodes.count { it.health?.alive == true && it.health?.tlsMs != null }
    val scroll = rememberScrollState()
    val powerFocus = remember { FocusRequester() }
    val horizPad = if (BuildConfig.IS_TV) 28.dp else 16.dp

    LaunchedEffect(Unit) {
        if (BuildConfig.IS_TV) {
            runCatching { powerFocus.requestFocus() }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(scroll)
            .padding(horizontal = horizPad, vertical = 14.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        // Header row
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            Column {
                Text(
                    text = if (BuildConfig.IS_TV) "Natelefon TV" else "Natelefon",
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = (-0.4).sp,
                    color = NatelefonColors.TextPrimary
                )
                Text(
                    text = "Anti-DPI · Rust + sing-box",
                    fontSize = 12.sp,
                    color = NatelefonColors.TextMuted
                )
            }
            Surface(
                shape = RoundedCornerShape(12.dp),
                color = NatelefonColors.Surface,
                border = BorderStroke(1.dp, NatelefonColors.Divider),
                modifier = Modifier
                    .tvFocusRing(RoundedCornerShape(12.dp))
                    .clickable(enabled = !isRefreshing, onClick = onRefreshClick)
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = "Обновить",
                        tint = if (isRefreshing) NatelefonColors.TextMuted else NatelefonColors.Accent,
                        modifier = Modifier.size(16.dp)
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        text = if (isRefreshing) "Поиск..." else "$aliveCount нод",
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        color = NatelefonColors.TextPrimary,
                        style = TextStyle(fontFeatureSettings = "tnum")
                    )
                }
            }
        }

        Spacer(Modifier.height(22.dp))

        // Main Power button
        PowerConnectButton(
            status = vpnState.status,
            onClick = onPrimaryClick,
            modifier = Modifier.focusRequester(powerFocus)
        )

        Spacer(Modifier.height(10.dp))

        // Live status + ping
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (vpnState.status == VpnStatus.CONNECTED) {
                PingBadge(
                    pingMs = vpnState.pingMs,
                    dpiSuspected = vpnState.dpiWarning,
                    alive = true
                )
                if (vpnState.jitterMs != null && vpnState.jitterMs > 0) {
                    Surface(
                        shape = RoundedCornerShape(8.dp),
                        color = NatelefonColors.SurfaceElevated
                    ) {
                        Text(
                            text = "±${vpnState.jitterMs} мс",
                            color = NatelefonColors.TextSecondary,
                            fontSize = 11.sp,
                            style = TextStyle(fontFeatureSettings = "tnum"),
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                        )
                    }
                }
                if (vpnState.failoverCount > 0) {
                    TagChip("обходов: ${vpnState.failoverCount}", NatelefonColors.Warning)
                }
            }
        }

        Spacer(Modifier.height(6.dp))

        Text(
            text = if (isRefreshing && scanSummary.isNotEmpty()) scanSummary else vpnState.statusMessage,
            color = if (vpnState.dpiWarning) NatelefonColors.Warning else NatelefonColors.TextSecondary,
            fontSize = 13.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis
        )

        Spacer(Modifier.height(20.dp))

        // Mode switcher pills
        Column(modifier = Modifier.fillMaxWidth()) {
            Text(
                text = "Режим обхода DPI",
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                color = NatelefonColors.TextMuted,
                modifier = Modifier.padding(start = 4.dp, bottom = 8.dp)
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                BypassMode.entries.forEach { mode ->
                    val active = settings.bypassMode == mode
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = if (active) NatelefonColors.Accent.copy(alpha = 0.16f) else NatelefonColors.Surface,
                        border = BorderStroke(
                            1.dp,
                            if (active) NatelefonColors.Accent else NatelefonColors.Divider
                        ),
                        modifier = Modifier
                            .tvFocusRing(RoundedCornerShape(12.dp))
                            .clickable { onModeChange(mode) }
                    ) {
                        Text(
                            text = mode.labelRu,
                            fontSize = 13.sp,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (active) NatelefonColors.Accent else NatelefonColors.TextSecondary,
                            modifier = Modifier.padding(horizontal = 13.dp, vertical = 9.dp)
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(14.dp))

        // Active / Selected Node card
        DarkCard(
            modifier = Modifier
                .tvFocusRing(RoundedCornerShape(20.dp))
                .clickable { onOpenNodes() }
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    val badge = if (vpnState.status == VpnStatus.CONNECTED && vpnState.activeProtocol.isNotEmpty()) {
                        vpnState.activeProtocol
                    } else {
                        selectedNode?.protocolBadge ?: "НЕТ"
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        TagChip(badge, protocolAccent(badge))
                        if (vpnState.status == VpnStatus.CONNECTED && vpnState.activeStrategyLabel.isNotEmpty()) {
                            TagChip(vpnState.activeStrategyLabel, NatelefonColors.Connected)
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = when {
                            vpnState.status == VpnStatus.CONNECTED && vpnState.activeNodeName.isNotEmpty() ->
                                vpnState.activeNodeName
                            selectedNode != null -> selectedNode.name
                            else -> "Нажмите «Подключить» для автопоиска"
                        },
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = NatelefonColors.TextPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = when {
                            vpnState.status == VpnStatus.CONNECTED -> vpnState.activeEndpoint
                            selectedNode != null -> "${selectedNode.host}:${selectedNode.port}"
                            else -> "Источники из sources.json"
                        },
                        fontSize = 12.sp,
                        color = NatelefonColors.TextMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }

                if (vpnState.status == VpnStatus.CONNECTED) {
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = NatelefonColors.SurfaceElevated,
                        modifier = Modifier
                            .padding(start = 8.dp)
                            .tvFocusRing(RoundedCornerShape(10.dp))
                            .clickable(onClick = onNextNodeClick)
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp)
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.SkipNext,
                                contentDescription = "Следующая нода",
                                tint = NatelefonColors.Accent,
                                modifier = Modifier.size(18.dp)
                            )
                            Spacer(Modifier.width(2.dp))
                            Text(
                                text = "Далее",
                                fontSize = 12.sp,
                                color = NatelefonColors.TextPrimary
                            )
                        }
                    }
                } else {
                    PingBadge(
                        pingMs = selectedNode?.health?.latencyMs,
                        dpiSuspected = selectedNode?.health?.dpiSuspected == true,
                        alive = selectedNode?.health?.alive ?: false
                    )
                }
            }
        }

        Spacer(Modifier.height(12.dp))

        // Auto-reconnect toggle card
        DarkCard {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.weight(1f)
                ) {
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(38.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(NatelefonColors.Connected.copy(alpha = 0.14f))
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.AutoMode,
                            contentDescription = null,
                            tint = NatelefonColors.Connected,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    Column {
                        Text(
                            text = "Авто-переподключение",
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = NatelefonColors.TextPrimary
                        )
                        Text(
                            text = "Сам обходит глушение, TLS-сбросы и скачки пинга",
                            fontSize = 12.sp,
                            color = NatelefonColors.TextMuted
                        )
                    }
                }
                Switch(
                    checked = settings.autoReconnect,
                    onCheckedChange = onAutoReconnectChange,
                    colors = SwitchDefaults.colors(
                        checkedThumbColor = Color.White,
                        checkedTrackColor = NatelefonColors.Connected
                    )
                )
            }
        }

        Spacer(Modifier.height(12.dp))

        // Compact live log card
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            imageVector = Icons.Rounded.Speed,
                            contentDescription = null,
                            tint = NatelefonColors.TextMuted,
                            modifier = Modifier.size(15.dp)
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            text = "Последние события",
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            color = NatelefonColors.TextSecondary
                        )
                    }
                    Text(
                        text = settings.dnsMode.labelRu,
                        fontSize = 11.sp,
                        color = NatelefonColors.TextMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                Spacer(Modifier.height(2.dp))
                val recent = logs.takeLast(3)
                if (recent.isEmpty()) {
                    Text(
                        text = "Лог пока пуст — обновите подписки или подключитесь.",
                        fontSize = 11.sp,
                        color = NatelefonColors.TextMuted
                    )
                } else {
                    recent.forEach { entry ->
                        val c = when (entry.level) {
                            LogLevel.OK -> NatelefonColors.Connected
                            LogLevel.WARN -> NatelefonColors.Warning
                            LogLevel.ERROR -> NatelefonColors.Error
                            LogLevel.INFO -> NatelefonColors.TextSecondary
                        }
                        Row(verticalAlignment = Alignment.Top) {
                            Box(
                                modifier = Modifier
                                    .padding(top = 5.dp, end = 6.dp)
                                    .size(5.dp)
                                    .clip(CircleShape)
                                    .background(c)
                            )
                            Text(
                                text = "${entry.timestamp}  ${entry.message}",
                                fontSize = 11.sp,
                                fontFamily = FontFamily.Monospace,
                                color = c,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                style = TextStyle(fontFeatureSettings = "tnum")
                            )
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(16.dp))
    }
}
