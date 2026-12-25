package app.local1st.muxview.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Error
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProgressIndicatorDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.local1st.muxview.agent.AgentConversation.Background
import app.local1st.muxview.agent.AgentConversation.Background.Claude.Workflow

/** One row of what the agent still runs in the background. */
internal data class BackgroundRow(
    /** Stays the same while the row's words change, so its bar goes on from where it was. */
    val key: String,
    val text: String,
    /** Has a bar under its words. */
    val workflow: Workflow? = null,
    /** What a screen reader says: the words, and what a workflow shows only by its colour and mark. */
    val spoken: String = text,
)

/**
 * The rows for [work], in the order they show: Claude Code's agents, how many more its own list
 * keeps out of sight, its workflows, its shell commands. [string] looks up one of this module's
 * strings and fills in the count.
 */
internal fun backgroundRows(work: Background, string: (id: Int, count: Int?) -> String): List<BackgroundRow> {
    fun joined(vararg parts: String) = parts.filter { it.isNotEmpty() }.joinToString(" · ")
    return when (work) {
        is Background.Codex -> {
            // Codex's line over its box: "1 background terminal running". Its
            // `/ps` names them; sent from here, its list is read off the screen.
            val count = string(R.string.agent_background_shells, work.shells)
            work.commands?.let { listOf(BackgroundRow("shells", count + " · " + it.joinToString(", "))) }
                ?: listOf(BackgroundRow("shells", count), BackgroundRow("hint", string(R.string.agent_codex_background_hint, null)))
        }
        is Background.Claude -> buildList {
            work.agents.forEachIndexed { index, agent ->
                add(BackgroundRow("agent $index", joined(agent.name, agent.activity, agent.stats)))
            }
            if (work.moreAgents > 0) add(BackgroundRow("more", string(R.string.agent_background_more_agents, work.moreAgents)))
            // Two runs of one script have the same name.
            val named = HashMap<String, Int>()
            for (workflow in work.workflows) {
                val nth = named.merge(workflow.name, 1, Int::plus)
                val state = when (workflow.state) {
                    Workflow.State.RUNNING -> ""
                    Workflow.State.COMPLETED -> string(R.string.agent_finished, null)
                    Workflow.State.FAILED -> string(R.string.agent_background_trouble, null)
                }
                add(
                    BackgroundRow(
                        key = "workflow $nth ${workflow.name}",
                        text = joined(workflow.name, workflow.stats),
                        workflow = workflow,
                        spoken = joined(workflow.name, state, workflow.stats),
                    ),
                )
            }
            if (work.shells > 0) {
                add(BackgroundRow("shells", joined(string(R.string.agent_background_shells, work.shells), work.titles.joinToString(", "))))
            }
        }
    }
}

/**
 * What the agent still runs in the background, under the conversation, as
 * Claude Code lists it under its footer: a heading, then a row each.
 */
@Composable
internal fun BackgroundWork(rows: List<BackgroundRow>) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val heading = stringResource(R.string.agent_background)
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 10.dp)
            .testTag("xfiles_agent_background")
            // Read as one: the heading, then each row.
            .semantics(mergeDescendants = true) { contentDescription = (listOf(heading) + rows.map { it.spoken }).joinToString(", ") },
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(heading, silent, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold, color = meta)
        rows.forEach { row ->
            // A row that comes or goes above a workflow's leaves its bar as it is.
            key(row.key) {
                if (row.workflow != null) WorkflowRow(row.text, row.workflow)
                else Text(row.text, silent, style = MaterialTheme.typography.bodySmall, color = meta)
            }
        }
    }
}

/** On the parts whose words the block's own description says already. */
private val silent = Modifier.semantics { hideFromAccessibility() }

/**
 * A workflow: its words, and a bar for how far it has got. One that ended, or
 * in which something failed, has a mark after its words as well, so that
 * colour alone doesn't tell.
 */
@Composable
private fun WorkflowRow(text: String, workflow: Workflow) {
    val colors = MaterialTheme.colorScheme
    val tint = when (workflow.state) {
        Workflow.State.RUNNING -> colors.primary
        Workflow.State.COMPLETED -> if (colors.surface.luminance() < 0.5f) FinishedInDark else FinishedInLight
        Workflow.State.FAILED -> colors.error
    }
    val mark = when (workflow.state) {
        Workflow.State.RUNNING -> null
        Workflow.State.COMPLETED -> Icons.Filled.CheckCircle
        Workflow.State.FAILED -> Icons.Filled.Error
    }
    val progress by animateFloatAsState(workflow.percent / 100f, ProgressIndicatorDefaults.ProgressAnimationSpec, label = "workflow")
    Column(
        Modifier.padding(bottom = 4.dp).testTag("xfiles_agent_workflow"),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(
            buildAnnotatedString {
                append(text)
                if (mark != null) {
                    // The space doesn't break: a line that wraps never starts with the mark alone.
                    append('\u00A0')
                    appendInlineContent(MARK)
                }
            },
            silent,
            style = MaterialTheme.typography.bodySmall,
            color = colors.onSurfaceVariant,
            inlineContent = if (mark == null) emptyMap() else mapOf(
                MARK to InlineTextContent(Placeholder(14.sp, 14.sp, PlaceholderVerticalAlign.TextCenter)) {
                    Icon(mark, contentDescription = null, tint = tint, modifier = Modifier.fillMaxSize())
                },
            ),
        )
        LinearProgressIndicator(
            progress = { progress },
            // As wide as the words may be, but not across a tablet.
            modifier = silent.widthIn(max = 280.dp).fillMaxWidth(),
            color = tint,
        )
    }
}

private const val MARK = "mark"

/** Something that went well: the theme has a colour for an error, none for this. */
private val FinishedInLight = Color(0xFF2E7D32)
private val FinishedInDark = Color(0xFF81C995)
