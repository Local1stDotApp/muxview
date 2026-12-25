package app.local1st.muxview.agent

import app.local1st.muxview.ffi.FfiAgentHome
import app.local1st.muxview.ffi.AgentDocumentKind as FfiAgentDocumentKind
import app.local1st.muxview.ffi.AgentDocumentSummary as FfiAgentDocumentSummary
import app.local1st.muxview.ffi.AgentStartOptions as FfiAgentStartOptions
import app.local1st.muxview.ffi.CodexModel as FfiCodexModel
import app.local1st.muxview.ffi.CodexModelCatalog as FfiCodexModelCatalog

// The settings records as they cross to the Rust core and back.

internal fun AgentHome.toFfi(): FfiAgentHome = FfiAgentHome(kind.toFfi(), path, binaryInstalled)

internal fun AgentDocumentKind.toFfi(): FfiAgentDocumentKind = when (this) {
    AgentDocumentKind.SKILL -> FfiAgentDocumentKind.SKILL
    AgentDocumentKind.SUBAGENT -> FfiAgentDocumentKind.SUBAGENT
    AgentDocumentKind.COMMAND -> FfiAgentDocumentKind.COMMAND
    AgentDocumentKind.MEMORY -> FfiAgentDocumentKind.MEMORY
    AgentDocumentKind.RULE -> FfiAgentDocumentKind.RULE
}

internal fun FfiAgentDocumentKind.toKind(): AgentDocumentKind = when (this) {
    FfiAgentDocumentKind.SKILL -> AgentDocumentKind.SKILL
    FfiAgentDocumentKind.SUBAGENT -> AgentDocumentKind.SUBAGENT
    FfiAgentDocumentKind.COMMAND -> AgentDocumentKind.COMMAND
    FfiAgentDocumentKind.MEMORY -> AgentDocumentKind.MEMORY
    FfiAgentDocumentKind.RULE -> AgentDocumentKind.RULE
}

internal fun AgentDocumentSummary.toFfi() =
    FfiAgentDocumentSummary(kind.toFfi(), path, name, description, excerpt, readOnly, group)

internal fun FfiAgentDocumentSummary.toSummary() =
    AgentDocumentSummary(kind.toKind(), path, name, description, excerpt, readOnly, group)

internal fun AgentStartOptions.toFfi() = FfiAgentStartOptions(mode, effort, model, ultracode)

internal fun FfiAgentStartOptions.toOptions() = AgentStartOptions(mode, effort, model, ultracode)

internal fun CodexModel.toFfi() = FfiCodexModel(slug, displayName, summary, efforts, defaultEffort, listed)

internal fun FfiCodexModel.toModel() = CodexModel(slug, displayName, summary, efforts, defaultEffort, listed)

internal fun CodexModelCatalog.toFfi() = FfiCodexModelCatalog(models.map { it.toFfi() })

internal fun FfiCodexModelCatalog.toCatalog() = CodexModelCatalog(models.map { it.toModel() })
