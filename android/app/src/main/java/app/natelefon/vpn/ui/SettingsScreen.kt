package app.natelefon.vpn.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.RestartAlt
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.natelefon.vpn.model.AppSettings
import app.natelefon.vpn.model.DnsMode
import app.natelefon.vpn.model.InstalledApp
import app.natelefon.vpn.model.LogEntry
import app.natelefon.vpn.model.LogLevel
import app.natelefon.vpn.model.SourcesConfig
import app.natelefon.vpn.model.SplitTunnelMode
import app.natelefon.vpn.ui.components.DarkCard
import app.natelefon.vpn.ui.theme.NatelefonColors

@Composable
fun SettingsScreen(
    settings: AppSettings,
    sources: SourcesConfig,
    logs: List<LogEntry>,
    installedApps: List<InstalledApp>,
    onLoadApps: () -> Unit,
    onAddCustomLinks: (String) -> Unit,
    onToggleSource: (String) -> Unit,
    onAddSource: (String, String) -> Unit,
    onRemoveSource: (String) -> Unit,
    onResetSources: () -> Unit,
    onDnsModeChange: (DnsMode) -> Unit,
    onCustomDnsChange: (String) -> Unit,
    onFakeIpChange: (Boolean) -> Unit,
    onStrictSafeModeChange: (Boolean) -> Unit,
    onHideInsecureChange: (Boolean) -> Unit,
    onConcurrencyChange: (Int) -> Unit,
    onTimeoutChange: (Int) -> Unit,
    onSplitModeChange: (SplitTunnelMode) -> Unit,
    onToggleSplitPkg: (String) -> Unit,
    onClearLogs: () -> Unit
) {
    val context = LocalContext.current
    var customInput by remember(settings.customLinksText) { mutableStateOf(settings.customLinksText) }
    var newSourceName by remember { mutableStateOf("") }
    var newSourceUrl by remember { mutableStateOf("") }
    var appSearch by remember { mutableStateOf("") }
    var showSystemApps by remember { mutableStateOf(false) }

    LaunchedEffect(settings.splitTunnelMode) {
        if (settings.splitTunnelMode != SplitTunnelMode.OFF) {
            onLoadApps()
        }
    }

    val tfColors = OutlinedTextFieldDefaults.colors(
        focusedContainerColor = NatelefonColors.Background,
        unfocusedContainerColor = NatelefonColors.Background,
        focusedBorderColor = NatelefonColors.Accent,
        unfocusedBorderColor = NatelefonColors.Divider
    )

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text(
            text = "Настройки",
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            color = NatelefonColors.TextPrimary
        )

        // 0. Privacy & Leak Shield
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Безопасность и защита файлов",
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = NatelefonColors.TextPrimary
                )
                Text(
                    text = "Бесплатный VPN не имеет доступа к локальным файлам телефона. HTTPS/TLS-трафик (банки, мессенджеры, сайты) остаётся зашифрован от конца до конца. Дополнительно защищаем от утечек сети:",
                    fontSize = 11.sp,
                    lineHeight = 15.sp,
                    color = NatelefonColors.TextMuted
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                        Text(
                            text = "Строгая защита от утечек",
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            color = NatelefonColors.TextPrimary
                        )
                        Text(
                            text = "Блокирует SMB/FTP/Telnet/RDP/ADB/BitTorrent и исключает LAN из прокси",
                            fontSize = 11.sp,
                            color = NatelefonColors.TextMuted
                        )
                    }
                    Switch(
                        checked = settings.strictSafeMode,
                        onCheckedChange = onStrictSafeModeChange,
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = Color.White,
                            checkedTrackColor = NatelefonColors.Connected
                        )
                    )
                }
                HorizontalDivider(color = NatelefonColors.Divider)
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                        Text(
                            text = "Только проверенный TLS / Reality",
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            color = NatelefonColors.TextPrimary
                        )
                        Text(
                            text = "Исключает ноды с флагом allowInsecure=1 при автовыборе",
                            fontSize = 11.sp,
                            color = NatelefonColors.TextMuted
                        )
                    }
                    Switch(
                        checked = settings.hideInsecureNodes,
                        onCheckedChange = onHideInsecureChange,
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = Color.White,
                            checkedTrackColor = NatelefonColors.Accent
                        )
                    )
                }
            }
        }

        // 1. Custom links / subscriptions
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Свои ссылки и подписки",
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = NatelefonColors.TextPrimary
                )
                Text(
                    text = "Поддерживаются vless://, vmess://, trojan://, ss://, hysteria2://, hy2://, wireguard:// и URL подписок",
                    fontSize = 11.sp,
                    color = NatelefonColors.TextMuted
                )
                OutlinedTextField(
                    value = customInput,
                    onValueChange = { customInput = it },
                    placeholder = { Text("Вставьте ссылки построчно...", fontSize = 12.sp) },
                    minLines = 3,
                    maxLines = 6,
                    shape = RoundedCornerShape(12.dp),
                    colors = tfColors,
                    modifier = Modifier.fillMaxWidth()
                )
                Button(
                    onClick = { onAddCustomLinks(customInput) },
                    shape = RoundedCornerShape(10.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = NatelefonColors.Accent,
                        contentColor = Color(0xFF061321)
                    ),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Добавить и проверить", fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
                }
            }
        }

        // 2. sources.json manager
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Источники (sources.json)",
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = NatelefonColors.TextPrimary
                    )
                    IconButton(onClick = onResetSources, modifier = Modifier.size(30.dp)) {
                        Icon(
                            Icons.Rounded.RestartAlt,
                            contentDescription = "Сбросить sources.json",
                            tint = NatelefonColors.TextSecondary,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                }
                sources.sources.forEach { src ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Switch(
                            checked = src.enabled,
                            onCheckedChange = { onToggleSource(src.id) },
                            colors = SwitchDefaults.colors(
                                checkedThumbColor = Color.White,
                                checkedTrackColor = NatelefonColors.Connected
                            )
                        )
                        Spacer(Modifier.width(8.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = src.name,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Medium,
                                color = NatelefonColors.TextPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                text = src.url,
                                fontSize = 10.sp,
                                color = NatelefonColors.TextMuted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        IconButton(onClick = { onRemoveSource(src.id) }, modifier = Modifier.size(28.dp)) {
                            Icon(
                                Icons.Rounded.DeleteOutline,
                                contentDescription = "Удалить источник",
                                tint = NatelefonColors.TextMuted,
                                modifier = Modifier.size(16.dp)
                            )
                        }
                    }
                    HorizontalDivider(color = NatelefonColors.Divider)
                }

                OutlinedTextField(
                    value = newSourceName,
                    onValueChange = { newSourceName = it },
                    placeholder = { Text("Название (необязательно)", fontSize = 12.sp) },
                    singleLine = true,
                    shape = RoundedCornerShape(10.dp),
                    colors = tfColors,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedTextField(
                    value = newSourceUrl,
                    onValueChange = { newSourceUrl = it },
                    placeholder = { Text("https://github.com/... или raw URL", fontSize = 12.sp) },
                    singleLine = true,
                    shape = RoundedCornerShape(10.dp),
                    colors = tfColors,
                    modifier = Modifier.fillMaxWidth()
                )
                OutlinedButton(
                    onClick = {
                        onAddSource(newSourceName, newSourceUrl)
                        newSourceName = ""
                        newSourceUrl = ""
                    },
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, NatelefonColors.Border),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Добавить источник", fontSize = 13.sp, color = NatelefonColors.TextPrimary)
                }
            }
        }

        // 3. DNS & Healthcheck tuning
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "DNS поверх DoH / DoT и чекер",
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = NatelefonColors.TextPrimary
                )
                DnsMode.entries.forEach { mode ->
                    val selected = settings.dnsMode == mode
                    Surface(
                        shape = RoundedCornerShape(10.dp),
                        color = if (selected) NatelefonColors.Accent.copy(alpha = 0.14f) else NatelefonColors.Background,
                        border = BorderStroke(1.dp, if (selected) NatelefonColors.Accent else NatelefonColors.Divider),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onDnsModeChange(mode) }
                    ) {
                        Text(
                            text = mode.labelRu,
                            fontSize = 13.sp,
                            color = if (selected) NatelefonColors.Accent else NatelefonColors.TextSecondary,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 9.dp)
                        )
                    }
                }
                if (settings.dnsMode == DnsMode.CUSTOM) {
                    OutlinedTextField(
                        value = settings.customDnsUrl,
                        onValueChange = onCustomDnsChange,
                        placeholder = { Text("https://dns.quad9.net/dns-query", fontSize = 12.sp) },
                        singleLine = true,
                        shape = RoundedCornerShape(10.dp),
                        colors = tfColors,
                        modifier = Modifier.fillMaxWidth()
                    )
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("FakeIP в sing-box", fontSize = 13.sp, color = NatelefonColors.TextSecondary)
                    Switch(
                        checked = settings.useFakeIp,
                        onCheckedChange = onFakeIpChange
                    )
                }

                Text(
                    text = "Потоков проверки: ${settings.checkConcurrency}",
                    fontSize = 12.sp,
                    color = NatelefonColors.TextSecondary,
                    style = TextStyle(fontFeatureSettings = "tnum")
                )
                Slider(
                    value = settings.checkConcurrency.toFloat(),
                    onValueChange = { onConcurrencyChange(it.toInt()) },
                    valueRange = 8f..64f,
                    colors = SliderDefaults.colors(thumbColor = NatelefonColors.Accent, activeTrackColor = NatelefonColors.Accent)
                )

                Text(
                    text = "Таймаут пинга: ${settings.checkTimeoutMs} мс",
                    fontSize = 12.sp,
                    color = NatelefonColors.TextSecondary,
                    style = TextStyle(fontFeatureSettings = "tnum")
                )
                Slider(
                    value = settings.checkTimeoutMs.toFloat(),
                    onValueChange = { onTimeoutChange((it.toInt() / 200) * 200) },
                    valueRange = 1000f..6000f,
                    colors = SliderDefaults.colors(thumbColor = NatelefonColors.Accent, activeTrackColor = NatelefonColors.Accent)
                )
            }
        }

        // 4. Split tunneling
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Раздельное туннелирование",
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = NatelefonColors.TextPrimary
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    SplitTunnelMode.entries.forEach { mode ->
                        val active = settings.splitTunnelMode == mode
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = if (active) NatelefonColors.Accent.copy(alpha = 0.16f) else NatelefonColors.Background,
                            border = BorderStroke(1.dp, if (active) NatelefonColors.Accent else NatelefonColors.Divider),
                            modifier = Modifier
                                .weight(1f)
                                .clickable { onSplitModeChange(mode) }
                        ) {
                            Text(
                                text = mode.labelRu,
                                fontSize = 11.sp,
                                maxLines = 2,
                                color = if (active) NatelefonColors.Accent else NatelefonColors.TextSecondary,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 8.dp)
                            )
                        }
                    }
                }

                if (settings.splitTunnelMode != SplitTunnelMode.OFF) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Text(
                            text = "Выбрано: ${settings.splitTunnelPackages.size}",
                            fontSize = 12.sp,
                            color = NatelefonColors.TextSecondary
                        )
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("Системные", fontSize = 11.sp, color = NatelefonColors.TextMuted)
                            Checkbox(checked = showSystemApps, onCheckedChange = { showSystemApps = it })
                        }
                    }
                    OutlinedTextField(
                        value = appSearch,
                        onValueChange = { appSearch = it },
                        placeholder = { Text("Поиск приложения...", fontSize = 12.sp) },
                        singleLine = true,
                        shape = RoundedCornerShape(10.dp),
                        colors = tfColors,
                        modifier = Modifier.fillMaxWidth()
                    )
                    val visibleApps = remember(installedApps, appSearch, showSystemApps) {
                        val q = appSearch.trim().lowercase()
                        installedApps.filter { app ->
                            (showSystemApps || !app.isSystem) &&
                                (q.isEmpty() || app.label.lowercase().contains(q) || app.packageName.lowercase().contains(q))
                        }.take(80)
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 260.dp)
                            .verticalScroll(rememberScrollState())
                    ) {
                        visibleApps.forEach { app ->
                            val checked = settings.splitTunnelPackages.contains(app.packageName)
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onToggleSplitPkg(app.packageName) }
                                    .padding(vertical = 4.dp)
                            ) {
                                Checkbox(checked = checked, onCheckedChange = { onToggleSplitPkg(app.packageName) })
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = app.label,
                                        fontSize = 13.sp,
                                        color = NatelefonColors.TextPrimary,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                    Text(
                                        text = app.packageName,
                                        fontSize = 10.sp,
                                        color = NatelefonColors.TextMuted,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5. Connection log
        DarkCard {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Лог подключений (${logs.size})",
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = NatelefonColors.TextPrimary
                    )
                    Row {
                        IconButton(
                            onClick = {
                                val text = logs.joinToString("\n") { "${it.timestamp} [${it.level}] ${it.message}" }
                                val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                cm.setPrimaryClip(ClipData.newPlainText("Natelefon log", text))
                            },
                            modifier = Modifier.size(30.dp)
                        ) {
                            Icon(
                                Icons.Rounded.ContentCopy,
                                contentDescription = "Копировать лог",
                                tint = NatelefonColors.TextSecondary,
                                modifier = Modifier.size(16.dp)
                            )
                        }
                        IconButton(onClick = onClearLogs, modifier = Modifier.size(30.dp)) {
                            Icon(
                                Icons.Rounded.DeleteOutline,
                                contentDescription = "Очистить лог",
                                tint = NatelefonColors.TextSecondary,
                                modifier = Modifier.size(16.dp)
                            )
                        }
                    }
                }

                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 120.dp, max = 260.dp)
                        .background(NatelefonColors.Background, RoundedCornerShape(10.dp))
                        .padding(10.dp)
                        .verticalScroll(rememberScrollState())
                ) {
                    if (logs.isEmpty()) {
                        Text(
                            text = "Лог пуст.",
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                            color = NatelefonColors.TextMuted
                        )
                    } else {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            logs.asReversed().forEach { entry ->
                                val c = when (entry.level) {
                                    LogLevel.OK -> NatelefonColors.Connected
                                    LogLevel.WARN -> NatelefonColors.Warning
                                    LogLevel.ERROR -> NatelefonColors.Error
                                    LogLevel.INFO -> NatelefonColors.TextSecondary
                                }
                                Text(
                                    text = "${entry.timestamp}  ${entry.message}",
                                    fontSize = 11.sp,
                                    lineHeight = 15.sp,
                                    fontFamily = FontFamily.Monospace,
                                    color = c,
                                    style = TextStyle(fontFeatureSettings = "tnum")
                                )
                            }
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(16.dp))
    }
}
