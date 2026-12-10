# Mistvithra LARPCITY Launcher

Windows 10/11 (x64) 的 **LARPCITY** 兼容层图形化启动器。基于 Tauri 2 + Rust 后端 + React/TypeScript 前端，
单个便携 exe，无需安装。

> **不想自己编译？** 直接下载 **[Releases](https://github.com/FogGlass/mistvithra-larpcity-launcher/releases/latest)** 里的便携版 exe（含 `README.txt`、`WEBVIEW2.txt`）。

> 本仓库**不包含、不下载、不解密任何游戏文件**。它只配置并启动用户自备的 LARPCITY 运行目录与游戏副本。
> 与游戏开发商、发行商及 LARPCITY 上游项目均无隶属关系。

---

## 为什么叫 LARPCITY

上游项目原名 `larp`，为了不让它跟别的 "LARP" 概念（尤其是游戏本体相关的叫法）混淆，
已改名为 **LARPCITY**：<https://github.com/larpcity/larp>。

本启动器跟着改名（`Mistvithra-LARPCITY-Launcher`），原因只有一个：**让下载的人一眼分清
"这是启动器"和"那是兼容层本体"**，不会以为装错了东西。功能、用法、存档、配置都没有变化。

改名只发生在**显示名称**上，下面这些是上游的接口约定，仍然保持原名，改名不影响它们：

| 保持不变 | 例子 |
|---|---|
| 可执行文件 | `bin\larp.exe` |
| 运行目录 | `Larp\`（`Larp\bin`、`Larp\data`、`Larp\logs` …） |
| 环境变量 | `LARP_DATA_DIR`、`LARP_CACHE_DIR`、`LARP_SKIP_INTRO` … |
| 发布包文件名 | `larp-vX.Y.Z-windows-*.zip`、`larp-logs-*.zip` |
| 启动参数 | `--console series-s`、`--stream-budget` … |
| 配置文件键名 | `options.ini` / `settings.ini` / `controls.ini` 里的键 |

从旧版启动器升级时，`%APPDATA%\Mistvithra-LARP-Launcher` 里的配置会在首次启动时
自动复制到 `%APPDATA%\Mistvithra-LARPCITY-Launcher`，不需要重新设置。

---

## 先准备 LARPCITY 本体（必需）

本仓库只是启动器，**LARPCITY 运行目录与游戏文件都要你自己准备**，启动器不会替你下载。

1. 打开 **[larpcity/larp Releases](https://github.com/larpcity/larp/releases)**。
2. 按显卡选通道：
   - **NVIDIA** → 最新稳定版（标题带 `[Stable]`），下载 `larp-vX.Y.Z-windows-nvidia-FULL.zip`
   - **AMD Radeon** → 最新的 `-amd` 预发布版，下载 `larp-vX.Y.Z-windows-amd-FULL.zip`
3. 解压得到一个 `Larp` 文件夹，里面应当有 `configure.cmd`、`series-s.cmd`、`series-x.cmd`、`bin\larp.exe`。
4. 把它放到启动器的扫描目录下（默认 `D:\Grand Theft Auto VI\larp`），启动器会自动列出，也可手动指定。
5. 游戏本体自备：一个含 `game_scarlett_master.exe` 与 `.rpf` 的完整目录。

> **GitHub 打不开时**用镜像：<https://codeberg.org/larpcity/larp>
> **已经有本地 FULL 压缩包**时无需联网：在启动器「目录与组件 → 本地安装包」里直接解压安装。

### 官方文档

| 文档 | 内容 |
|---|---|
| [setup-and-quickstart.md](https://github.com/larpcity/larp/blob/main/docs/setup-and-quickstart.md) | 目录结构、首次启动、显存预设、存档迁移 |
| [environment-variables.md](https://github.com/larpcity/larp/blob/main/docs/environment-variables.md) | 全部 `larp.exe` 命令与 `LARP_*` 变量 |
| [releases.md](https://github.com/larpcity/larp/blob/main/docs/releases.md) | 通道区别、FULL / UPDATE 包、SHA-256 校验 |
| [troubleshooting-and-crashes.md](https://github.com/larpcity/larp/blob/main/docs/troubleshooting-and-crashes.md) | 退出码、崩溃偏移与修复 |

### 三步上手

1. 按上面的步骤准备好 `Larp` 文件夹。
2. 打开本启动器 →「目录与组件」确认运行目录；NVIDIA 用户建议先在「概览与启动」把着色器堆设为 1024 / 2048 MiB。
3. 回「概览与启动」按 **启动游戏**。首次启动或清空缓存后，请等窗口顶部着色器编译进度条走完，键鼠与手柄输入才会恢复。

---

## 功能

**概览与启动**
- 显示游戏目录（名称 / ID `7952987A` / 路径）并可更换
- 硬件自检：显卡型号与显存、驱动、内存、CPU、系统；多显卡时提示把 `larp.exe` 设为高性能
- 状态徽章：替代着色器（含文件数）、D3D12 Agility SDK 版本、NVIDIA 着色器堆当前值、DLSS 版本
- NVIDIA 着色器堆：一键设为 1024 / 2048 MiB 或恢复默认（UAC 提权调用 `larp.exe nv-profile`）
- NVIDIA DX 着色器缓存：显示 `%LOCALAPPDATA%\NVIDIA\DXCache` 占用，可一键清理（驱动自己的缓存，
  与游戏侧的 `Larp\cache` 无关；清理后首次进场景会重新编译）
- 主机预设（自动推荐 / Series X / Series S）、流式显存预算（1000–6000 MB，步进 500）、
  `LARP_PIPELINE_WAIT_MS`（关闭 / 4 / 8 / 16 / 32 ms）、`LARP_SKIP_INTRO`
- 启动游戏（复用官方 `series-*.cmd` 的最终命令行与环境变量），可选启动后自动关闭启动器

**目录与组件**
- 游戏目录、存档与数据目录（默认 `Larp\data`）、着色器缓存目录（默认 `Larp\cache`），均支持打开 / 浏览 / 重置默认
- 扫描并列出候选运行目录（须含 `configure.cmd`、`series-s.cmd`、`series-x.cmd`、`bin\larp.exe`），缺文件时逐项提示
- 缓存统计：可清理缓存、管线缓存（保留）、一键清空（二次确认，运行中禁用）
- 官方组件：D3D12 Agility SDK（NuGet）、NVIDIA DLSS（NVIDIA/DLSS）、AMD FSR（GPUOpen），
  写入前用 **WinVerifyTrust** 校验签名主体，不符则拒绝

**日志与诊断**
- 最近一次运行的退出码、十六进制、`crashes.log` 崩溃偏移，并按官方文档给出可执行建议
- 常见退出码速查表
- 一键打包脱敏日志（`larp.exe zip-logs`）、打开日志 / 存档目录、日志尾部查看

**更新源、线路与通道**
- 多源并发：GitHub（`larpcity/larp`）与 GTAHub（Forgejo，`git.gtahub.st`）同时查询，每个源 10 秒超时；
  单个源失败只记录该源的错误，全部失败时显示「无法检查更新」并列出错误，**绝不会显示"已是最新"**
- 线路：用 DXGI `EnumAdapters1` 读取 VendorId / 描述 / 独立显存，排除软件适配器；
  0x10DE→NV、0x1002→AMD、0x8086 且描述含 Arc→ARC（Intel 核显不算），多显卡按独立显存最大者决定
- 线路可手动指定（自动 / NV / AMD / ARC），手动优先于自动检测；没有匹配的显卡时提示并允许手动选择
- 通道：稳定版只取 `draft=false && prerelease=false`；「包含测试版」开启后在本线路的稳定版与测试版中取最新，
  Linux 测试版一律忽略，其它线路的测试版不会成为候选
- 版本比较优先语义化版本，标签无法解析时按 `published_at` 回退；界面显示最新版本来自哪个源

**资源匹配（可配置）**
- 每条线路一个正则，按 ARC → AMD → NV 顺序匹配，先命中的线路拥有该文件（NV 因此不需要排除写法）
- 0 个或多个候选时会列出文件让用户选择，不会随便挑一个
- 线路关键字与正则都写入配置文件，并可在设置界面编辑

---

**自动更新的其余细节**
- 检查间隔 5/15/30/60 分钟、6 小时或自定义（最小 5 分钟），修改即时生效（tokio 定时器，设置变更即重置）
- 断点续传 + 进度；解析发布说明中的 SHA-256 并比对，缺失或不符即中止
- 替换前备份到 `backup\<版本>\`（保留数量可设）；临时文件 + 原子重命名，失败回滚
- 换线路时只能用 FULL 包，并询问是否同时清理着色器缓存；替换只动 `bin\` 与包内脚本，
  保留 saves、storage、设置文件与着色器缓存
- 自动下载 / 自动应用独立开关、应用延迟、仅在点击启动时应用、跳过指定版本、查看更新日志、回滚

---

## 技术栈

| 层 | 选择 |
|---|---|
| 外壳 | Tauri 2（WebView2，单文件 exe，前端资源编译期嵌入） |
| 后端 | Rust 2021，直接声明少量 Win32 ABI（无额外 Win32 绑定库） |
| 前端 | React 19 + TypeScript + Vite，手写设计系统（浅色/深色，简中/英文） |

Windows 相关能力全部来自手写 FFI：`WinVerifyTrust`（签名校验）、`ShellExecuteExW`（UAC 提权）、
`MoveFileExW`（原子替换）、`GetDiskFreeSpaceExW` / `GetVolumeInformationW`（空间与文件系统判定）、
`CreateToolhelp32Snapshot`（进程检测）、`GetFileVersionInfoW`（组件版本）。

---

## 开发与构建

前置：Windows 10/11 x64、Rust stable、Node.js 20+、Microsoft Edge WebView2 运行时。

```powershell
npm install
npm run dev            # 仅前端（Vite，http://localhost:1420）
cargo tauri dev        # 前端 + 后端，开发窗口
cargo tauri build      # Release 构建
```

产物：`src-tauri/target/release/mistvithra-larpcity-launcher.exe`（单文件便携版，可直接复制分发）。

> **必须带 `custom-protocol` 编译。** 少了这个 feature，产物不会内嵌前端资源，
> 启动后窗口会显示 `localhost:1420` 连接被拒绝的错误页。用
> `npm run build:release` 即可，不要直接 `cargo build --release` 之后就发布。

自定义图标后必须重建：`src-tauri/build.rs` 显式声明了 `icons/*` 的 `rerun-if-changed`，
否则 `tauri-build` 会沿用旧的 Windows 资源（exe 文件图标不更新）。

### 推送

```powershell
pwsh -File scripts/push.ps1
```

本机到 `github.com` 的直连会间歇性被重置（`api.github.com` 反而正常）。这个脚本依次尝试
**直连 → 本地代理（默认 `http://127.0.0.1:7890`，可用 `GIT_PROXY` 覆盖）→ Git Data API**，
并且在走 API 时会用**完全相同的提交对象**（同一 tree、父提交、作者/提交者与时间戳、提交信息），
所以拿到的 SHA 与本地 `HEAD` 一致——历史不会因为网络问题分叉。
如果远端和本地只是"同一个 tree、不同提交号"，脚本会直接把分支指回本地提交，把分叉修掉。

---

## 运行时数据位置

| 内容 | 路径 |
|---|---|
| 配置 | `%APPDATA%\Mistvithra-LARPCITY-Launcher\config.json` |
| 更新状态 | `%APPDATA%\Mistvithra-LARPCITY-Launcher\update-state.json` |
| 启动器日志 | `<LARPCITY 运行目录>\logs\launcher.log`（会被 `zip-logs` 一并打包） |
| 镜像日志 | `%APPDATA%\Mistvithra-LARPCITY-Launcher\launcher.log` |

---

## 几个实现决策

- **自定义目录用环境变量，不用目录联接。** LARPCITY 官方支持 `LARP_DATA_DIR` / `LARP_CACHE_DIR` /
  `LARP_GAME_DIR`（见其 `docs/environment-variables.md`），因此直接使用；仍校验目标为本地 NTFS，
  拒绝网络盘与可移动盘；迁移时校验文件数与总大小一致后才提供"删除旧目录"。
- **不调用 `series-x.cmd`，而是复刻 `bin\launch.ps1` 的最终命令行。** 该脚本会清空继承的 `LARP_*`
  并把 cache/data 硬编码回包内，自定义目录会失效。
- **更新不覆盖用户数据。** 只写 `bin\` 与包内脚本，`options.ini` / `settings.ini` / `controls.ini` /
  `saves` / `storage` / `data` / `cache` 一律不动。
- **通道按资产名判断。** 发布标题与正文对所有渠道都提到 Linux/Proton，按正文匹配会把每个版本判成
  Linux 通道。

---

## 开发说明

本项目的代码、文档与界面设计**全程使用 DeepSeek V4.1 Flash 1017 完成**：Rust 后端、React/TypeScript
前端、设计系统与文案，以及构建与调试过程均由该模型产出，项目作者提出需求并验收。

---

## 参考来源与许可证

功能思路、命令行参数与 `LARP_*` 环境变量语义参考自：

- [larpcity/larp](https://github.com/larpcity/larp) — GPL-3.0-or-later
- [H-Bole/larp](https://github.com/H-Bole/larp) — GPL-3.0-or-later

**本项目未复制上述项目的源代码**，仅参考其行为与文档，因此不作为 GPL 衍生作品发布。
相关名称、文档与二进制归各自作者所有。

第三方组件由用户按需从其官方渠道下载到自己的 LARPCITY 运行目录，**不随本仓库或构建产物分发**：

| 组件 | 来源 | 许可 |
|---|---|---|
| D3D12 Agility SDK | Microsoft（NuGet） | MIT / Microsoft 可再分发清单 |
| NVIDIA DLSS | NVIDIA/DLSS | NVIDIA RTX SDKs License |
| AMD FidelityFX FSR | GPUOpen FidelityFX-SDK | FidelityFX SDK License（允许二进制再分发） |

### 本项目许可

本项目以 **MIT** 许可发布，全文见 [LICENSE](LICENSE)。
可自由使用、修改、再分发（含商业用途），只需在副本中保留版权与许可声明。

它只是一个方便地修改 LARPCITY 兼容层设置、并启动游戏的启动器：不包含 LARPCITY 本体，
不包含也不处理任何游戏文件。
