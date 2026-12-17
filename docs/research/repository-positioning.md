> The managed execution design has been superseded by [native Agents and file plans](../layers/layer-5-agent.md#plan-v1-and-v2).

# Maris GitHub 仓库更新方案：以 Agent Continuity 为核心（2026-12-15）

> **Approved and implemented 2026-12-15.** 本方案已获批准，并已在仓库文档中实施（README、`docs/guides/`、`docs/concepts/`、`docs/security-model.md`、两个文档索引、architecture、第三方许可证合规）。同日确定的三层定位取代了本文 §2.1 的一句话定义和 §3.2 的 README 草稿：Product 为 Agent Continuity Infrastructure，Architecture 为 Vendor-independent Agent Governance Plane，Vision 为 Personal Distributed Intelligence Infrastructure。现行文案以 `README.md` 和 `docs/concepts/agent-continuity.md` 为准。Maris 的 LICENSE 仍未决定，第 7 节的选项依然有效；下一正式版本定为 Maris 2.1 — Agent Continuity。以下正文保持审阅时的原样，只有 §9.2 第 5 项按实施时的核对结果作了更正。

Status (as reviewed): **proposal, not approved.** 本阶段只提交方案：不添加 LICENSE，不创建 Release，不修改产品实现，不提交或推送任何改动。代码基线 `3b6c8b4`。

本文所有能力陈述都对照了仓库中的 CHANGELOG、`docs/development.md`、`docs/layers/layer-5-agent.md`、`docs/research/continuity-redesign.md`、`docs/research/mobile-product-definition.md` §11 和源码中的开关（`COMPANIONS`、`ADDING_BRIDGE_DEVICES`）。凡是不能从仓库得出的判断，都标为 **[判断]**。

---

## 0. 结论摘要

1. **产品定义改为 Agent Continuity。** 让任务在不同 AI 厂商、不同 Native Agent、不同会话、不同设备之间接力并持续执行。跨设备执行、多 Agent 协作、移动 Companion 都是建立在这个核心上的能力。
2. **有一个必须正视的事实：核心能力还没有进入任何正式 Release。** 最新的 Release 仍是 Pastey 2.0.0（2026-10-29）。Sources、Continue with…、在另一台设备上运行 Claude Code、跨厂商接力，都只在 `main` 的 `Unreleased` 里；确定性测试已通过，物理验收未完成。所以新的 README 必须逐项标出状态，否则就是把未发布的能力当成已发布在宣传。
3. **建议的上线顺序：**元数据和 README 可以先上（带状态标签）。等 Maris 的首个 Release 完成物理验收后再正式发布，并与 Demo、对外宣传同步推出。
4. **LICENSE 本阶段不添加。**第 7 节列出各选项及其影响，由你决定。目前代码只有一位作者，现在选择或更换许可证的成本最低。

---

## 1. 能力分级（全文统一使用）

| 标签 | 含义 | 判定依据 |
|---|---|---|
| **Released** | 包含在已发布的安装包里 | 进入了某个 GitHub Release（目前只有 Pastey 2.0.0） |
| **On main** | 已在 `main` 实现，尚未发布 | CHANGELOG `Unreleased`；写明确定性测试和物理验收各自的状态 |
| **Built, off** | 已实现，但在产品中由开关关闭 | 源码常量为 `false` |
| **In development** | 正在构建，尚不可用 | 研究文档中的实现状态 |
| **Design direction** | 远期设计目标，没有对应实现 | 架构文档中的方向性表述 |

### 1.1 当前能力清单

| 能力 | 状态 | 证据与边界 |
|---|---|---|
| 设备配对（SPAKE2 一次性码）、身份密钥固定、带认证的重连 | **Released**（2.0.0） | 2.0.0 Release 中的物理测试记录 |
| 在另一台设备上运行 Codex：Accept / Deny、Full Access、Stop、Reconcile | **Released**（2.0.0） | Mac ↔ Windows 物理测试，含跨网络场景 |
| 跨互联网的 Bridge（直连打洞，失败时走中继） | **Released**（2.0.0），默认关闭 | 物理测试通过；吞吐量偏低（约 0.4 MB/s 热点、约 1 MiB/s 经 n0 中继） |
| 按 Bridge 共享工作区，只读查看另一台设备上的会话 | **Released**（2.0.0） | 远程读取会话**未做物理验证**（2.0.0 已知限制中写明） |
| 工作区迁移、结果 Return 与 Apply、冲突保留 | **Released**（2.0.0） | 发布时未做物理验收；之后维护者确认通过，但仓库中没有逐项记录 |
| Claude Code 作为本机 Native Agent（macOS / Windows） | **On main** | macOS 和 Windows 有已登录状态下的适配器实测，未驱动打包后的 UI |
| 在另一台设备上运行或继续 Claude Code | **On main** | 双 Host 确定性测试通过；**打包后的 Mac ↔ Windows 物理验收尚未进行** |
| **Sources**：会话把更早的会话附加为只读来源，由 Agent 自己读取 | **On main** | 确定性测试通过；**9 项物理验收均未进行** |
| **Continue with…**：用任意已授权的 Agent、在本机或另一台设备上继续一个会话，并记录 lineage | **On main** | 同上 |
| 一次 Handoff 同时迁移文件夹和 Sources 访问权（Send this folder，仅限 Codex） | **On main** | desktop closure B 项，物理验收未进行 |
| 跨互联网首次配对（无共同网络） | **On main** | 只在模拟载体上测试过，未在真实网络上试过 |
| 按名称选择模型和推理强度；中断的传输可续传 | **On main** | 部分有实测；打包后的 UI 和 Windows 未测 |
| 自动运行的执行配置、按文件夹放开 Codex 网络、后台通知 | **On main** | Windows 没有本地系统通知（K3），只能通过用户指定的程序 |
| 多设备 Bridge（一个 Bridge 内超过两台设备） | **Built, off** | `bridge_auth::ADDING_BRIDGE_DEVICES = false`，等 Stage L 物理清单通过后才打开 |
| 移动端 Companion（iOS） | **Built, off** / **In development** | Host 端已实现，`companion::local::COMPANIONS = false`；iOS 外壳只在模拟器里跑过；Secure Enclave、Face ID、APNs、TestFlight 都还需要真机或 Apple Developer Program |
| Generic Managed 执行路径（Plan / Review / Search / Transform / Transfer / Execute） | **Built**，没有界面入口 | 后端完整，UI 中无法起草 Plan（feature-inventory 中标为 Incomplete） |
| Linux | 不在支持范围内 | 自 1.9.1 起，CI 的 Linux 任务每次都失败 |
| 支持更多 Native Agent、任意 Agent、Headless Host、由 Agent 选择执行设备 | **Design direction** | 架构文档明确写着目前不支持 |

> 这张表是 README 中 "Status" 一节的来源。每次发布时都要按 `development.md` 的证据更新。

---

## 2. 定位与表达原则

### 2.1 一句话定义

> **Maris is Agent Continuity: work that one native AI Agent started can be picked up by another Agent, in another session, on another of your devices, without you copying it across.**

中文：**Maris 让一个 Native Agent 做到一半的工作，能被另一个 Agent、在另一个会话或另一台设备上接着做下去，用户不需要充当中转。**

### 2.2 问题陈述（直接取自 continuity-redesign §1，有实证）

Native Agent 完成的工作被锁在四个边界里：

- **厂商**：用量上限，下一步更适合别的模型，成本；
- **会话**：上下文耗尽，历史被压缩，会话被别的客户端占用；
- **设备**：硬件、文件、凭据、用户本人在哪台设备上；
- **时间**：用户第二天回来，或者换了设备。

跨越这些边界时，用户自己变成了通道：复制、粘贴、重新解释，信息一路丢失或走样。

### 2.3 差异化：pull，不是 push

这是 Maris 和同类做法最本质的区别，而且有实验依据（`collaboration-advantage.md`）：

- **Maris 不写摘要，不编译 briefing，不在 Agent 之间转发消息。**它只给下一个 Agent 一个指针，加上经授权的只读工具；读什么、读多少，由那个 Agent 自己决定。
- Maris 不复现 Agent 的能力。模型、工具、推理、沙箱、Agent 自己的审批，全部归 Native Agent 所有。Maris 负责连续性、权限、状态和设备之间的基础设施。

### 2.4 用语规范

| 使用 | 避免（首屏） | 原因 |
|---|---|---|
| Native Agent、Place、Run、Source、Continue with…、Handoff | general-capability、managed semantic model、Layer N、capability family | 首屏只讲用户能感知的概念 |
| "No Maris account or server" | "No cloud" | Agent 本身调用各自厂商的云；跨互联网时默认使用 n0 的公共中继 |
| "Codex and Claude Code today" | "any agent"、"all major agents" | 目前只有两个 Native Agent 适配器 |
| "hand off"、"continue"、"read earlier work" | "multi-agent collaboration"、"agents talk to each other" | Collaboration 已在 2026-12-09 退役，不能拿已删除的能力做卖点 |
| "you approve on the device that runs it" | "seamless"、"automatic" | Maris 的承诺恰恰是每次越界都要授权 |

---

## 3. README：结构与完整文案

### 3.1 结构

```
1. 标题 + Tagline + 一句话定义 + 发布状态提示
2. Demo GIF
3. Why：四个边界
4. What you can do（每项带状态标签）
5. Native Agents（Codex、Claude Code 作为当前支持的 Native Agent 出现在这里）
6. How it works（Place / Run / Source + 职责边界表）
7. Permissions and safety
8. Status（Released / On main / Built, off / In development / Design direction）
9. Verification and known limitations（完整保留）
10. Install / Upgrading from Pastey
11. Documentation map
12. Development / Contributing / License / Name
```

### 3.2 完整文案（英文，作为 `README.md` 的替换稿）

> 说明：`docs/assets/demo-continue-with.gif` 等资源尚不存在，见第 5 节。License 一节按当前事实（没有许可证）书写，选定许可证后再替换。

````markdown
# Maris

**Different agents. Different devices. One continuous workflow.**

Maris is Agent Continuity for native AI Agents. Work one Agent started can be picked up by another Agent, in a fresh session, or on another of your computers, and you stop being the copy-paste channel between them. Maris calls each Agent's own capabilities; it adds the continuity, permissions, state and device infrastructure around them.

> **Release status.** The latest release is **Pastey 2.0.0** (October 2026), Maris's previous name. The continuity features below marked **On main** are built and covered by deterministic tests, and will ship in the first release named Maris after their physical acceptance on real devices. Every feature below carries its status.

<p align="center"><img src="docs/assets/demo-continue-with.gif" alt="A Claude Code session on a Mac is continued by Codex on a Windows PC. The Windows user accepts, Codex reads the earlier session through Maris's read-only tools, and the new conversation shows that it continues the first." width="820"></p>

## Why

Work done by a native Agent is locked to where it happened:

- **the provider**: you hit a usage limit, or another model suits the next step better;
- **the session**: the context is exhausted, compacted, or another client holds it;
- **the device**: the hardware, files or credentials the work needs are on another computer;
- **time**: you come back tomorrow, on a different machine.

Crossing any of these today means copying, pasting and re-explaining, and context is lost on the way. Maris makes earlier work addressable and readable, under your authority, wherever and by whichever Agent it continues.

## What you can do

| | Status |
|---|---|
| **Continue with…** any session, using another Agent, here or on another of your devices. The new conversation records that it continues the earlier one. | On main |
| **Sources**: attach up to 8 earlier sessions to a conversation. Its Agent reads them read-only, deciding itself what to read and how much. Maris writes no summary. | On main |
| **Run on your other computers**: start or continue a native Agent in a folder another device shares with you. That device's user accepts, or has given you Full Access. | Released (Codex) · On main (Claude Code) |
| **Hand off a whole folder**: send a workspace to another device with access to the conversation's Sources, run there, bring the result back. It applies only if your copy is unchanged. | Released (movement, Codex) · On main (with Sources) |
| **Stay in control of every run**: follow progress, answer the Agent's own approvals, Stop, Reconcile an uncertain outcome, and get notified when a run needs you. | Released (Codex) · On main (Claude Code, notifications) |
| **Your phone as a Companion** to your own computers: see runs, answer approvals, continue work. | In development, off in the product |

## Native Agents

Maris drives Agents through their own interfaces. It does not reimplement them, wrap their models or answer their approvals.

| Native Agent | Provider | Here | On another device | Continue a session | Send a folder |
|---|---|---|---|---|---|
| Codex | OpenAI | Released | Released | Released (needs Codex 0.163.0-alpha.10.2 or later) | Released |
| Claude Code | Anthropic | On main (2.1.317+ macOS, 2.1.319+ Windows) | On main | On main | Not supported |

Sources and Continue with… work across both, in either direction: a Codex conversation can read a Claude Code session, and the reverse. More Native Agents are a design direction, not a current feature: each one plugs in through an adapter behind the same lifecycle.

## How it works

Three ideas carry continuity:

- A **Place** is a folder where an Agent runs: on this device, or one another device shares with you.
- A **Run** is a turn you start there, in the Agent's own native session.
- A **Source** is an earlier session you attach to a conversation so its Agent may read it, through five read-only tools (`sources`, `outline`, `read`, `search`, `changes`) served over MCP or the Agent's shell.

```mermaid
flowchart LR
  S1["Session S1<br/>Claude Code · Mac"] -- "attach as Source<br/>(read-only, revocable)" --> C["New conversation<br/>Codex · Windows"]
  C -- "reads what it needs<br/>via Maris tools" --> S1
  C -. "lineage: continues S1" .-> S1
```

Who owns what:

| The native Agent owns | Maris owns |
|---|---|
| Its model, tools, reasoning and sandbox | Where a run happens, and who may start it |
| Its own approvals and questions (Maris never answers them) | Which earlier sessions a run may read, and revoking that |
| Its session record | Task ownership, Stop, reconciliation of uncertain outcomes |
| What to read from a Source, and how much | Moving a workspace between devices and returning the result exactly |
| | Pairing, identity and connections between your devices |

## Permissions and safety

- **The device that runs the work decides.** Every request from another device waits for Accept there, unless that device's user gave yours Full Access. Full Access works in one direction and ends with Revoke, Forget, re-pairing or Burn.
- **Reading sessions is its own permission.** Another device's sessions are readable only where it shares the folder with *Agents may read sessions* on. Full Access does not include it. Detach stops the next read.
- **Identity is cryptographic.** Devices pair once with a one-time code (a SPAKE2 password), pin each other's identity key and prove it on every reconnect. Addresses and names never count as identity.
- **Nothing reruns by itself.** A dropped connection never re-sends Agent work; an uncertain outcome says so and offers Reconcile. A returned result never overwrites a folder that changed meanwhile.
- **Burn** revokes everything a Bridge authorized.
- **No Maris account or server.** Devices connect directly; across the internet they fall back to a relay (n0's public relays by default, or your own). Your Agents still use their own providers and sign-ins.

Details: [security model](docs/security-model.md).

## Status

**Released** (Pastey 2.0.0, Oct 2026): pairing and authenticated reconnect; Bridges on the LAN and across the internet; Codex on another device with Accept, Full Access, Stop and Reconcile; workspace movement with Return and Apply; read-only views of another device's sessions.

**On main, not yet released**: Sources; Continue with… across Agents and devices, with lineage; Claude Code as a Native Agent, locally and on another device; one Handoff that moves a folder with its Sources; first pairing across the internet; model and effort choice; resumable transfers; run settings and notifications.

**Built, off in the product**: Bridges with more than two devices; the phone Companion's Host side.

**In development**: the iOS Companion app (runs in the simulator; device features and push are not yet verified).

**Design direction, not implemented**: more Native Agents; an Agent choosing where work runs; headless Hosts; Linux as a supported platform.

## Verification and known limitations

Maris records what was verified, and how, in [development](docs/development.md#automated-local-and-physical-evidence).

- **Physically verified** (packaged Mac ↔ Windows): a Bridge across separate networks; remote Codex; identity and the secure session; Full Access, including while Windows is locked; connection and Agent recovery; workspace movement, Return and Apply.
- **Deterministic tests only, physical acceptance pending**: Sources, Continue with…, remote Claude Code, Send this folder with Sources, internet pairing. The checklists are in [development](docs/development.md#sources-validation-and-physical-acceptance).
- **Not verified**: relay-only connections, sleep and wake.

Known limitations:

- macOS (Apple Silicon) and Windows 11 x64 only. Linux is not supported; its CI job fails.
- Builds are not code-signed or notarized.
- A production Bridge connects two devices.
- Throughput across the internet is low in tests so far (about 0.4 MB/s over a phone hotspot, about 1 MiB/s through n0's relays).
- Sending a folder is Codex only. A second movement or Return while one is sending is refused, not queued.
- Workspace movement carries at most 1,024 regular files; symlinks, special files, empty folders, executable modes and non-portable names are refused before review.
- On Windows, run notifications need a program you choose; there is no system notification yet.
- Maris has no background service; for unattended Windows use it must start at sign-in.

The full, current list lives in the [CHANGELOG](CHANGELOG.md) and the [release scope review](docs/release-scope-review.md).

## Install

Until the first Maris release, the latest download is **Pastey 2.0.0** on [Releases](https://github.com/xpan0988/Maris/releases/latest). It has the features marked Released above.

| Platform | File | Notes |
|---|---|---|
| macOS, Apple Silicon | `pastey_2.0.0_aarch64.dmg` | No Intel build. |
| Windows 11 x64 | `pastey_2.0.0_x64-setup.exe` | Current user. Used in physical testing. |
| Windows 11 x64 | `pastey_2.0.0_x64_en-US.msi` | All users. Not used in physical testing. |

The builds are unsigned. On macOS, if Maris is blocked, choose System Settings → Privacy & Security → Open Anyway; if macOS says it is damaged, run `xattr -dr com.apple.quarantine /Applications/Maris.app` once. On Windows, choose More info → Run anyway.

Getting started: [install both devices, pair them, run an Agent](docs/guides/getting-started.md).

**Upgrading from Pastey**: Maris keeps Pastey's data, pairings and Full Access grants. See [upgrading](docs/guides/upgrading-from-pastey.md).

## Documentation

- Start here: [getting started](docs/guides/getting-started.md), [Continue with… and Sources](docs/guides/continue-with.md), [working across devices](docs/guides/across-devices.md)
- Concepts: [Agent Continuity](docs/concepts/agent-continuity.md), [security model](docs/security-model.md)
- Architecture: [how Maris works](docs/architecture.md), [Native Agents (Layer 5)](docs/layers/layer-5-agent.md), [Bridges and connectivity](docs/layers/layer-4-bridge.md)
- Evidence and status: [validation](docs/development.md), [feature inventory](docs/feature-inventory.md), [CHANGELOG](CHANGELOG.md)
- Design records: [research](docs/research/README.md)

## Development

```bash
npm install
npm run tauri:dev
```

Builds, the validation stack and the physical acceptance checklists are in [development](docs/development.md). See [CONTRIBUTING](CONTRIBUTING.md) and [SECURITY](SECURITY.md).

## License

This repository does not yet have an open-source license. Until one is added, all rights are reserved.

## Name

Maris was called Pastey, after its first feature: pasting across devices. Maris comes from the Maris Piper potato, and is Latin for "of the sea". The internal codename (`pastey`) remains in identifiers, data folders and protocol names so that data and pairings carry over.
````

### 3.3 撰写说明

- **首屏没有绑定任何具体 Agent。**Tagline、定义和 Why 都没有出现 Codex 或 Claude Code；它们第一次出现是在 "What you can do" 的状态列和 "Native Agents" 表中。
- **"Run on your other computers" 放在 Continue with… 之后**，表达"跨设备是连续性的一种形式"，而不是产品定义本身。
- 现在 README 里的 "General-capability"、managed execution、四个步骤等内容移到 `docs/architecture.md`，并标为 Design direction 或独立子系统，不删除。
- 已知限制是从现 README 和 CHANGELOG 中**原样迁移**的，没有删减。
- 文案引用了 6 个尚不存在的文档（第 6 节）。README 应当和这些文档一起落地，或者在落地前先链接到现有文档。

---

## 4. GitHub Description 与 Topics

### 4.1 Description（仓库设置，上限 350 字符）

**推荐（不提具体 Agent，与首屏一致）：**

> Agent Continuity: hand work between native AI Agents, sessions and your own devices. Maris uses each Agent's own capabilities and adds continuity, permissions, state and peer-to-peer device infrastructure.

**备选（加入当前支持，方便搜索命中）：**

> Agent Continuity across providers, sessions and devices. Continue one Agent's work with another (Codex and Claude Code today), here or on your other computer, under your own permissions.

[判断] GitHub 的搜索会索引 description，备选写法的检索命中率更高；推荐写法与首屏一致。两者都没有夸大能力。

### 4.2 Website

暂时留空。等 GitHub Pages 或独立域名就绪后再填；不要指向一个还不存在的站点。

### 4.3 Topics（上限 20 个）

**移除**：`file-transfer`、`local-area-network`、`diagnostics`、`device-discovery`。这些描述的是 Pastey 时期的定位，会把错误的访客引进来。

**保留**：`local-first`、`end-to-end-encryption`、`tauri`、`rust`、`typescript`、`desktop-app`。

**新增**：`agent-continuity`、`ai-agents`、`coding-agents`、`agent-handoff`、`claude-code`、`codex`、`mcp`、`peer-to-peer`、`cross-device`、`developer-tools`、`macos`、`windows`。

合计 18 个。Topics 不出现在首屏，可以列出具体 Agent，用来被搜索到。**不要使用** `multi-agent`、`agent-orchestration`：Maris 不做编排，Collaboration 也已经退役。

### 4.4 社交预览图（1280×640）

内容：Tagline，加一张三段式示意图：左边 "Session S1 · Agent A · Device 1"，箭头上写 "Continue with…"，右边 "Agent B · Device 2"。图中不放具体 Agent 的 logo，避免造成与 OpenAI 或 Anthropic 合作的误解。

---

## 5. Demo 方案

### 5.1 原则

- **只拍真实运行**，用打包后的 Release 候选版本，不剪辑出不存在的状态。
- **Demo 和物理验收一起做**：拍 Demo 的过程本身就是在执行 `development.md` 中 Sources 验收第 1、3、7 项和 desktop closure 的 B、C 项。录屏可以作为验收记录的一部分，只记录版本、步骤和结果，不记录会话 id、路径或对话内容。
- 每段都标注状态。在 On main 的功能正式发布之前，GIF 下方要注明 "Release candidate build"。

### 5.2 分镜

| # | 用途 | 内容 | 时长 | 对应能力与状态 |
|---|---|---|---|---|
| **A** | README 首屏 GIF | Mac 上一个 Claude Code 会话 S1（例如做到一半的重构）→ Continue with… → 选 Windows、Codex → Windows 上弹出 Review → Accept → Codex 的活动中出现 `maris` 工具调用（outline、read）→ 回答引用了 S1 的决定 → 新会话显示 "Continues S1 · on Windows" | 25–35 秒 | Continue with…、Sources、remote run：On main |
| **B** | 权限与撤销 | 运行中在 Mac 上 Detach → 下一次工具调用被拒绝；Windows 上关闭 "Agents may read sessions" → 被拒绝；最后 Burn | 20 秒 | Sources 治理：On main |
| **C** | 整个文件夹交接 | Send this folder → 一次 Review → 在 Windows 上运行 → Return → Apply；再演示一次源文件已改动时结果被保留、没有覆盖 | 40 秒 | 迁移：Released；带 Sources：On main |
| **D** | 恢复 | 运行中断网再重连 → Reconcile，没有第二次运行 | 20 秒 | Released（Codex） |
| **E** | 长视频（1:30–2:00） | A → B → C 串起来，加上旁白：四个边界、pull 而不是 push、执行方说了算 | — | 用于 Release 页面、HN、博客 |

**不要拍**：手机 Companion（产品中尚未开放）、多设备 Bridge（开关关闭）、Generic Managed Plan（没有界面）。等它们发布之后再补拍。

### 5.3 静态素材

- 一张 Place / Run / Source 概念图（SVG，放在 `docs/assets/`），README 中的 mermaid 图作为文本替代。
- 一张"职责边界"图：Native Agent 负责的部分和 Maris 负责的部分。

---

## 6. 文档结构调整

### 6.1 原则

- **不归档、不隐藏。**`release-scope-review.md`、research 下的所有文档、已退役的 Collaboration 记录都**原地保留**，并在索引中标注状态。未解决的问题要能从 README 两跳之内找到。
- 遵守 `development.md` 中 "Repository hygiene" 的规则：**不新增第二份状态叙述。**状态的权威来源依旧是 `feature-inventory.md`（按功能）和 `development.md`（证据）；README 中的 Status 只做摘要并链接过去。
- 新增的文档只做两件事：面向用户的指南，以及概念层的入口。

### 6.2 目标结构

```
README.md                         重写（第 3 节）
CONTRIBUTING.md                   新增：构建、测试、DCO 或 CLA、提交规范
SECURITY.md                       新增：漏洞报告渠道，链接 security-model
LICENSE / NOTICE                  待定（第 7 节，本阶段不添加）
.github/ISSUE_TEMPLATE/           新增：bug（要求填写版本、两台设备的系统、网络类型）、feature request
docs/
  README.md                       新增：文档索引，说明每份文档的读者和状态
  assets/                         新增：GIF、SVG、社交预览图源文件
  guides/                         新增，面向用户
    getting-started.md            安装、配对、第一次运行（来自现 README 的 Install）
    continue-with.md              Continue with… 和 Sources 的用法
    across-devices.md             共享、Accept、Full Access、跨互联网、无人值守的 Windows
    upgrading-from-pastey.md      来自现 README 和 CHANGELOG 的升级说明
  concepts/
    agent-continuity.md           新增：问题、Place/Run/Source、pull 而不是 push 及其实验依据、Maris 和 Native Agent 的职责边界
  security-model.md               新增：把 release notes 中的 Identity/Authority/Recovery、reference 中的 Bridge auth 和 Full Access facts 汇总成一页；具体事实仍以 reference 为准
  architecture.md                 调整：开篇改为连续性层 → 治理与状态 → 设备基础设施 → Managed 子系统（第 8 节）
  layers/                         保留，作为内部实现文档
  platform/                       保留
  reference.md                    保留
  development.md                  保留；Release 一节的示例命令改为 Maris
  feature-inventory.md            保留；增加一列 "Release"（2.0.0 或 Unreleased）
  release-scope-review.md         保留原位，顶部加上当前未关闭项的计数
  ux-information-architecture.md  保留
  research/
    README.md                     新增：每份研究文档的状态（approved / implemented / retired / proposal）
    （其余文件原地不动）
```

### 6.3 现 README 内容的去向

| 现 README 段落 | 去向 |
|---|---|
| What Maris is / General-capability | `architecture.md` 开篇，标为 Design direction |
| How it works（Host 和 capability 的观察） | `architecture.md` |
| Native capabilities | `concepts/agent-continuity.md` 的职责边界 + `layer-5-agent.md` |
| Managed execution | `architecture.md` 中 "Managed execution (separate subsystem, no UI entry)" 一节 |
| Reliability and current scope | README 的 Verification + `development.md` |
| Current status on main | README 的 Status + CHANGELOG |
| Install / Upgrading | README 简版 + `guides/` |

---

## 7. LICENSE：选项与影响（本阶段不添加）

### 7.1 先要知道的事实

- **现在没有 LICENSE，等于保留全部权利。**按 GitHub 服务条款，别人可以在 GitHub 上查看和 fork，但不能合法地使用、修改或再分发代码。对开发者来说，这是比 star 数少更大的门槛。
- **只有一位作者。**`git shortlog` 显示所有提交都出自你名下的三个身份，另有一次 Claude 协作提交。现在选择或更换许可证不需要征得任何人同意。一旦接受外部贡献，再更换许可证就需要所有贡献者同意，或者事先签好 CLA。
- **仓库里有 vendored 的 Apache-2.0 代码**，来自 OpenAI Codex：`src-tauri/crates/windows-codex-sandbox`（自带 LICENSE、NOTICE、UPSTREAM）和 `codex-utils-{absolute-path,string,pty}`。后三个只在 `Cargo.toml` 中声明了 `license = "Apache-2.0"`，**目录里缺少 LICENSE 和 NOTICE 文件**，`codex-utils-pty` 中还有带第三方版权头的文件。无论选择哪种许可证，都应该补上这些文件和署名。这项要求和你选哪种许可证无关。
- **依赖**：805 个 crate，绝大多数是 MIT 或 Apache-2.0；少数是 MPL-2.0（`cssparser`、`selectors`、`attohttpc` 等，属于文件级 copyleft，不影响你的选择），`webpki-roots` 是 CDLA-Permissive-2.0。npm 依赖以 MIT 为主。**没有 GPL 依赖会限制你的选择。**发布的二进制应附带第三方许可证清单（可以用 `cargo-about` 或 `cargo-deny` 生成）。
- **iOS Companion** 会通过 App Store 分发。GPL 和 AGPL 与 App Store 条款的兼容性存在公认的争议（[判断]：作为唯一版权人，你可以对自己的代码另行授权，但一旦合入外部 GPL 贡献，就会变得复杂）。

### 7.2 选项对比

| 选项 | 别人能做什么 | 对影响力的作用 | 对你的约束和风险 |
|---|---|---|---|
| **Apache-2.0** | 自由使用、修改、商用、闭源再分发；须保留 NOTICE；包含专利授权 | 企业法务接受度最高；与 vendored Codex 代码同一许可证，合规最简单 | 别人可以拿去做闭源竞品（品牌仍受商标保护，见 7.4） |
| **MIT OR Apache-2.0**（Rust 社区惯例） | 同上，使用者二选一 | Rust 开发者最熟悉 | 同上；vendored 的 Codex 代码仍然只能按 Apache-2.0 |
| **MIT** | 几乎没有限制 | 最简单，认知门槛最低 | 没有明确的专利授权；须单独保留 vendored 代码的 Apache 许可证 |
| **MPL-2.0** | 可以商用和闭源组合，但修改过的 Maris 文件必须开源 | 中性偏友好，企业一般能接受 | 能阻止"改完不回馈"，但不能阻止闭源竞品；与 Apache-2.0 兼容 |
| **GPL-3.0 / AGPL-3.0** | 衍生作品必须整体开源（AGPL 对网络服务也适用） | 部分企业会回避使用或贡献，社区规模可能更小 | 给"开源版 + 商业授权"的双许可留出空间（需要 CLA）；与 App Store 的冲突见 7.1；对桌面应用来说，AGPL 的网络条款意义不大 |
| **源码可见**（FSL、BSL 1.1、PolyForm） | 可以查看和自用；禁止竞争性商用，若干年后转为开源 | 不能称为 "open source"（不符合 OSI 定义）；在 HN 等社区可能招致负面反应 | 最能保护商业化空间；但与"面向公众和开发者扩大影响力"的目标有张力 |

### 7.3 决策取决于一个问题

**未来是否打算对 Maris 本身做商业化，并且需要阻止别人拿它直接做竞品？**

- **不打算，或者靠服务、托管中继、团队版来变现**：选 Apache-2.0（或 MIT OR Apache-2.0），配合 DCO。[判断] 这条路对开发者影响力最有利。
- **打算，并且希望社区版保持开源**：选 MPL-2.0（温和）或 AGPL-3.0 加 CLA（强），iOS 部分单独考虑。
- **打算，并且优先保护商业空间**：选 FSL 或 BSL，并在宣传中放弃 "open source" 这个说法。

以上不构成法律意见；如果涉及商业计划，请咨询律师。

### 7.4 与许可证无关、但需要一并处理的事项

- **商标**：任何开源许可证都不授予名称和 logo 的使用权。建议在 README 或 `TRADEMARKS.md` 中声明 "Maris" 名称和图标的使用规则；正式推广前先查一下 "Maris" 在软件类别是否已被注册（尚未查证）。
- **贡献协议**：选择宽松许可证时用 DCO（`Signed-off-by`）；如果希望保留日后改许可证或双许可的余地，用 CLA。
- **各个 Cargo 和 npm 清单中补上 `license` 字段**（目前 `pastey`、`maris-companion`、`maris-link` 都没有）。

---

## 8. 产品能力与架构的表达方式

### 8.1 对外的三层模型（自上而下）

```
┌───────────────────────────────────────────────────────────────┐
│ Agent Continuity   Places · Runs · Sources · Continue with… ·  │  ← 产品
│                    lineage · Handoff                           │
├───────────────────────────────────────────────────────────────┤
│ Governance & state Accept / Full Access · share switches ·     │  ← 让连续性可信
│                    Agents may read sessions · execution profile│
│                    task ownership · Stop · Reconcile ·         │
│                    at-most-once · exact Return / Apply · Burn  │
├───────────────────────────────────────────────────────────────┤
│ Device infrastructure  pairing & identity · Bridges (LAN /     │  ← 让连续性跨设备
│                    overlay / internet) · transfer · movement   │
└───────────────────────────────────────────────────────────────┘
        ▲ calls, never reimplements
  Native Agents (Codex, Claude Code today) — model, tools, reasoning, sandbox, own approvals
```

与现有 Layer 1–5 的对应关系（写在 `architecture.md` 中）：

- Continuity 对应 Layer 5 中的 Runs/Sources 部分；
- Governance & state 对应 Layer 5 的 admission 和 lifecycle，加上 Layer 3；
- Device infrastructure 对应 Layer 1、2、4；
- Generic Managed 执行是**独立子系统**，单独成节，标为 "built, no UI entry; not the primary path"。

### 8.2 叙事层次

1. **跨设备执行**放在第二位讲："连续性经常需要换一台机器"。
2. **多 Agent**只讲"接力"（relay）和"读取彼此的工作"，不讲"协作"或"对话"。依据：`collaboration-advantage.md` 的实验表明，价值来自独立执行和直接读取，而不是 Agent 之间的对话。这本身就是一个值得写成博客的发现。
3. **移动端**讲成"你作为执行设备的主人，换个设备在场"（Companion：同等可见、较小控制范围），状态标为 In development。
4. **General-capability** 只放在 `architecture.md` 的 Design direction 中，保留"不声称 AGI、不支持任意 Agent"的原有限定语。

---

## 9. Release 与品牌迁移方案

### 9.1 版本号

**推荐 `2.1.0`，Release 标题为 "Maris 2.1 — Agent Continuity"。**理由：与 Pastey 2.0 的协议保持兼容，数据和配对原样延续，符合 SemVer 的次版本语义；Release 列表中 "Pastey 2.0.0 → Maris 2.1.0" 的升级路径一目了然。

备选：`3.0.0`。[判断] 更能表达"这是一个新产品定义"，但会让用户误以为有破坏性变化，而且 `development.md` 的 release 脚本按 SemVer 严格比较版本。

### 9.2 发布门槛（全部已写在仓库中，这里只汇总，不新增要求）

1. 改名 Release gate 的 7 项物理检查（`development.md` → Release gate，第 1–7 项）。
2. Remote Claude Code 物理验收（7 步）。
3. Sources 物理验收（9 项）。
4. Desktop closure 物理验收的 A–D 项。E 项（多设备）不属于本次发布范围，开关保持关闭。
5. `release-scope-review.md` 中的 Should 项 K3、K6 已在 `fef3144` 完成（review 的 "Updates since" 表已记录）。实施时核对确认，无需再处理。
6. Linux（K4）：二选一，修好 CI，或者在 Release 中明确写 "no Linux package"（与现状一致）。

**任何一项没有通过，都不在 README 和 Release notes 中把对应能力写成 Released。**如果时间上必须先发布，就在 Release notes 里把对应条目标为 "Preview — not physically verified"，这也是 `release-scope-review` B2 已经给出的处理方式。

### 9.3 Release notes 结构（`.github/release-notes/v2.1.0.md`）

```
Maris 2.1 — Agent Continuity
1. Pastey is now Maris（一段话 + 升级链接）
2. What's new: continuity（Sources、Continue with…、跨厂商、跨设备、lineage、Handoff）
3. Also new（Claude Code Native Agent、internet pairing、模型选择、续传、运行设置）
4. Verified on physical devices（只写本次实际跑过的项目，注明设备、系统、网络）
5. Not verified in this release
6. Known limitations（完整列出）
7. Install and upgrade（三种安装包分别说明）
```

### 9.4 品牌一致性清单

| 位置 | 现状 | 动作 |
|---|---|---|
| 仓库名 | `Maris` | 不变 |
| GitHub description、topics、社交预览图 | Pastey 时期 | 第 4 节 |
| `productName`、窗口、安装包文件名 | Maris（main） | 不变；Release gate 第 6 项会验证 |
| `package.json` 的 `name`、可执行文件、bundle id、数据目录、协议前缀 | `pastey` | **保持不变**（遵循 `architecture.md` 中的 codename 规则），在 README 的 Name 一节说明 |
| 历史 Release（≤ 2.0.0） | 标题为 Pastey | **不改名、不删除**，保留历史 |
| `development.md` 中的 release 示例命令 | 写的是 "Pastey 2.0 Beta 3" | 改为 Maris 示例（文档修改） |
| 应用内的 Releases 链接 | 已指向 Maris 仓库 | 不变 |
| 图标 | 未评估 | [判断] 如果图标仍与 Pastey 相同，可以在改名发布时一并更新，但这不是必须的 |
| 代码签名、公证 | 无 | 发布之后再做：Apple Developer Program（同时也是 iOS Companion 进入 TestFlight 的前提）和 Windows 代码签名 |

### 9.5 上线顺序

| 阶段 | 内容 | 前提 |
|---|---|---|
| **P0 现在** | Description 和 topics；README 替换为第 3.2 节的文案（带状态标签）；`docs/guides`、`concepts`、`security-model`、两个索引；补齐 vendored crate 的 LICENSE 和 NOTICE | 你批准本方案。都是文档修改，不涉及产品代码 |
| **P1 决定许可证** | 添加 LICENSE、NOTICE、第三方许可证清单，`CONTRIBUTING` 中写明 DCO 或 CLA | 你做出第 7 节的决定 |
| **P2 验收与录制** | 跑完第 9.2 节的物理验收，同时录制第 5 节的 Demo | 两台设备，已登录的 Codex 和 Claude Code |
| **P3 发布 Maris 2.1.0** | `npm run release:version`、推送 tag、编写 Release notes、为 README 放上真实 GIF、把安装表换成 `maris_2.1.0_*` | P2 全部通过，或者未通过项已标为 Preview |
| **P4 对外宣传** | 长视频、博客（"pull, not push"，附实验数据）、Show HN、开发者社区 | P3 完成；README、Release、Demo 三者内容一致 |

---

## 10. 需要你决定的事项

1. 许可证方向（第 7.3 节）。
2. 版本号：`2.1.0` 还是 `3.0.0`。
3. GitHub description 用推荐写法还是备选写法。
4. README 是在 P0 就替换（带 "On main" 标签），还是等 P3 与 Release 一起替换。[判断] 推荐 P0 就替换：访客现在看到的就是 `main`，而现有 README 的安装表指向的 `maris_*` 文件根本不存在，已经不准确了。
