# Muxview

给终端复用器里的编程 agent 做的原生界面和 Web 界面。

Muxview 把编程 agent 的会话显示成对话，你可以在手机、浏览器或聊天软件里跟进和回复。它只读取本来就有的东西：agent 自己的会话日志，以及复用器报告的 agent 所在窗格的状态。agent 一直在你的复用器里运行，就是你在桌前用的那个 CLI。Muxview 像你在键盘前那样启动它、把你的话发给它、回应它弹出的对话框，不往对话里加任何东西。你可以随时在桌前和 Muxview 之间切换，也可以不再用 Muxview，agent 那边不受任何影响。

**状态：尚未正式发布。** 下面的客户端都在这个仓库里，其中 iOS 和 Android 的代码每天都在 [XFiles](https://xfiles.local1st.app) 的 agent 应用里使用（见[用 Muxview 做的应用](#用-muxview-做的应用)）。给其他 app 用的接口还可能变化。

## 支持什么

| | |
| --- | --- |
| 复用器 | [Herdr](https://github.com/herdrdev/herdr)（已验证 0.9.5）和 [herdr-core](https://github.com/herdrdev/herdr-core)（0.1.23），以后可能支持更多 |
| Agent | Claude Code（`~/.claude`）、Codex（`~/.codex`）、Grok Build（`~/.grok`）、Antigravity CLI（`~/.gemini/antigravity-cli`） |
| 主机 | 任何能通过 SSH 连上、装了复用器的机器。手机和 Web 客户端不在上面装任何东西；飞书 / Lark 桥接服务直接运行在主机上 |

## 客户端

| 客户端 | 目录 | 内容 |
| --- | --- | --- |
| iOS（UIKit） | `apple/` | 一个 Swift 包：核心（[`MuxviewCore`](apple/Sources/MuxviewCore)）和界面（[`MuxviewUI`](apple/Sources/MuxviewUI)），以及[示例 app](apple/Example/README.md) |
| Android（Jetpack Compose） | `android/` | 核心（[`agent-core`](android/agent-core)）、界面（[`agent-ui`](android/agent-ui)）、SSH（[`agent-ssh`](android/agent-ssh)）和[示例 app](android/example/README.md) |
| 飞书 / Lark 桥接服务 | [`feishu-bridge/`](feishu-bridge/README.md) | 用 Rust 写的服务，运行在 Herdr 所在的主机上 |
| Web（在 Docker 容器里运行） | [`web/`](web/README.md) | 通过 SSH 连接主机的 Rust 服务端，以及一个 TypeScript 页面：跟进、回复和继续会话 |

## 运行 Web 客户端

在运行 agent 的电脑上（macOS 或 Linux，需要 Docker）运行：

```bash
curl -fsSL https://raw.githubusercontent.com/Local1stDotApp/muxview/main/web/install.sh | sh
```

安装脚本直接运行已发布的镜像，不用自己编译。它会为这台电脑配好 Muxview，最后给出页面地址和登录令牌。如果这台电脑上还没有 Herdr，它会问你要不要装；如果还没有任何编程 agent，它会让你选要装哪些（Claude Code、Codex、Grok Build、Antigravity CLI）。它们直接装在这台电脑上（不在 Docker 里），各用各自的官方安装脚本，装好后你只需登录各个 agent。它自己的文件都放在 `~/.muxview` 里，每一步之前都会先问你；agent 的安装脚本可能还会在你的 shell 启动文件里加几行。安装的每一步、手动配置的方法，以及怎样用 Tailscale [在手机上打开页面](web/README.md#use-it-from-elsewhere)，见 [`web/README.md`](web/README.md#run-it)（英文）。

## 用 Muxview 做的应用

[XFiles](https://xfiles.local1st.app) 是 iPhone、iPad 和 Android 上的双栏文件管理器。XFiles Pro（iOS 上通过 App 内购买开通，Android 上是单独的 Pro 应用）把你服务器上编程 agent 的文件夹（`~/.claude`、`~/.codex` 等）当作应用打开，在里面跟进、回复和继续 Herdr 或 herdr-core 里运行的会话。这些应用就是用 Muxview 的 iOS 和 Android 代码做的。Muxview 最初是 XFiles 的一部分，XFiles 每天都在用它。

[App Store](https://apps.apple.com/app/id6796674895) · [Google Play（XFiles Pro）](https://play.google.com/store/apps/details?id=app.local1st.files.pro)

## 工作方式

- **历史记录**来自 agent 自己的文件：Claude Code 和 Codex 的会话日志，Grok Build 和 Antigravity CLI 的记录。区分人说的话和 CLI 插入文字的规则，以及每个客户端都要通过的样本，都在 [`spec/transcripts`](spec/transcripts/README.md)。
- **实时部分**通过复用器完成：有哪些 agent 在跑、在做什么，它们的屏幕（用来读取从不进日志的对话框和“工作中”那一行），发消息，按对话框的按键，开始或继续会话。Herdr 用它的 CLI（`herdr agent list|read|prompt|send-keys|start`）；herdr-core 用 `hc` 和 agent 通过 OSC 7501 报告的状态。
- **手机客户端和 Web 服务端**通过 SSH 的 exec 通道执行同样的命令，飞书桥接服务直接在主机上执行。

## 在你的 app 里用 Android 界面

`agent-ui` 是用 Compose 写成的整个 agent 应用：会话列表，带对话框和输入框的单个会话，新建会话，以及设置页（指令、记忆、技能、子 agent、插件、模型、权限）。你的 app 给它一个 agent 目录、一台服务器和一个 `AgentAppHost`：

```kotlin
val ssh = SshHost(id, name, address, port, SshLogin.Password(user, password), HostKeys.pinned(fingerprint))
val remote = AgentRemote(ssh)
val home = remote.probe().first()          // 主机上的 agent 目录
AgentApp(home, remote, object : AgentAppHost {
    override val appName = "My App"         // 文案里提到 app 的地方用这个名字
    override val memory = AgentMemory.InMemory()
    override val files: AgentFiles = MyFiles(ssh, home.path)
    override fun close() = goBack()
})
```

宿主的可选部分（文件浏览器、终端、Herdr 安装指引）提供了才会出现对应的入口和菜单项；不提供时界面就不显示它们，agent 的文本文件改用界面自带的页面打开。[示例 app](android/example/README.md) 用三个文件就做了一个完整的宿主。

## 在你的 app 里用 iOS 界面

`MuxviewUI` 是用 UIKit 写成的同一个 agent 应用。把这个仓库作为 Swift 包加进来，再给界面一个 agent 目录和一个 `AgentAppHost`。其中的 `remote` 封装了你自己的 `AgentHost`，它通过 SSH 的 exec 通道执行命令：

```swift
import MuxviewCore
import MuxviewUI

final class MyAgentApp: AgentAppHost {
    let appName = "My App"                       // 文案里提到 app 的地方用这个名字
    let remote: AgentRemote?
    let memory: any AgentMemory = InMemoryAgentMemory()
    let files: any AgentFiles                    // 主机上 agent 的文本文件
    weak var presenter: UIViewController?

    init(remote: AgentRemote, files: any AgentFiles) {
        self.remote = remote
        self.files = files
    }

    func close() { presenter?.dismiss(animated: true) }
}

let remote = AgentRemote(host: myHost)            // 你的 AgentHost
let home = try remote.probe().first!              // 会阻塞：不要在主线程上调用
let app = MyAgentApp(remote: remote, files: MyFiles(myHost))
app.presenter = self
present(AgentApp.viewController(home: home, host: app), animated: true)
```

和 Android 一样，可选部分（`showFiles`、`openFile`、`openTerminal`、`keepSessions`）只有提供了才会出现对应的入口和菜单项。[示例 app](apple/Example/README.md) 是一个带 SSH 的完整宿主。Swift 包的 `MuxviewUI` product 里自带一份核心：如果你的 app 还把 `MuxviewCore` 链进了自己的某个 framework，就改为在项目里把 `apple/Sources/MuxviewUI` 编成一个 framework，这样核心只有一份。

## 原则

简单说：只读取和解析已有的东西；除非你要求，不改主机上的任何东西；只和真正的 CLI 打交道，不用无头模式，也不套壳；不给 agent 加任何上下文；终端显示的都要显示。完整版见 [PRINCIPLES.md](PRINCIPLES.md)。

## 不用账号也能试

[`fixtures/agent-host`](fixtures/agent-host) 会起一台一次性的 SSH 主机，里面有 Herdr、四种 agent 的虚构会话，以及不需要账号、也不联网的替身 CLI：

```bash
fixtures/agent-host/start.sh                 # 127.0.0.1:2223，用户 xfiles，密码 xfiles
```

Android 示例 app 在模拟器里用 `10.0.2.2:2223` 连它。

## 许可证

[Mozilla Public License 2.0](LICENSE)。Muxview 可以作为更大作品的一部分，以别的许可证发布，包括闭源；对 Muxview 自身文件的修改仍须遵循 MPL。

## 商标

Claude Code、Codex、Grok、Antigravity 和 Herdr 是各自所有者的产品名。Muxview 与 Anthropic、OpenAI、xAI、Google 和 Herdr 项目都没有关联，也未获其背书，使用这些名字只是为了说明支持什么。客户端显示的 agent 标志，是按该 CLI 自己在终端里打印的字符重新画出来的，不附带任何标志图片文件。
