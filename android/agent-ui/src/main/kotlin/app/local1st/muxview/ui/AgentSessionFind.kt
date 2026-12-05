package app.local1st.muxview.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.KeyboardArrowUp
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.transcript.TranscriptSearch

/**
 * What Find marks in one row: every match of [query], and the occurrence
 * [current] strongest when the row holds the match shown. Mirrors
 * `TranscriptView.highlighted` on iOS.
 */
internal data class RowFind(
    val query: String,
    val current: Int?,
    /** Given to the row that holds the match shown, to scroll the match itself into view. */
    val requester: BringIntoViewRequester? = null,
    /** Where the match shown sits in the row's text, once it is laid out. */
    val onMatchRect: ((Rect) -> Unit)? = null,
) {
    val holdsCurrent: Boolean get() = current != null
}

/**
 * A row's text with Find's marks. The row that holds the match shown shows
 * all of its lines, so the match is never cut off.
 */
@Composable
internal fun FoundText(
    text: AnnotatedString,
    find: RowFind?,
    modifier: Modifier = Modifier,
    style: TextStyle = LocalTextStyle.current,
    color: Color = Color.Unspecified,
    fontFamily: FontFamily? = null,
    fontSize: TextUnit = TextUnit.Unspecified,
    fontWeight: FontWeight? = null,
    textAlign: TextAlign? = null,
    maxLines: Int = Int.MAX_VALUE,
    overflow: TextOverflow = TextOverflow.Clip,
    /** Whether the text runs past [maxLines], each time it is laid out. */
    onOverflow: ((Boolean) -> Unit)? = null,
) {
    val ranges = remember(text, find?.query) { find?.query?.let { TranscriptSearch.ranges(it, text.text) }.orEmpty() }
    val current = find?.current?.let { if (ranges.isEmpty()) null else ranges[minOf(it, ranges.size - 1)] }
    // Find's marks: all matches on a light tint, the one shown strongest, as Find
    // in Safari marks them; in theme colours that keep the words readable in both themes.
    val match = MaterialTheme.colorScheme.tertiaryContainer
    val onMatch = MaterialTheme.colorScheme.onTertiaryContainer
    val shownMatch = MaterialTheme.colorScheme.tertiary
    val onShownMatch = MaterialTheme.colorScheme.onTertiary
    val shown = if (ranges.isEmpty()) {
        text
    } else {
        buildAnnotatedString {
            append(text)
            for (range in ranges) addStyle(SpanStyle(background = match, color = onMatch), range.first, range.last + 1)
            current?.let { addStyle(SpanStyle(background = shownMatch, color = onShownMatch), it.first, it.last + 1) }
        }
    }
    val holdsCurrent = find?.holdsCurrent == true
    val requester = find?.requester?.takeIf { holdsCurrent }
    Text(
        shown,
        modifier = if (requester != null) modifier.bringIntoViewRequester(requester) else modifier,
        style = style,
        color = color,
        fontFamily = fontFamily,
        fontSize = fontSize,
        fontWeight = fontWeight,
        textAlign = textAlign,
        maxLines = if (holdsCurrent) Int.MAX_VALUE else maxLines,
        overflow = overflow,
        onTextLayout = { layout ->
            onOverflow?.invoke(layout.hasVisualOverflow)
            val range = current ?: return@Text
            if (!holdsCurrent || range.last >= layout.layoutInput.text.length) return@Text
            find.onMatchRect?.invoke(layout.getPathForRange(range.first, range.last + 1).getBounds())
        },
    )
}

/**
 * Find in the conversation, Safari style, where the message field is: the
 * field and how many it found, the way to the matches before (older, up the
 * conversation) and after, and the way out.
 */
@Composable
internal fun AgentFindBar(
    query: TextFieldValue,
    onQuery: (TextFieldValue) -> Unit,
    /** The match shown, from 1, and how many there are; null with none. */
    position: Pair<Int, Int>?,
    focusRequester: FocusRequester,
    onSearch: () -> Unit,
    onStep: (Int) -> Unit,
    onDone: () -> Unit,
    /** Earlier stretches of the log are being read for a match. */
    searchingEarlier: Boolean = false,
    /** The log goes back further than what was read: up from the oldest match reads on. */
    hasEarlier: Boolean = false,
) {
    val count = when {
        searchingEarlier -> stringResource(R.string.agent_find_earlier)
        position != null -> stringResource(R.string.agent_find_count, position.first, position.second)
        query.text.isNotBlank() -> stringResource(R.string.agent_find_none)
        else -> null
    }
    val canStep = (position?.second ?: 0) > 1
    Row(
        Modifier.fillMaxWidth().testTag("xfiles_agent_find_bar"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        OutlinedTextField(
            value = query,
            onValueChange = onQuery,
            singleLine = true,
            shape = RoundedCornerShape(28.dp),
            placeholder = { Text(stringResource(R.string.agent_find_placeholder)) },
            leadingIcon = { Icon(Icons.Outlined.Search, contentDescription = null) },
            trailingIcon = count?.let {
                {
                    Text(
                        it,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        modifier = Modifier.padding(end = 14.dp).testTag("xfiles_agent_find_count"),
                    )
                }
            },
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.None,
                autoCorrectEnabled = false,
                imeAction = ImeAction.Search,
            ),
            keyboardActions = KeyboardActions(onSearch = { onSearch() }),
            modifier = Modifier.weight(1f).focusRequester(focusRequester).testTag("xfiles_agent_find_field"),
        )
        // Older matches are up the conversation, newer ones down.
        TooltipIconButton(
            stringResource(R.string.agent_find_previous),
            Icons.Outlined.KeyboardArrowUp,
            enabled = canStep || (hasEarlier && position != null),
            modifier = Modifier.testTag("xfiles_agent_find_previous"),
        ) { onStep(-1) }
        TooltipIconButton(
            stringResource(R.string.agent_find_next),
            Icons.Outlined.KeyboardArrowDown,
            enabled = canStep,
            modifier = Modifier.testTag("xfiles_agent_find_next"),
        ) { onStep(1) }
        TooltipIconButton(
            stringResource(R.string.agent_close),
            Icons.Outlined.Close,
            modifier = Modifier.testTag("xfiles_agent_find_done"),
            onClick = onDone,
        )
    }
}
