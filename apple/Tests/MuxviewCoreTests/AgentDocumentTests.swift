import XCTest
@testable import MuxviewCore

final class AgentDocumentTests: XCTestCase {
    private let skill = """
    ---
    name: release-notes
    description: Draft release notes from the commits since the last tag.
    allowed-tools: Bash(git log:*)
    metadata:
      owner: dev
      tags: [notes, git]
    ---

    # Release notes

    List user-visible changes only.
    """

    func testReadsTheKeysAFormShowsAndKeepsTheRest() {
        let document = AgentFrontmatterDocument(text: skill)
        XCTAssertEqual(document.value("name"), "release-notes")
        XCTAssertEqual(document.value("description"), "Draft release notes from the commits since the last tag.")
        XCTAssertEqual(document.value("allowed-tools"), "Bash(git log:*)")
        XCTAssertNil(document.value("metadata"), "A map is not a single value")
        XCTAssertNil(document.value("license"))
        XCTAssertEqual(document.gap, "\n")
        XCTAssertEqual(document.body, "# Release notes\n\nList user-visible changes only.", "The form starts at the text")
        XCTAssertEqual(document.text, skill, "Reading and writing back changes nothing")
    }

    func testTheBlankLinesAfterTheFrontMatterAreKeptOutOfTheForm() {
        var crlf = AgentFrontmatterDocument(text: "---\r\nname: x\r\n---\r\n\r\nBody\r\n")
        XCTAssertEqual(crlf.gap, "\r\n")
        XCTAssertEqual(crlf.body, "Body\r\n")
        crlf.body = "New\r\n"
        XCTAssertEqual(crlf.text, "---\r\nname: x\r\n---\r\n\r\nNew\r\n")

        let blank = AgentFrontmatterDocument(text: "---\nname: x\n---\n\n")
        XCTAssertEqual(blank.gap, "\n")
        XCTAssertEqual(blank.body, "")
        XCTAssertEqual(blank.text, "---\nname: x\n---\n\n")

        let indented = AgentFrontmatterDocument(text: "---\nname: x\n---\n \t\n    code\n")
        XCTAssertEqual(indented.gap, " \t\n")
        XCTAssertEqual(indented.body, "    code\n", "A line's own indent stays")

        let plain = AgentFrontmatterDocument(text: "\n\nA note.\n")
        XCTAssertNil(plain.header)
        XCTAssertEqual(plain.gap, "\n\n")
        XCTAssertEqual(plain.body, "A note.\n")
        XCTAssertEqual(plain.text, "\n\nA note.\n")

        XCTAssertEqual(AgentDocuments.newText(kind: .skill, name: "x", description: "d", body: ""), "---\nname: x\ndescription: d\n---\n")
    }

    func testEditingTheDescriptionTouchesOnlyItsLine() {
        var document = AgentFrontmatterDocument(text: skill)
        document.set("description", to: "Use when: the user asks for notes")
        document.body = "New text.\n"
        let text = document.text
        XCTAssertTrue(text.contains("description: \"Use when: the user asks for notes\"\n"), text)
        XCTAssertTrue(text.contains("allowed-tools: Bash(git log:*)\nmetadata:\n  owner: dev\n  tags: [notes, git]\n---\n\nNew text.\n"), text)
        XCTAssertEqual(AgentFrontmatterDocument(text: text).value("description"), "Use when: the user asks for notes")
    }

    func testMultiLineValuesAreReadAndReplacedWhole() {
        let text = """
        ---
        name: pdf
        description: >
          Use this skill whenever the user
          wants to do anything with PDFs.

          Not for images.
        license: MIT
        ---
        Body
        """
        var document = AgentFrontmatterDocument(text: text)
        XCTAssertEqual(document.value("description"), "Use this skill whenever the user wants to do anything with PDFs.\nNot for images.")
        XCTAssertEqual(document.value("license"), "MIT")
        document.set("description", to: "Short")
        XCTAssertEqual(document.header, ["name: pdf", "description: Short", "license: MIT"])

        let literal = AgentFrontmatterDocument(text: "---\ndescription: |\n  one\n  two\nname: x\n---\n")
        XCTAssertEqual(literal.value("description"), "one\ntwo")
        let plainWrapped = AgentFrontmatterDocument(text: "---\ndescription: Use this skill\n  when asked\n---\n")
        XCTAssertEqual(plainWrapped.value("description"), "Use this skill when asked")
        let quoted = AgentFrontmatterDocument(text: "---\nname: 'it''s'\ndescription: \"tab\\there \\\"q\\\" \\u00e9\"\n---\n")
        XCTAssertEqual(quoted.value("name"), "it's")
        XCTAssertEqual(quoted.value("description"), "tab\there \"q\" é")
        let list = AgentFrontmatterDocument(text: "---\ntools:\n  - Read\n  - Grep\n---\n")
        XCTAssertNil(list.value("tools"))
    }

    func testValuesAreQuotedOnlyWhenYamlNeedsIt() {
        XCTAssertEqual(AgentFrontmatterDocument.encode("release-notes"), "release-notes")
        XCTAssertEqual(AgentFrontmatterDocument.encode("Draft notes, then stop."), "Draft notes, then stop.")
        XCTAssertEqual(AgentFrontmatterDocument.encode("Use when: asked"), "\"Use when: asked\"")
        XCTAssertEqual(AgentFrontmatterDocument.encode("- starts like a list"), "\"- starts like a list\"")
        XCTAssertEqual(AgentFrontmatterDocument.encode("yes"), "\"yes\"")
        XCTAssertEqual(AgentFrontmatterDocument.encode("42"), "\"42\"")
        XCTAssertEqual(AgentFrontmatterDocument.encode("two\nlines \"q\""), "\"two\\nlines \\\"q\\\"\"")
        XCTAssertEqual(AgentFrontmatterDocument.encode(""), "\"\"")
        XCTAssertEqual(AgentFrontmatterDocument.encode("修复登录"), "修复登录")
    }

    func testAFileWithoutFrontMatterGetsOneWhenAKeyIsSet() {
        var document = AgentFrontmatterDocument(text: "Just text\n")
        XCTAssertNil(document.header)
        XCTAssertNil(document.value("name"))
        document.set("description", to: "Added")
        document.set("name", to: "first")
        XCTAssertEqual(document.text, "---\nname: first\ndescription: Added\n---\nJust text\n")
        // An unclosed fence is text, not front matter.
        XCTAssertNil(AgentFrontmatterDocument(text: "---\nname: x\nno closing fence").header)
    }

    func testCRLFFilesStayCRLF() {
        var document = AgentFrontmatterDocument(text: "---\r\nname: x\r\n---\r\nBody\r\n")
        XCTAssertEqual(document.value("name"), "x")
        document.set("description", to: "d")
        XCTAssertEqual(document.text, "---\r\nname: x\r\ndescription: d\r\n---\r\nBody\r\n")
    }

    func testRemovingAKeyDropsItsContinuationLines() {
        var document = AgentFrontmatterDocument(text: "---\nname: x\ndescription: >\n  long\n  text\nmodel: opus\n---\n")
        document.set("description", to: nil)
        XCTAssertEqual(document.header, ["name: x", "model: opus"])
    }

    // MARK: - Lists

    private let home = AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true)

    func testListsSkillsWithSyncedOnesLastAndReadOnly() {
        let output = """
        xf-doc /home/dev/.claude/skills/synced/acct_user/pdf/SKILL.md
        name: pdf
        description: Use this skill whenever the user wants to do anything with PDF files.
        xf-body
        # PDF Processing Guide

        xf-end
        xf-doc /home/dev/.claude/skills/release-notes/SKILL.md
        name: release-notes
        description: Draft release notes from commits
        xf-body
        List user-visible changes only.

        xf-end
        xf-doc /home/dev/.claude/skills/untitled/SKILL.md
        xf-body
        # Checklist
        Run the tests.

        xf-end
        xf-done
        """
        let items = AgentDocuments.parseList(output, kind: .skill, home: home)
        XCTAssertEqual(items?.map(\.name), ["release-notes", "untitled", "pdf"])
        XCTAssertEqual(items?.map(\.readOnly), [false, false, true])
        XCTAssertEqual(items?[0].description, "Draft release notes from commits")
        XCTAssertEqual(items?[1].excerpt, "Checklist", "A heading is shown without its marks")
        XCTAssertEqual(items?[0].itemPath, "/home/dev/.claude/skills/release-notes")
        XCTAssertNil(AgentDocuments.parseList("xf-doc /x/SKILL.md\nname: a\n", kind: .skill, home: home), "Cut off output is not an empty list")
    }

    func testListsMemoryNotesByProjectWithoutTheIndex() {
        let output = """
        xf-doc /home/dev/.claude/projects/-home-dev-code-atlas/memory/MEMORY.md
        xf-body
        - [Tile cache](tile-cache.md)
        xf-end
        xf-doc /home/dev/.claude/projects/-home-dev-code-atlas/memory/tile-cache.md
        type: project
        xf-body
        The tile cache is capped at 200 MB.
        xf-end
        xf-done
        """
        let items = AgentDocuments.parseList(output, kind: .memory, home: home)
        XCTAssertEqual(items?.count, 1)
        XCTAssertEqual(items?.first?.name, "tile-cache")
        XCTAssertEqual(items?.first?.group, "-home-dev-code-atlas")
        XCTAssertEqual(items?.first?.excerpt, "The tile cache is capped at 200 MB.")
    }

    func testCommandsAreNamedAfterTheirFileWithNamespaces() {
        let output = """
        xf-doc /home/dev/.claude/commands/frontend/component.md
        description: Make a component
        xf-body
        xf-end
        xf-doc /home/dev/.claude/commands/review.md
        xf-body
        Review the diff.
        xf-end
        xf-done
        """
        let items = AgentDocuments.parseList(output, kind: .command, home: home)
        XCTAssertEqual(items?.map(\.name), ["review", "frontend:component"])
        XCTAssertEqual(items?.last?.group, "frontend")
    }

    func testListCommandsReadFrontMatterOnlyAndQuoteTheFolder() {
        let odd = AgentHome(kind: .claude, path: "/home/o'neil/.claude", binaryInstalled: true)
        let command = AgentDocuments.listCommand(kind: .skill, home: odd)
        XCTAssertTrue(command.hasPrefix("exec /bin/sh -c '"), command)
        XCTAssertTrue(command.contains("synced/*/*/SKILL.md"))
        XCTAssertTrue(command.contains("head -c 8192"))
        XCTAssertTrue(command.contains("echo xf-done"))
        print("XFCMD skills: \(AgentDocuments.listCommand(kind: .skill, home: home))")
        print("XFCMD memory: \(AgentDocuments.listCommand(kind: .memory, home: home))")
        print("XFCMD subagents: \(AgentDocuments.listCommand(kind: .subagent, home: home))")
    }

    func testNamesForNewSkillsAndSubagents() {
        XCTAssertNil(AgentDocuments.nameProblem("release-notes", kind: .skill))
        XCTAssertEqual(AgentDocuments.nameProblem("", kind: .skill), "agent_name_required")
        XCTAssertEqual(AgentDocuments.nameProblem("Release Notes", kind: .skill), "agent_name_rule")
        XCTAssertEqual(AgentDocuments.nameProblem("-lead", kind: .subagent), "agent_name_rule")
        XCTAssertEqual(AgentDocuments.nameProblem(String(repeating: "a", count: 65), kind: .skill), "agent_name_rule")
        XCTAssertEqual(AgentDocuments.nameProblem("synced", kind: .skill), "agent_name_reserved")
        XCTAssertNil(AgentDocuments.nameProblem("synced", kind: .subagent))

        let location = AgentDocuments.newLocation(kind: .skill, home: home, name: "release-notes")
        XCTAssertEqual(location.folder, "/home/dev/.claude/skills/release-notes")
        XCTAssertEqual(location.file, "SKILL.md")
        XCTAssertEqual(AgentDocuments.newLocation(kind: .subagent, home: home, name: "reviewer").file, "reviewer.md")

        let text = AgentDocuments.newText(kind: .skill, name: "release-notes", description: "Draft notes: user-visible only", body: "List changes.")
        XCTAssertEqual(text, "---\nname: release-notes\ndescription: \"Draft notes: user-visible only\"\n---\n\nList changes.\n")
    }
}

final class AgentSetupTests: XCTestCase {
    func testTheSummaryCountsAndCarriesTheFiles() {
        let output = """
        xf-count skill 2
        xf-count synced 13
        xf-count subagent    1
        xf-count command 0
        xf-count rule 0
        xf-count memory 27
        xf-file settings
        {
          "model": "sonnet",
          "permissions": {"defaultMode": "acceptEdits"}
        }
        xf-file-end
        xf-none plugins
        xf-done
        """
        let summary = AgentSetupSummary.parse(output)
        XCTAssertEqual(summary?.count(.skill), 2)
        XCTAssertEqual(summary?.syncedSkills, 13)
        XCTAssertEqual(summary?.count(.subagent), 1, "BSD wc pads its number")
        XCTAssertEqual(summary?.count(.memory), 27)
        XCTAssertNil(summary?.installedPlugins)
        let settings = try? AgentClaudeSettings(settings: summary?.settings ?? Data())
        XCTAssertEqual(settings?.model, "sonnet")
        XCTAssertEqual(settings?.permissionMode, "acceptEdits")
        XCTAssertNil(AgentSetupSummary.parse("xf-count skill 2\n"))

        let claude = AgentSetupSummary.command(home: AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true))
        XCTAssertTrue(claude.contains("installed_plugins.json") && claude.contains("settings.json"))
        let codex = AgentSetupSummary.command(home: AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: true))
        XCTAssertTrue(codex.contains("config.toml") && !codex.contains("installed_plugins"))
        print("XFCMD setup claude: \(claude)")
        print("XFCMD setup codex: \(codex)")
    }

    func testTheModelPickerKeepsTheRestOfSettings() throws {
        let file = Data(#"{"model": "default", "theme": "dark", "temperature": 0.1, "enabledPlugins": {"a@m": true}}"#.utf8)
        let settings = try AgentClaudeSettings(settings: file)
        XCTAssertNil(settings.selectedModel, "default is the same as not set")
        XCTAssertEqual(settings.offeredModels, [nil, "opus", "sonnet", "haiku", "fable", "opusplan"])
        XCTAssertEqual(settings.enabledPlugins, ["a@m": true])

        let opus = try AgentClaudeSettings.applying(model: "opus", to: file)
        let text = String(decoding: opus, as: UTF8.self)
        XCTAssertTrue(text.contains("\"model\": \"opus\""), text)
        XCTAssertTrue(text.contains("\"temperature\": 0.1,"), text)
        XCTAssertTrue(text.contains("\"theme\": \"dark\""), text)
        let cleared = try AgentClaudeSettings.applying(model: nil, to: opus)
        XCTAssertNil(try AgentClaudeSettings(settings: cleared).model)

        let custom = try AgentClaudeSettings(settings: Data(#"{"model": "claude-opus-5-5"}"#.utf8))
        XCTAssertEqual(custom.offeredModels.last, "claude-opus-5-5")

        let off = try AgentClaudeSettings.applying(plugin: "a@m", enabled: false, to: file)
        XCTAssertEqual(try AgentClaudeSettings(settings: off).enabledPlugins, ["a@m": false])
        let added = try AgentClaudeSettings.applying(plugin: "b@m", enabled: true, to: Data())
        XCTAssertEqual(try AgentClaudeSettings(settings: added).enabledPlugins, ["b@m": true])
    }

    func testInstalledPluginsAreReadFromTheirRecord() {
        let record = Data(#"{"version": 2, "plugins": {"cloudflare@claude-plugins-official": [{"scope": "user"}], "a@local": []}}"#.utf8)
        XCTAssertEqual(AgentPlugins.installed(record), ["a@local", "cloudflare@claude-plugins-official"])
        XCTAssertEqual(AgentPlugins.split("cloudflare@claude-plugins-official").name, "cloudflare")
        XCTAssertEqual(AgentPlugins.split("cloudflare@claude-plugins-official").marketplace, "claude-plugins-official")
        XCTAssertNil(AgentPlugins.split("plain").marketplace)
        XCTAssertEqual(AgentPlugins.installed(Data("not json".utf8)), [])
    }

    func testCodexConfigEditsOnlyTopLevelKeys() {
        let config = """
        # My Codex setup
        model = "gpt-5.2-codex"
        approval_policy = 'on-request' # ask first

        [profiles.fast]
        model = "gpt-5.2-mini"

        [mcp_servers.docs]
        command = "npx"
        """
        XCTAssertEqual(CodexConfigToml.value("model", in: config), "gpt-5.2-codex")
        XCTAssertEqual(CodexConfigToml.value("approval_policy", in: config), "on-request")
        XCTAssertNil(CodexConfigToml.value("sandbox_mode", in: config))
        XCTAssertNil(CodexConfigToml.value("command", in: config), "Keys inside a table are not top level")

        let sandbox = CodexConfigToml.setting("sandbox_mode", to: "workspace-write", in: config)
        XCTAssertTrue(sandbox.contains("approval_policy = 'on-request' # ask first\nsandbox_mode = \"workspace-write\"\n\n[profiles.fast]\nmodel = \"gpt-5.2-mini\""), sandbox)
        let model = CodexConfigToml.setting("model", to: "gpt-5.2", in: sandbox)
        XCTAssertTrue(model.contains("model = \"gpt-5.2\"\n"))
        XCTAssertTrue(model.contains("[profiles.fast]\nmodel = \"gpt-5.2-mini\""), "A profile's model is left alone")
        let cleared = CodexConfigToml.setting("approval_policy", to: nil, in: model)
        XCTAssertFalse(cleared.contains("approval_policy"))
        XCTAssertTrue(cleared.contains("# My Codex setup\n"))

        XCTAssertEqual(CodexConfigToml.setting("model", to: "gpt-5.2", in: ""), "model = \"gpt-5.2\"\n")
        XCTAssertEqual(
            CodexConfigToml.setting("model", to: "a\"b", in: "[tui]\nnotifications = true\n"),
            "model = \"a\\\"b\"\n[tui]\nnotifications = true\n"
        )
        XCTAssertNil(CodexConfigToml.value("model", in: "model_provider = \"x\"\n"), "model_provider is not model")
        XCTAssertEqual(CodexConfigToml.value("model_provider", in: "model_provider = \"x\"\n"), "x")
    }

    func testCodexSettingsSetAnotherWayAreLeftToTheFile() {
        XCTAssertTrue(CodexConfigToml.editable("approval_policy", in: "model = \"x\"\n"), "missing: the form may add it")
        XCTAssertTrue(CodexConfigToml.editable("approval_policy", in: "approval_policy = \"never\"\n"))
        XCTAssertFalse(CodexConfigToml.editable("approval_policy", in: "approval_policy = { granular = { rules = true } }\n"))
        XCTAssertFalse(CodexConfigToml.editable("approval_policy", in: "model = \"x\"\n\n[approval_policy.granular]\nrules = true\n"))
        XCTAssertFalse(CodexConfigToml.editable("sandbox_mode", in: "default_permissions = \":workspace\"\n"), "default_permissions wins")
        XCTAssertTrue(CodexConfigToml.editable("sandbox_mode", in: "[sandbox_workspace_write]\nnetwork_access = true\n"))
        XCTAssertEqual(CodexConfigToml.approvalPolicies, ["on-request", "never"], "untrusted stops Codex from loading")

        let summary = AgentSetupSummary.parse("xf-count skill 1\nxf-override\nxf-none settings\nxf-done\n")
        XCTAssertEqual(summary?.codexOverride, true)
    }
}
