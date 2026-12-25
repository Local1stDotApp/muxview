import Foundation
import MuxviewFFI

// The settings records as they cross to the Rust core and back; the core's
// own types have the same names there, so they go by MuxviewFFI.

/// Runs a core call, throwing its failures as the app's own errors.
func settingsCall<T>(_ body: () throws -> T) throws -> T {
    do {
        return try body()
    } catch let error as FfiError {
        throw coreError(error)
    }
}

extension AgentHome {
    var ffi: FfiAgentHome { FfiAgentHome(kind: kind.ffi, path: path, binaryInstalled: binaryInstalled) }
}

extension AgentDocumentKind {
    init(_ kind: MuxviewFFI.AgentDocumentKind) {
        self = switch kind {
        case .skill: .skill
        case .subagent: .subagent
        case .command: .command
        case .memory: .memory
        case .rule: .rule
        }
    }

    var ffi: MuxviewFFI.AgentDocumentKind {
        switch self {
        case .skill: .skill
        case .subagent: .subagent
        case .command: .command
        case .memory: .memory
        case .rule: .rule
        }
    }
}

extension AgentDocumentSummary {
    init(_ summary: MuxviewFFI.AgentDocumentSummary) {
        self.init(
            kind: AgentDocumentKind(summary.kind), path: summary.path, name: summary.name,
            description: summary.description, excerpt: summary.excerpt,
            readOnly: summary.readOnly, group: summary.group
        )
    }

    var ffi: MuxviewFFI.AgentDocumentSummary {
        MuxviewFFI.AgentDocumentSummary(
            kind: kind.ffi, path: path, name: name, description: description,
            excerpt: excerpt, readOnly: readOnly, group: group
        )
    }
}

extension AgentPermissions {
    init(_ permissions: MuxviewFFI.AgentPermissions) {
        self.init(mode: permissions.mode, allow: permissions.allow, deny: permissions.deny)
    }

    var ffi: MuxviewFFI.AgentPermissions { MuxviewFFI.AgentPermissions(mode: mode, allow: allow, deny: deny) }
}

extension AgentStartOptions {
    init(_ options: MuxviewFFI.AgentStartOptions) {
        self.init(mode: options.mode, effort: options.effort, model: options.model, ultracode: options.ultracode)
    }

    var ffi: MuxviewFFI.AgentStartOptions {
        MuxviewFFI.AgentStartOptions(mode: mode, effort: effort, model: model, ultracode: ultracode)
    }
}

extension CodexModel {
    init(_ model: MuxviewFFI.CodexModel) {
        self.init(
            slug: model.slug, displayName: model.displayName, summary: model.summary,
            efforts: model.efforts, defaultEffort: model.defaultEffort, listed: model.listed
        )
    }

    var ffi: MuxviewFFI.CodexModel {
        MuxviewFFI.CodexModel(
            slug: slug, displayName: displayName, summary: summary,
            efforts: efforts, defaultEffort: defaultEffort, listed: listed
        )
    }
}

extension CodexModelCatalog {
    init(_ catalog: MuxviewFFI.CodexModelCatalog) {
        self.init(models: catalog.models.map(CodexModel.init))
    }

    var ffi: MuxviewFFI.CodexModelCatalog { MuxviewFFI.CodexModelCatalog(models: models.map(\.ffi)) }
}

extension CodexPlugin {
    init(_ plugin: MuxviewFFI.CodexPlugin) {
        self.init(
            name: plugin.name, displayName: plugin.displayName, summary: plugin.summary,
            version: plugin.version, marketplace: plugin.marketplace, folder: plugin.folder
        )
    }
}
