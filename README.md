<div align="center">

# Primitive Antigravity Toast Service

**PATS — Windows 10/11 极轻原生 Antigravity 通知侧边栏**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0078D4?style=flat-square&logo=windows)
![Rust](https://img.shields.io/badge/Rust-Edition%202021-DEA584?style=flat-square&logo=rust)
![UI](https://img.shields.io/badge/UI-Win32%20%2B%20Direct2D%20%2B%20DirectWrite-0098DC?style=flat-square)
![Binary](https://img.shields.io/badge/Binary-~1.8%20MB-242A31?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-green?style=flat-square)

参考《明日方舟》战术工业风 UI 设计的常驻通知侧边栏。<br/>
实时捕获 **Antigravity** 的「待审批 / 会话完成」系统通知，支持 **基于原生 UIAutomation 的无键盘极速对话直达** 与 **已读 / 未读自动同步**。

[缘起](#缘起) • [核心特性](#核心特性) • [构建说明](#构建说明) • [常见问题与隐私说明](#常见问题与隐私说明) • [致谢与参考](#致谢与参考)

<p>
  <img src="docs/preview.png" alt="Primitive Antigravity Toast Service 效果预览" width="840" />
</p>

</div>

---

## 缘起

Windows 原生 Toast 通知有个很头疼的问题：**弹完几秒就自动消失了**，不特意点开操作中心根本不知道漏了什么。

写这个工具的原因其实很简单：有一次挂着 Antigravity 跑任务，切出去打《明日方舟》**卫戍协议**打到一半，弹窗一闪而过没空去管；结果等打完一局，早就忘了反重力里还有个命令在等我点确认……

于是干脆用 Rust 写了一个极轻的原生侧边栏，平时常驻在副屏右侧：有待审批就亮起黄黑警戒态，支持一键直达对应对话、看完自动标为已读，再也不怕打游戏打到一半漏掉关键确认。

---

## 核心特性

### 1. 明日方舟风格 UI 与原生轻量渲染
- 参考《明日方舟》与 [AK/UI](https://ak-ui.yyj.moe/) 浅色战术纸风格，采用 **切角卡片、黄黑警戒角标及语义配色**，直观区分「待审批」「已完成」与「已读」状态；顶栏计数舱随未读状态实时切换语义指示。
- 支持 **一键收起为紧凑状态条**，有新未读通知到达时 **自动展开**。
- 基于 **Win32 + Direct2D 原生渲染**，不依赖 Electron 或 WebView 运行时，Release 单文件约 **1.8 MB**。

### 2. 基于原生 UIAutomation 的无键盘极速对话直达
- 全程 **零键盘模拟、零剪贴板占用、不受输入法干扰**，点击通知卡片即可自动置前 Antigravity 窗口并直达目标会话。
- **一级精确直达**：结合本地会话记录为「待审批 / 已完成」通知反查精确 `conversation_id`（并补全会话标题），通过 Windows UIAutomation 直接定位侧边栏 `/c/<conversation_id>` 节点触发原生点击（展开分组会话快速直达，同名会话不跳错）。
- **折叠分组免弹窗直达**：若目标会话位于已折叠的项目分组中，自动通过 UIAutomation 临时展开对应分组、按精确 `/c/<conversation_id>` 触发点击并立即折叠恢复原状，无需弹出搜索框。
- **二级搜索面板兜底**：当目标会话较早未被侧边栏虚拟列表挂载或侧边栏不可用时，自动通过 UIAutomation 唤起顶栏「搜索对话 / Search Conversations」面板，以 `ValuePattern` 写入查询词并高频轮询结果列表，命中即点、无匹配时安全收口不误点无关会话。

### 3. 已读 / 未读状态自动同步
- 读取 Antigravity 本地会话查看时间，在客户端内实际打开并查看对应对话后，侧边栏会 **自动同步为已读**。
- 同时支持 **手动切换已读 / 未读状态**；手动标回未读后不会被自动同步立即覆盖，直到下一次重新查看该对话。

### 4. 多屏停靠与热插拔适配
- 默认 **停靠在副屏右侧**（无副屏时回落至主屏右侧），支持 **无边框拖拽缩放** 与 **多屏不同缩放倍率自适应**。
- 副屏断开时 **自动迁回主屏**，重新连接副屏后 **自动恢复** 至原位置。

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

# 命令行实测跳转命中层级与耗时（可选 --id <uuid> / --hint <title>）
.\target\release\agy-notif-bar.exe --jump-test
```

编译产物位于 `target\release\agy-notif-bar.exe`。

---

## 常见问题与隐私说明

- **会联网或上传数据吗？**
  不会。本工具 100% 离线运行，无任何网络请求；对 Windows 通知库与 Antigravity 本地元数据均为只读访问。
- **为什么需要把 `wpndatabase.db` 复制到临时目录再读取？**
  Windows 系统会持续以 WAL 模式写入通知库，直接打开容易遇到锁冲突。程序将通知库及相关 WAL/SHM 文件复制到临时目录后以只读模式查询，不影响系统通知服务。
- **历史会话自动跳转超时未切入怎么办？**
  侧边栏展开分组与折叠分组均直接按 `conversation_id` 触发，无需等待搜索框；仅当较早历史会话回退到二级搜索面板时，程序同目录（从源码构建时为项目根目录）下 `config.json` 中的 `jump_search_timeout_ms`（兼容旧版 `jump_enter_delay_ms`，默认 `1200`，有效范围 `300~3000`）用作 **等待搜索结果出现的最大轮询超时毫秒数**（结果一出现即点击，不再固定盲等）。若历史会话较多导致检索较慢，可适当调大该值（例如 `1800` 或 `2500`）。
- **其他应用的通知为什么不显示？**
  本项目专注于 Antigravity 的 Windows 原生 Toast 通知，会过滤其他应用及无有效正文载荷的压缩记录。

---

## 致谢与参考

- 界面风格灵感源自《明日方舟》与 [AK/UI](https://ak-ui.yyj.moe/)
- 基于 [windows-rs](https://github.com/microsoft/windows-rs)、[rusqlite](https://github.com/rusqlite/rusqlite)、[quick-xml](https://github.com/tafia/quick-xml) 等优秀 Rust 开源库构建
