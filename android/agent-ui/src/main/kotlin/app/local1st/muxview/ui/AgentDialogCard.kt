package app.local1st.muxview.ui

import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckBox
import androidx.compose.material.icons.outlined.CheckBoxOutlineBlank
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.local1st.muxview.agent.AgentDialogLayout
import kotlinx.coroutines.flow.first
import kotlin.math.roundToInt

/**
 * Claude Code's dialog drawn natively: its title, the code or diff it asks
 * about, its question and a row for each choice, from [AgentDialogLayout].
 * Every word the terminal shows is here; a row sends what the terminal's key
 * for that choice would. [summary] is the dialog as its terminal shows it:
 * TalkBack reads it in one go before the rows, and tests find it under the
 * terminal card's tag. Port of iOS's `AgentDialogView`, in its colours.
 */
@Composable
internal fun AgentDialogCard(
    layout: AgentDialogLayout,
    summary: String,
    enabled: Boolean,
    onChoice: (AgentDialogLayout.Choice) -> Unit,
    modifier: Modifier = Modifier,
) {
    val palette = DialogPalette.of(MaterialTheme.colorScheme.surface.luminance() < 0.5f)
    val type = MaterialTheme.typography
    val density = LocalDensity.current
    // The card holds its choices too, so it may take more of the screen than
    // the terminal's text does. Past that it scrolls; its rows never shrink.
    val cap = with(density) { (LocalWindowInfo.current.containerSize.height * 0.62f).toDp() }
    val scroll = rememberScrollState()
    // Where the question starts, so a tall dialog opens there; the choices when there is none.
    val anchors = remember { DialogAnchors() }
    var measured by remember { mutableStateOf<AgentDialogLayout?>(null) }
    LaunchedEffect(layout) {
        // A new dialog opens where its question starts, choices under it. Read from
        // its start, an edit's diff filled the card and the choices were out of sight.
        snapshotFlow { measured }.first { it == layout }
        val content = anchors.content
        val anchor = anchors.anchor
        if (content == null || anchor == null || !content.isAttached || !anchor.isAttached) return@LaunchedEffect
        val top = content.localPositionOf(anchor, Offset.Zero).y - with(density) { 10.dp.toPx() }
        scroll.scrollTo(top.roundToInt().coerceAtLeast(0))
    }
    val questionAt = layout.parts.indexOfFirst { it is AgentDialogLayout.Part.Question }
    // TalkBack reads the dialog once, as the terminal has it, on the question
    // (or the first words), then the rows.
    val summaryAt = when {
        questionAt >= 0 -> questionAt
        layout.parts.isNotEmpty() -> 0
        else -> -1
    }
    val anchored = Modifier.onGloballyPositioned {
        anchors.anchor = it
        measured = layout
    }
    val summarized = Modifier.clearAndSetSemantics {
        contentDescription = summary
        testTag = "xfiles_agent_dialog"
    }
    val silent = Modifier.clearAndSetSemantics { }
    // A choice the terminal sets apart with a rule ("Chat about this") starts a group of its own.
    val groups = remember(layout) {
        layout.choices.fold(mutableListOf<MutableList<AgentDialogLayout.Choice>>()) { all, choice ->
            if (all.isEmpty() || choice.setApart) all += mutableListOf(choice) else all.last() += choice
            all
        }
    }

    Box(
        modifier
            .fillMaxWidth()
            .heightIn(max = cap)
            .clip(RoundedCornerShape(16.dp))
            .background(palette.card)
            .verticalScroll(scroll)
            .testTag("xfiles_agent_dialog_scroll"),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .onGloballyPositioned { anchors.content = it }
                .padding(start = 12.dp, end = 12.dp, top = 14.dp, bottom = 12.dp),
        ) {
            layout.parts.forEachIndexed { index, part ->
                // The question stands a little apart from what it asks about.
                if (index > 0) Spacer(Modifier.height(if (index == questionAt) 12.dp else 8.dp))
                val words = if (index == summaryAt) summarized else silent
                DialogPart(part, palette, if (index == questionAt) words.then(anchored) else words)
            }
            if (layout.parts.isNotEmpty()) Spacer(Modifier.height(12.dp))
            Column(
                if (questionAt < 0) anchored else Modifier,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                for (group in groups) {
                    // Choices in one rounded group, a hairline between them, as in a grouped list.
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.group),
                    ) {
                        group.forEachIndexed { index, choice ->
                            if (index > 0) {
                                // Under the label, not the badge, as a list's separator is inset.
                                Box(
                                    Modifier
                                        .padding(start = CHOICE_LABEL_INSET)
                                        .fillMaxWidth()
                                        .height(0.5.dp)
                                        .background(palette.separator),
                                )
                            }
                            DialogChoiceRow(choice, palette, enabled) { onChoice(choice) }
                        }
                    }
                }
            }
            layout.footer?.let { footer ->
                Spacer(Modifier.height(10.dp))
                Text(
                    footer,
                    style = type.bodySmall,
                    color = palette.tertiaryInk,
                    modifier = if (summaryAt < 0) summarized else silent,
                )
            }
        }
    }
}

/** Where a row's label starts: past its padding, badge and gap. */
private val CHOICE_LABEL_INSET = (14 + 24 + 12).dp

/** The card's content and the place it opens at, as last laid out. */
private class DialogAnchors {
    var content: LayoutCoordinates? = null
    var anchor: LayoutCoordinates? = null
}

/**
 * The card's colours, the same as iOS's `DialogPalette`: the app's paper in
 * either theme, not the theme's roles, so both platforms draw the dialog alike.
 */
@Immutable
private class DialogPalette private constructor(dark: Boolean) {
    private fun pick(light: Long, dark: Long, isDark: Boolean): Color = Color(if (isDark) dark else light)

    val card = pick(0xFFFFFFFE, 0xFF2A2724, dark)
    val ink = pick(0xFF1C1B19, 0xFFF4F1EA, dark)
    val secondaryInk = pick(0xFF5E5A53, 0xFFBDB7AC, dark)
    val tertiaryInk = pick(0xFF77726A, 0xFF9C978D, dark)

    /** A choice group, and a row of it held down. */
    val group = pick(0xFFF6F2EA, 0xFF35312C, dark)
    val pressed = pick(0xFFEAE3D6, 0xFF433E37, dark)
    val separator = if (dark) Color.White.copy(alpha = 0.10f) else Color(0xFF786E5F).copy(alpha = 0.20f)

    /** The app's accent (its logo's blue), and the row Enter would pick. */
    val accent = pick(0xFF1060F0, 0xFF619EFF, dark)
    val marked = accent.copy(alpha = if (dark) 0.20f else 0.11f)
    val markedPressed = accent.copy(alpha = if (dark) 0.30f else 0.20f)
    val badge = pick(0xFFE6DFD2, 0xFF4A453E, dark)
    val chip = pick(0xFFEBE5DA, 0xFF45403A, dark)
    val code = pick(0xFFF7F4EE, 0xFF211F1C, dark)
    val added = if (dark) Color(0xFF3FBF62).copy(alpha = 0.22f) else Color(0xFF2FA650).copy(alpha = 0.16f)
    val removed = if (dark) Color(0xFFF2665C).copy(alpha = 0.22f) else Color(0xFFE5483D).copy(alpha = 0.14f)

    companion object {
        private val LIGHT = DialogPalette(dark = false)
        private val DARK = DialogPalette(dark = true)

        fun of(dark: Boolean): DialogPalette = if (dark) DARK else LIGHT
    }
}

@Composable
private fun DialogPart(part: AgentDialogLayout.Part, palette: DialogPalette, modifier: Modifier) {
    val type = MaterialTheme.typography
    when (part) {
        is AgentDialogLayout.Part.Tabs ->
            Text(part.text, style = type.bodySmall, color = palette.secondaryInk, modifier = modifier)
        is AgentDialogLayout.Part.Title -> Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(part.text, style = type.titleMedium, fontWeight = FontWeight.SemiBold, color = palette.ink)
            part.note?.let { Text(it, style = type.labelSmall, color = palette.tertiaryInk) }
        }
        is AgentDialogLayout.Part.Text ->
            Text(part.text, style = type.bodyMedium, color = palette.secondaryInk, modifier = modifier)
        is AgentDialogLayout.Part.Code -> DialogCode(part.lines, palette, modifier)
        is AgentDialogLayout.Part.Question ->
            Text(part.text, style = type.bodyLarge, fontWeight = FontWeight.SemiBold, color = palette.ink, modifier = modifier)
    }
}

/**
 * The lines a dialog asks about, kept as the terminal shows them: wrapped at
 * the card's edge, as a terminal wraps, and a diff's lines tinted as Claude
 * Code tints them.
 */
@Composable
private fun DialogCode(lines: List<AgentDialogLayout.CodeLine>, palette: DialogPalette, modifier: Modifier) {
    val style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 12.sp, lineHeight = 16.sp)
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(palette.code)
            .padding(vertical = 7.dp),
    ) {
        for (line in lines) {
            val tint = when (line) {
                is AgentDialogLayout.CodeLine.Added -> palette.added
                is AgentDialogLayout.CodeLine.Removed -> palette.removed
                is AgentDialogLayout.CodeLine.Plain -> Color.Transparent
            }
            Text(
                // Spaces that don't break: a long line wraps where the card ends, not at
                // its last space. An empty line keeps its height.
                line.text.ifEmpty { " " }.replace(' ', ' '),
                style = style,
                color = palette.ink,
                modifier = Modifier
                    .fillMaxWidth()
                    .background(tint)
                    .padding(horizontal = 10.dp, vertical = 1.dp),
            )
        }
    }
}

/**
 * One of the dialog's choices: its digit (or box), its label, the words under
 * it, and the key the terminal names for it. The row Enter would pick is
 * tinted; a row held down darkens. Tagged as the digit's key was, so what
 * found the key finds the row.
 */
@Composable
private fun DialogChoiceRow(choice: AgentDialogLayout.Choice, palette: DialogPalette, enabled: Boolean, onClick: () -> Unit) {
    val type = MaterialTheme.typography
    val interaction = remember { MutableInteractionSource() }
    val held by interaction.collectIsPressedAsState()
    val background = when {
        choice.marked && held -> palette.markedPressed
        choice.marked -> palette.marked
        held -> palette.pressed
        else -> Color.Transparent
    }
    val words = listOfNotNull(choice.label, choice.note, choice.detail).joinToString(", ")
    val checked = choice.checked
    val press = if (checked != null) {
        Modifier.toggleable(
            value = checked, interactionSource = interaction, indication = null, enabled = enabled,
            role = Role.Checkbox, onValueChange = { onClick() },
        )
    } else {
        Modifier.clickable(interactionSource = interaction, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
    }
    Box(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .background(background)
            .then(press)
            // One element for TalkBack, as the row is for VoiceOver: its words, not
            // its digit, label and chip read one by one. The tag goes in the same
            // block: clearing drops the semantics of modifiers after it.
            .clearAndSetSemantics {
                contentDescription = words
                testTag = choice.key?.let { "xfiles_agent_key_$it" } ?: "xfiles_agent_choice_${choice.position}"
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            Modifier
                .alpha(if (enabled) 1f else 0.45f)
                .padding(start = 14.dp, end = 12.dp, top = 11.dp, bottom = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            ChoiceBadge(choice, palette)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(choice.label, style = type.bodyLarge, color = if (choice.marked) palette.accent else palette.ink)
                for (under in listOfNotNull(choice.note, choice.detail)) {
                    Text(under, style = type.bodySmall, color = palette.secondaryInk)
                }
            }
            choice.hint?.let { hint ->
                Text(
                    hint,
                    style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 11.sp, fontWeight = FontWeight.Medium),
                    color = palette.secondaryInk,
                    maxLines = 1,
                    modifier = Modifier
                        .clip(RoundedCornerShape(5.dp))
                        .background(palette.chip)
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
        }
    }
}

/** The choice's digit in a disc, its box in a multi-select list, or › for an entry the arrows reach. */
@Composable
private fun ChoiceBadge(choice: AgentDialogLayout.Choice, palette: DialogPalette) {
    val checked = choice.checked
    if (checked != null) {
        Icon(
            if (checked) Icons.Filled.CheckBox else Icons.Outlined.CheckBoxOutlineBlank,
            contentDescription = null,
            tint = if (checked) palette.accent else palette.tertiaryInk,
            modifier = Modifier.size(24.dp),
        )
        return
    }
    Box(
        Modifier
            .size(24.dp)
            .clip(CircleShape)
            .background(if (choice.marked) palette.accent else palette.badge),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            choice.key ?: "›",
            style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"),
            color = if (choice.marked) Color.White else palette.secondaryInk,
            maxLines = 1,
        )
    }
}
