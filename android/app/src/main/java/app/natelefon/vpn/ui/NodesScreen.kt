package app.natelefon.vpn.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.NetworkCheck
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.natelefon.vpn.model.VpnNode
import app.natelefon.vpn.ui.components.PingBadge
import app.natelefon.vpn.ui.components.TagChip
import app.natelefon.vpn.ui.components.protocolAccent
import app.natelefon.vpn.ui.components.tvFocusRing
import app.natelefon.vpn.ui.theme.NatelefonColors

private val NODE_FILTERS = listOf("Все", "Рабочие", "REALITY", "HY2", "SS-2022", "VLESS", "Trojan", "VMess", "WG")

@Composable
fun NodesScreen(
    nodes: List<VpnNode>,
    selectedNodeId: String,
    activeNodeId: String,
    isRefreshing: Boolean,
    scanSummary: String,
    onRefreshSubscriptions: () -> Unit,
    onRecheckPing: () -> Unit,
    onConnectNode: (VpnNode) -> Unit,
    onDeleteNode: (String) -> Unit
) {
    var query by remember { mutableStateOf("") }
    var filter by remember { mutableStateOf("Все") }

    val filtered = remember(nodes, query, filter) {
        nodes.filter { node ->
            val matchFilter = when (filter) {
                "Все" -> true
                "Рабочие" -> node.health?.alive == true && node.health?.tlsMs != null
                "REALITY" -> node.reality != null || node.tags.contains("REALITY")
                "HY2" -> node.protocol == "hysteria2"
                "SS-2022" -> node.protocol == "shadowsocks" && node.method.startsWith("2022-")
                "VLESS" -> node.protocol == "vless"
                "Trojan" -> node.protocol == "trojan"
                "VMess" -> node.protocol == "vmess"
                "WG" -> node.protocol == "wireguard"
                else -> true
            }
            val q = query.trim().lowercase()
            val matchQuery = q.isEmpty() ||
                node.name.lowercase().contains(q) ||
                node.host.lowercase().contains(q) ||
                node.protocolBadge.lowercase().contains(q)
            matchFilter && matchQuery
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp, vertical = 12.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column {
                Text(
                    text = "Найденные ноды",
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                    color = NatelefonColors.TextPrimary
                )
                Text(
                    text = if (scanSummary.isNotEmpty()) scanSummary else "${filtered.size} из ${nodes.size}",
                    fontSize = 12.sp,
                    color = NatelefonColors.TextMuted
                )
            }
        }

        Spacer(Modifier.height(12.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Button(
                onClick = onRefreshSubscriptions,
                enabled = !isRefreshing,
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = NatelefonColors.Accent,
                    contentColor = Color(0xFF061321)
                ),
                modifier = Modifier.weight(1f)
            ) {
                Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text("Обновить", fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
            }
            OutlinedButton(
                onClick = onRecheckPing,
                enabled = !isRefreshing && nodes.isNotEmpty(),
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, NatelefonColors.Border),
                modifier = Modifier.weight(1f)
            ) {
                Icon(Icons.Rounded.NetworkCheck, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text("Пинг", fontSize = 13.sp, color = NatelefonColors.TextPrimary)
            }
        }

        if (isRefreshing) {
            Spacer(Modifier.height(8.dp))
            LinearProgressIndicator(
                color = NatelefonColors.Accent,
                trackColor = NatelefonColors.SurfaceElevated,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(3.dp)
                    .clip(RoundedCornerShape(2.dp))
            )
        }

        Spacer(Modifier.height(10.dp))

        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = { Text("Поиск по имени, IP или протоколу", fontSize = 13.sp) },
            leadingIcon = {
                Icon(Icons.Rounded.Search, contentDescription = null, tint = NatelefonColors.TextMuted)
            },
            singleLine = true,
            shape = RoundedCornerShape(12.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedContainerColor = NatelefonColors.Surface,
                unfocusedContainerColor = NatelefonColors.Surface,
                focusedBorderColor = NatelefonColors.Accent,
                unfocusedBorderColor = NatelefonColors.Divider
            ),
            modifier = Modifier.fillMaxWidth()
        )

        Spacer(Modifier.height(8.dp))

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            NODE_FILTERS.forEach { item ->
                val active = filter == item
                Surface(
                    shape = RoundedCornerShape(9.dp),
                    color = if (active) NatelefonColors.Accent.copy(alpha = 0.16f) else NatelefonColors.Surface,
                    border = BorderStroke(1.dp, if (active) NatelefonColors.Accent else NatelefonColors.Divider),
                    modifier = Modifier.clickable { filter = item }
                ) {
                    Text(
                        text = item,
                        fontSize = 12.sp,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        color = if (active) NatelefonColors.Accent else NatelefonColors.TextSecondary,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
                    )
                }
            }
        }

        Spacer(Modifier.height(10.dp))

        if (filtered.isEmpty()) {
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
            ) {
                Text(
                    text = if (nodes.isEmpty()) {
                        "Список пуст. Нажмите «Обновить» для загрузки из sources.json."
                    } else {
                        "По выбранному фильтру ничего не найдено."
                    },
                    color = NatelefonColors.TextMuted,
                    fontSize = 13.sp
                )
            }
        } else {
            LazyColumn(
                contentPadding = PaddingValues(bottom = 18.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.weight(1f)
            ) {
                items(filtered, key = { it.id }) { node ->
                    val isActive = node.id == activeNodeId
                    val isSelected = node.id == selectedNodeId
                    NodeRow(
                        node = node,
                        isActive = isActive,
                        isSelected = isSelected,
                        onClick = { onConnectNode(node) },
                        onDelete = if (node.isCustom) { { onDeleteNode(node.id) } } else null
                    )
                }
            }
        }
    }
}

@Composable
private fun NodeRow(
    node: VpnNode,
    isActive: Boolean,
    isSelected: Boolean,
    onClick: () -> Unit,
    onDelete: (() -> Unit)?
) {
    val borderColor = when {
        isActive -> NatelefonColors.Connected
        isSelected -> NatelefonColors.Accent
        else -> NatelefonColors.Divider
    }
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = NatelefonColors.Surface,
        border = BorderStroke(1.dp, borderColor),
        modifier = Modifier
            .fillMaxWidth()
            .tvFocusRing(RoundedCornerShape(16.dp))
            .clickable(onClick = onClick)
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        modifier = Modifier.horizontalScroll(rememberScrollState())
                    ) {
                        TagChip(node.protocolBadge, protocolAccent(node.protocolBadge))
                        node.tags.take(3).forEach { tag ->
                            val c = when (tag) {
                                "REALITY", "QUIC", "AWG" -> NatelefonColors.Connected
                                "INSECURE" -> NatelefonColors.Warning
                                "CUSTOM" -> NatelefonColors.Purple
                                else -> NatelefonColors.TextSecondary
                            }
                            TagChip(tag, c)
                        }
                    }
                    Spacer(Modifier.height(5.dp))
                    Text(
                        text = node.name,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = NatelefonColors.TextPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = "${node.host}:${node.port}" + when {
                            node.health?.error?.isNotEmpty() == true -> " · ${node.health.error}"
                            node.health?.alive == true && node.health?.tlsMs != null -> " · E2E OK"
                            else -> ""
                        },
                        fontSize = 11.sp,
                        color = if (node.health?.dpiSuspected == true) NatelefonColors.Warning else NatelefonColors.TextMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }

                Spacer(Modifier.width(8.dp))
                Column(horizontalAlignment = Alignment.End) {
                    PingBadge(
                        pingMs = node.health?.latencyMs,
                        dpiSuspected = node.health?.dpiSuspected == true,
                        alive = node.health?.alive ?: true
                    )
                    if (onDelete != null) {
                        IconButton(onClick = onDelete, modifier = Modifier.size(28.dp)) {
                            Icon(
                                Icons.Rounded.DeleteOutline,
                                contentDescription = "Удалить",
                                tint = NatelefonColors.TextMuted,
                                modifier = Modifier.size(16.dp)
                            )
                        }
                    }
                }
            }

            // Stability bar if probed
            val stability = node.health?.stabilityScore
            if (stability != null && node.health.lastCheckedEpoch > 0L) {
                Spacer(Modifier.height(7.dp))
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(3.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(NatelefonColors.SurfaceElevated)
                ) {
                    val frac = (stability / 100f).coerceIn(0f, 1f)
                    val barColor = when {
                        frac >= 0.75f -> NatelefonColors.Connected
                        frac >= 0.4f -> NatelefonColors.Warning
                        else -> NatelefonColors.Error
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(frac)
                            .height(3.dp)
                            .clip(RoundedCornerShape(2.dp))
                            .background(barColor)
                    )
                }
            }
        }
    }
}
