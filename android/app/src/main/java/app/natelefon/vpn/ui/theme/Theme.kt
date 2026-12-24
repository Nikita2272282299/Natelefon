package app.natelefon.vpn.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

object NatelefonColors {
    val Background = Color(0xFF0B0E14)
    val Surface = Color(0xFF131822)
    val SurfaceElevated = Color(0xFF1B2332)
    val SurfaceHighlight = Color(0xFF232E42)
    val Border = Color(0xFF263044)
    val Divider = Color(0xFF1E2636)

    val TextPrimary = Color(0xFFF1F5FB)
    val TextSecondary = Color(0xFF9AA7BD)
    val TextMuted = Color(0xFF6B7890)

    val Accent = Color(0xFF4CA8FF)
    val Connected = Color(0xFF2ED573)
    val Warning = Color(0xFFFFB020)
    val Error = Color(0xFFFF5B5B)
    val Purple = Color(0xFF9C88FF)
}

private val DarkScheme = darkColorScheme(
    primary = NatelefonColors.Accent,
    onPrimary = Color(0xFF061321),
    secondary = NatelefonColors.Connected,
    onSecondary = Color(0xFF062111),
    tertiary = NatelefonColors.Purple,
    background = NatelefonColors.Background,
    onBackground = NatelefonColors.TextPrimary,
    surface = NatelefonColors.Surface,
    onSurface = NatelefonColors.TextPrimary,
    surfaceVariant = NatelefonColors.SurfaceElevated,
    onSurfaceVariant = NatelefonColors.TextSecondary,
    outline = NatelefonColors.Border,
    error = NatelefonColors.Error,
    onError = Color.White
)

private val AppTypography = Typography(
    headlineSmall = TextStyle(
        fontSize = 22.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = (-0.2).sp,
        color = NatelefonColors.TextPrimary
    ),
    titleMedium = TextStyle(
        fontSize = 16.sp,
        fontWeight = FontWeight.SemiBold,
        color = NatelefonColors.TextPrimary
    ),
    bodyMedium = TextStyle(
        fontSize = 14.sp,
        lineHeight = 20.sp,
        color = NatelefonColors.TextPrimary
    ),
    bodySmall = TextStyle(
        fontSize = 12.sp,
        lineHeight = 16.sp,
        color = NatelefonColors.TextSecondary
    ),
    labelMedium = TextStyle(
        fontSize = 12.sp,
        fontWeight = FontWeight.Medium,
        color = NatelefonColors.TextSecondary
    ),
    labelSmall = TextStyle(
        fontSize = 11.sp,
        fontWeight = FontWeight.Medium,
        fontFamily = FontFamily.SansSerif,
        color = NatelefonColors.TextMuted
    )
)

@Composable
fun NatelefonTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkScheme,
        typography = AppTypography,
        content = content
    )
}
