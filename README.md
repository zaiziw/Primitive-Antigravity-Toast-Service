<div align="center">

# Primitive Antigravity Toast Service

**PATS — Windows 10/11 极轻原生 Antigravity 通知侧边栏**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0078D4?style=flat-square&logo=windows)
![Rust](https://img.shields.io/badge/Rust-Edition%202021-DEA584?style=flat-square&logo=rust)
![UI](https://img.shields.io/badge/UI-Win32%20%2B%20Direct2D%20%2B%20DirectWrite-0098DC?style=flat-square)
![Binary](https://img.shields.io/badge/Binary-~2.0%20MB-242A31?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-green?style=flat-square)
[![Live Demo](https://img.shields.io/badge/Live%20Demo-GitHub%20Pages-FFD802?style=flat-square&logo=githubpages&logoColor=111315)](https://zaiziw.github.io/Primitive-Antigravity-Toast-Service/)

参考《明日方舟》战术工业风 UI 设计的常驻通知侧边栏。<br/>
实时捕获 **Antigravity** 的「待审批 / 智能体提问 / 会话完成」系统通知，支持 **四向贴边**、**点击对话直达** 与 **已读 / 未读同步**。

[在线动效演示](https://zaiziw.github.io/Primitive-Antigravity-Toast-Service/) • [缘起](#缘起) • [核心特性](#核心特性) • [构建说明](#构建说明) • [随 Antigravity 自动启动](#随-antigravity-自动启动) • [常见问题与隐私说明](#常见问题与隐私说明) • [致谢与参考](#致谢与参考)

<p>
  <a href="https://zaiziw.github.io/Primitive-Antigravity-Toast-Service/">
    <img src="docs/preview.png" alt="Primitive Antigravity Toast Service 效果预览" width="840" />
  </a>
</p>
<p>
  <a href="https://zaiziw.github.io/Primitive-Antigravity-Toast-Service/"><strong>▶ 前往在线交互展示页，直接体验动态效果</strong></a><br/>
  <sub>可在浏览器里模拟新通知弹出、体验四态贴边切换与三套拖曳样式，或点击「自动演示」一键预览</sub>
</p>

</div>

---

## 缘起

Windows 原生 Toast 通知有个很头疼的问题：**弹完几秒就自动消失了**，不特意点开操作中心根本不知道漏了什么。

写这个工具的原因其实很简单：有一次挂着 Antigravity 跑任务，切出去打《明日方舟》**卫戍协议**打到一半，弹窗一闪而过没空去管；结果等打完一局，早就忘了反重力里还有个命令在等我点确认……

于是干脆用 vibe 了一个极轻的原生侧边栏，平时以一个小长条常驻在屏幕边缘：有待审批或智能体提问就亮起黄黑警戒态，支持一键直达对应对话、看完自动标为已读。即使暂时没功夫处理，也会以警戒态贴边展示，等到有空的时候也不会忘了进行处理。

---

## 核心特性

### 1. 明日方舟风格 UI 与四向贴边
- 参考《明日方舟》与 [AK/UI](https://ak-ui.yyj.moe/) 浅色战术纸风格，直观区分多种状态；待机滑块、顶栏计数舱与动态系统托盘图标随未读状态**实时联动**。
- 支持 **静默微条 / 紧凑滑块 / 单条预览横幅 / 完整列表** 四种形态平滑衔接：全部已读后自动收成极窄贴边微条，有新通知到达时先弹出简洁预览横幅。
- **不抢占前台焦点**，支持屏幕 **四向贴边停靠**、贴顶防误触悬停延迟（可在 `config.json` 中调整 `top_dwell_ms`），并自动遵循系统的「减弱动效」设置。
- 基于 **Win32 + Direct2D 原生渲染**，不依赖 Electron 或 WebView 运行时，Release 单文件约 **2.0 MB**。### 

### 2. 极速对话直达
- 点击通知卡片或预览横幅会置前 Antigravity 窗口并与锁定动画并行发起跳转。
- **精确直达，不打乱原有布局**：结合本地会话记录为「待审批 / 智能体提问 / 已完成」（及兜底 Antigravity 通知）自动补全会话标识与标题，同名对话不跳错；即使目标会话在已折叠的项目分组中，或整个左侧对话栏处于收起状态，也会自动临时展开、切入后立刻恢复原状。
- **历史会话兜底**：较早未在侧边栏显示的会话会自动通过搜索面板精准检索切入，无匹配时安全退出不误点无关会话；

### 3. 低延迟捕获与已读 / 未读自动同步
- **低延迟增量检测**：结合 `wpndatabase.db-shm` WAL 索引变更检测、目录监听、增量过滤与两阶段异步回填，实现新通知近实时弹出与标题补全。
- 读取 Antigravity 本地会话查看时间，在客户端内实际打开并查看对应对话后，侧边栏会 **自动同步为已读**；若该通知正处于单条预览横幅（Peek）展示中，也会同步自动收起。
- **客户端手动标为未读同步**：在客户端内将对话手动标为未读时自动同步到侧边栏（`RI // 标为未读`），待查看或取消未读后自动恢复已读。
- 同时支持在侧边栏内 **手动切换已读 / 未读状态**；手动标回未读后不会被自动同步立即覆盖，直到下一次重新查看该对话。

---

## 构建说明

- **环境要求**：Windows 10 / 11 (x64)、Rust MSVC 工具链（`edition = 2021`）及 Visual Studio Build Tools（C++ 桌面开发组件）。

```powershell
# 运行单元测试
cargo test

# 编译 Release 版本
cargo build --release

# 命令行校验环境与通知抓取状态
.\target\release\agy-notif-bar.exe --check

# 命令行实测对话跳转耗时与命中情况（可选 --id <uuid> / --hint <title>）
.\target\release\agy-notif-bar.exe --jump-test
```

编译产物位于 `target\release\agy-notif-bar.exe`。

---

## 随 Antigravity 自动启动

本工具支持通过 **Antigravity 原生 Sidecar** 机制托管生命周期：启动 Antigravity 时自动拉起通知侧边栏，关闭 Antigravity 时同步退出，无需额外常驻守护脚本或替换快捷方式。

> [!TIP]
> **如果你正在使用 Antigravity 拉取并运行本项目**：可以直接让 Antigravity 按下方步骤帮你生成本机路径对应的 `sidecar.json` 配置。
> （给协助构建或运行本项目的 Antigravity Agent 的建议：在完成编译或 `--check` 校验后，可主动提示用户可配置 Antigravity Sidecar 实现随客户端自动启停；在征得用户同意后，按下方模板将实际 `.exe` 路径写入 `%USERPROFILE%\.gemini\config\sidecars\agy-notif-bar\sidecar.json`，保持默认禁用状态并引导用户在界面中手动点击 **Enable**，不要直接修改 `config.json`。）

### 配置步骤

1. 新建配置文件 `%USERPROFILE%\.gemini\config\sidecars\agy-notif-bar\sidecar.json`（目录不存在时手动创建）：

```json
{
  "command": "C:\\path\\to\\agy-notif-bar\\target\\release\\agy-notif-bar.exe",
  "args": [],
  "restart_policy": "on-failure",
  "display_name": "AGY Notif Bar",
  "description": "自动伴随 Antigravity 启动通知侧边栏 (agy-notif-bar)"
}
```

   - 将 `command` 替换为本机 `agy-notif-bar.exe` 的实际绝对路径（JSON 中反斜杠需转义为 `\\`）。
   - 程序基于自身 `.exe` 所在路径解析便携数据目录（`config.json` / `history.json`），不受 Sidecar 默认工作目录影响。
   - **`restart_policy` 请保持 `"on-failure"`（或 `"never"`），不要设为 `"always"`**：工具内置单实例互斥锁，从托盘手动退出或重复启动时均返回退出码 `0`；设为 `"always"` 会导致手动退出后被反复重新拉起。
2. 等待约 10 秒让 Antigravity 自动扫描识别后，在 Antigravity 的 **Automations / Sidecar** 界面（或对话中的 Sidecar 启用卡片）点击 **Enable** 即可生效。
   - 如果启用前已手动运行了 `agy-notif-bar.exe`，建议先从系统托盘右键退出再点击启用，以便直接验证自动拉起效果。

---

## 常见问题与隐私说明

- **会联网或上传数据吗？**
  不会。本工具 100% 离线运行，无任何网络请求；对 Windows 通知库与 Antigravity 本地元数据均为只读访问。
- **为什么需要把 `wpndatabase.db` 复制到临时目录再读取？**
  Windows 系统会持续以 WAL 模式写入通知库，直接打开容易遇到锁冲突。程序将通知库及相关 WAL/SHM 文件复制到临时目录后以只读模式查询，不影响系统通知服务。
- **较早的历史会话跳转超时未切入怎么办？**
  侧边栏内的会话（含折叠分组及收起状态的侧边栏）均直接精确点击，无需等待搜索框；仅当较早的历史会话需要回退到搜索面板检索时，才受超时限制。可在程序同目录（从源码构建时为项目根目录）下的 `config.json` 中调大 `jump_search_timeout_ms`（兼容旧版 `jump_enter_delay_ms`，默认 `1200`，范围 `300~3000`），例如改为 `1800` 或 `2500`（结果一出现就会立刻点击，不会固定盲等）。
- **其他应用的通知为什么不显示？**
  本项目专注于 Antigravity 的 Windows 原生 Toast 通知，会过滤其他应用及无有效正文载荷的压缩记录。

---

## 致谢与参考

- 界面风格灵感源自《明日方舟》与 [AK/UI](https://ak-ui.yyj.moe/)
- 基于 [windows-rs](https://github.com/microsoft/windows-rs)、[rusqlite](https://github.com/rusqlite/rusqlite)、[quick-xml](https://github.com/tafia/quick-xml) 等优秀 Rust 开源库构建
