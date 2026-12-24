package app.natelefon.vpn.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Sync
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.natelefon.vpn.model.VpnStatus
import app.natelefon.vpn.ui.theme.NatelefonColors

/**
 * Adds a crisp D-pad/remote focus outline and subtle scale for Android TV navigation.
 * Invisible during normal touch use until a control receives keyboard/D-pad focus.
 */
fun Modifier.tvFocusRing(
    shape: Shape = RoundedCornerShape(14.dp),
    color: Color = NatelefonColors.Accent
): Modifier = composed {
    var focused by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.03f else 1f,
        animationSpec = tween(120),
        label = "tv_focus_scale"
    )
    this
        .scale(scale)
        .onFocusChanged { focused = it.isFocused }
        .then(
            if (focused) Modifier.border(2.5.dp, color, shape) else Modifier
        )
}

@Composable
fun PowerConnectButton(
    status: VpnStatus,
    enabled: Boolean = true,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    var isFocused by remember { mutableStateOf(false) }
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = when {
            pressed && enabled -> 0.96f
            isFocused -> 1.05f
            else -> 1f
        },
        animationSpec = tween(durationMillis = 150),
        label = "press_scale"
    )

    val isBusy = status == VpnStatus.CONNECTING || status == VpnStatus.SCANNING || status == VpnStatus.RECONNECTING
    val pulseTransition = rememberInfiniteTransition(label = "ring_pulse")
    val pulseScale by pulseTransition.animateFloat(
        initialValue = 1f,
        targetValue = 1.14f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1350, easing = LinearEasing),
            repeatMode = RepeatMode.Restart
        ),
        label = "pulse_scale"
    )
    val pulseAlpha by pulseTransition.animateFloat(
        initialValue = 0.38f,
        targetValue = 0f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1350, easing = LinearEasing),
            repeatMode = RepeatMode.Restart
        ),
        label = "pulse_alpha"
    )

    val ringColor by animateColorAsState(
        targetValue = when (status) {
            VpnStatus.CONNECTED -> NatelefonColors.Connected
            VpnStatus.SCANNING, VpnStatus.CONNECTING -> NatelefonColors.Accent
            VpnStatus.RECONNECTING -> NatelefonColors.Warning
            VpnStatus.ERROR -> NatelefonColors.Error
            VpnStatus.DISCONNECTED -> NatelefonColors.Accent
        },
        animationSpec = tween(250),
        label = "ring_color"
    )

    val labelText = when (status) {
        VpnStatus.DISCONNECTED -> "Подключить"
        VpnStatus.SCANNING -> "Поиск лучшего"
        VpnStatus.CONNECTING -> "Подключение"
        VpnStatus.CONNECTED -> "Подключено"
        VpnStatus.RECONNECTING -> "Обход DPI..."
        VpnStatus.ERROR -> "Повторить"
    }

    val subText = when (status) {
        VpnStatus.DISCONNECTED -> "Найти лучший"
        VpnStatus.CONNECTED -> "Нажмите для отключения"
        VpnStatus.SCANNING -> "Проверка нод..."
        VpnStatus.CONNECTING -> "Запуск туннеля"
        VpnStatus.RECONNECTING -> "Подбор резерва"
        VpnStatus.ERROR -> "Попробовать снова"
    }

    val centerIcon = when (status) {
        VpnStatus.CONNECTED -> Icons.Rounded.Shield
        VpnStatus.SCANNING -> Icons.Rounded.Radar
        VpnStatus.RECONNECTING -> Icons.Rounded.Sync
        else -> Icons.Rounded.PowerSettingsNew
    }

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .size(216.dp)
            .scale(scale)
    ) {
        if (isBusy || status == VpnStatus.CONNECTED) {
            Box(
                modifier = Modifier
                    .size(188.dp)
                    .graphicsLayer {
                        scaleX = if (isBusy) pulseScale else 1.04f
                        scaleY = if (isBusy) pulseScale else 1.04f
                        alpha = if (isBusy) pulseAlpha else 0.16f
                    }
                    .clip(CircleShape)
                    .background(ringColor)
            )
        }

        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .size(180.dp)
                .clip(CircleShape)
                .background(
                    Brush.verticalGradient(
                        listOf(
                            NatelefonColors.SurfaceElevated,
                            NatelefonColors.Surface
                        )
                    )
                )
                .border(
                    width = if (isFocused) 4.dp else 2.dp,
                    color = if (isFocused) Color.White else ringColor.copy(alpha = if (status == VpnStatus.DISCONNECTED) 0.55f else 0.95f),
                    shape = CircleShape
                )
                .onFocusChanged { isFocused = it.isFocused }
                .clickable(
                    enabled = enabled,
                    interactionSource = interactionSource,
                    indication = null,
                    onClick = onClick
                )
        ) {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
                modifier = Modifier.padding(horizontal = 16.dp)
            ) {
                Icon(
                    imageVector = centerIcon,
                    contentDescription = labelText,
                    tint = ringColor,
                    modifier = Modifier.size(46.dp)
                )
                Spacer(Modifier.height(10.dp))
                Text(
                    text = labelText,
                    color = NatelefonColors.TextPrimary,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = subText,
                    color = NatelefonColors.TextMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
    }
}

@Composable
fun PingBadge(
    pingMs: Int?,
    dpiSuspected: Boolean = false,
    alive: Boolean = true,
    modifier: Modifier = Modifier
) {
    val (color, text) = when {
        !alive -> NatelefonColors.Error to "офлайн"
        pingMs == null || pingMs <= 0 -> NatelefonColors.TextMuted to "— мс"
        dpiSuspected -> NatelefonColors.Warning to "$pingMs мс!"
        pingMs < 180 -> NatelefonColors.Connected to "$pingMs мс"
        pingMs < 400 -> NatelefonColors.Warning to "$pingMs мс"
        else -> NatelefonColors.Error to "$pingMs мс"
    }

    Surface(
        shape = RoundedCornerShape(8.dp),
        color = color.copy(alpha = 0.14f),
        modifier = modifier
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
        ) {
            Box(
                modifier = Modifier
                    .size(6.dp)
                    .clip(CircleShape)
                    .background(color)
            )
            Spacer(Modifier.width(5.dp))
            Text(
                text = text,
                color = color,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                style = androidx.compose.ui.text.TextStyle(fontFeatureSettings = "tnum")
            )
        }
    }
}

@Composable
fun TagChip(text: String, accent: Color = NatelefonColors.Accent) {
    Surface(
        shape = RoundedCornerShape(6.dp),
        color = accent.copy(alpha = 0.13f),
        border = BorderStroke(0.5.dp, accent.copy(alpha = 0.25f))
    ) {
        Text(
            text = text,
            color = accent,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
        )
    }
}

@Composable
fun DarkCard(
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(20.dp),
        color = NatelefonColors.Surface,
        border = BorderStroke(1.dp, NatelefonColors.Divider),
        modifier = modifier.fillMaxWidth()
    ) {
        Box(modifier = Modifier.padding(14.dp)) {
            content()
        }
    }
}

fun protocolAccent(protocolBadge: String): Color = when {
    protocolBadge.contains("VLESS") -> NatelefonColors.Accent
    protocolBadge.contains("HY2") -> NatelefonColors.Purple
    protocolBadge.contains("SS-2022") -> NatelefonColors.Connected
    protocolBadge.contains("AWG") || protocolBadge == "WG" -> Color(0xFF56CCF2)
    protocolBadge.contains("Trojan") -> NatelefonColors.Warning
    else -> NatelefonColors.TextSecondary
}
