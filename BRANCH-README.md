# Winc 日志搜索定制分支说明

- 仓库：<https://github.com/DaveBoy/Winc>（fork 自 DEEIX-AI/Winc）
- 分支：`feature/log-search-custom`
- 版本：`0.4.0`（合并上游 `dev` 后沿用上游版本）
- 主分支对照：`dev`（fork 与上游的默认分支，当前 `876aa5624`）
- 旧分叉点：`28942f8baf639b18e94be06a9136bef8949308c9`（0.3.1030 时的 dev）
- 最近一次上游合并：`0cf863856`，父提交 `876aa5624`（2026-12-28）

> 本文的“主分支”指仓库默认分支 `dev`（fork 的 `dev` 与上游 `upstream/dev` 已同步到同一提交 `876aa5624`）。
> 上游还有发布用的 `main`；它和 `dev` 有各自的合并提交，本分支以 `dev` 为基线。

## 与主分支的差异

以 `upstream/dev`（`876aa5624`）为基准：

```text
61 files changed, 4071 insertions(+), 1117 deletions(-)
```

- 领先主分支 **15 个提交**：14 个日志搜索定制提交 + 1 个上游合并提交；没有落后主分支。
- 差异覆盖 10 个区域：

| 区域 | 变更文件数 | 主要内容 |
| --- | ---: | --- |
| `crates/winc-app` | 36 | 搜索弹窗与底部结果、主题、布局与交互 |
| `crates/winc-editor` | 5 | `ProjectSearch` 已搜索文件数、跳过统计、远端文件计数 |
| `crates/winc-search` | 4 | 预览保留长度、`Scanned` 远端记录、扫描计数 |
| `crates/winc-theme` | 3 | `find`/`editor` 扩展配色键、`colors.search` 旧键兼容、同词高亮默认值 |
| `crates/winc-i18n` | 2 | 中英文搜索摘要文案 |
| `crates/winc-config` | 1 | 底部结果栏状态 |
| `crates/winc-layout` | 1 | 侧栏顶部只保留文件树页签 |
| `scripts/log-search` | 4 | 使用说明、验收记录、日间/夜间主题 |
| `scripts/perf` | 4 | 可复现的搜索性能对照脚本与报告 |
| 仓库根目录 | 1 | 本分支说明（`BRANCH-README.md`） |

### 功能差异（相对主分支）

1. **搜索入口统一为弹窗**
   - 左侧面板顶部只保留文件树页签，不再有搜索页签。
   - Ctrl+Shift+F 打开搜索弹窗；侧栏搜索面板仍留给「在文件中替换」、查找引用等入口。
   - 弹窗只编辑条件，提交后关闭；结果与预览统一显示在底部结果面板。
2. **底部多轮结果与历史**
   - 每轮提交保留一份结果，最近一次默认展开，最多十轮；查询标题可折叠。
   - 搜索历史沿用原有存储，弹窗内下拉回填、逐项删除和清空；回填只改草稿，显式提交才搜索。
   - 结果面板只保留最大化、最小化和关闭按钮；关闭清空结果轮次，保留搜索历史。
3. **结果显示**
   - 命中行只显示行号，不再显示「行号:列号」。
   - 单行命中按显示宽度决定是否省略；能放下时完整显示，放不下才在匹配之前或行尾用「…」。
   - 搜索时预览保留匹配前最多 256 个字符、之后到 512 个字符，不再固定截成匹配前 24 个字符。
   - 查询标题右端显示「已搜索 N 个文件，找到 M 个结果 …」：N 是本轮实际搜索过的文件数（含没有命中的文件、打开的文件和远端报告的已搜索数），M 是匹配处数；结束或停止后仍保留，后台重搜不重复计数。
4. **选区与主题配色**
   - 点击命中使用普通编辑器选区；`colors.selection` 可独立配置，日间/夜间内置主题默认改为明亮橙色。
   - `colors.find.match/current/ruler/resultMatch` 可配置；`colors.editor.occurrence/rulerOccurrence` 控制选中词其他出现及其标尺色。默认 `occurrence` 透明度由 0.10/0.14 提升为 0.24/0.32。
   - 兼容旧主题的 `colors.search` 分组（`match`、`current`、`ruler`、`resultMatch`、`occurrence`、`rulerOccurrence`），旧主题文件无需修改。
5. **搜索内核**
   - 跳过/未搜索统计（二进制、读取失败、无法处理等）与「+」上限提示。
   - 本轮已搜索文件数的持久化统计，远端服务进程通过新增的 `Record::Scanned` 记录回传。
   - 目录遍历取消（`take_while stop`）、后台重搜（`refresh_files` 队列）等上游 0.4.0 改动已合入。
   - 预览测试加入显式行首缩进参数，适配上游新的 `preview(line, indent, start, end)` 签名。

以上改动集中在 60 个文件；未改动的文件与主分支一致，上游 0.4.0 的其它功能全部保留。

## 变更记录

按时间倒序（2026-12-25 ～ 2026-12-28）：

| 提交 | 日期 | 说明 |
| --- | --- | --- |
| `a2b8849ac` | 2026-12-28 | docs(search): 新增分支差异与变更记录 README |
| `0cf863856` | 2026-12-28 | merge(search): 合并 upstream/dev（876aa56）到日志搜索定制分支 |
| `a81ebc51f` | 2026-12-25 | fix(search): 统计已搜索文件数并改写结果摘要 |
| `474c3ee2c` | 2026-12-25 | docs(search): 记录 V4 配色、结果显示与侧栏调整 |
| `e9cc5a091` | 2026-12-25 | ui(sidebar): 去掉左侧栏顶部的搜索页签 |
| `8ad9e16bb` | 2026-12-25 | fix(search): 单行命中按宽度省略并只显示行号 |
| `018c837f1` | 2026-12-25 | feat(theme): 可配置选中文本同词底色与标尺色 |
| `7d21e14b0` | 2026-12-25 | feat(search): 恢复可管理的历史下拉，采用普通选区、全宽多轮结果及三按钮面板 |
| `fefebdb14` | 2026-12-25 | ui(search): 弹窗仅保留自适应查询表单，结果和预览统一在底部展示 |
| `872274723` | 2026-12-25 | docs(perf): 记录五轮 release 对照 |
| `875c2d6b9` | 2026-12-25 | docs(search): 记录验收与测试限制 |
| `9aa0e2f76` | 2026-12-25 | test(perf): 加入可复现的日志搜索性能对照脚本 |
| `455982ac0` | 2026-12-25 | feat(search): 显式查询任意目录与打开文档，底部分组导航、按需快照及独立结果配色 |
| `60c929068` | 2026-12-25 | 搜索浮窗与停靠输入改为回车或按钮提交，编辑时保留已提交结果 |
| `c67743727` | 2026-12-25 | feat(theme): support custom search match, current and ruler colors |

### 2026-12-28 上游合并

- 同步 `DEEIX-AI/Winc` 的 `dev` 到 `876aa5624`（带 `v0.4.0` 等新标签），此前 fork `dev` 落后 5102 个提交。
- fork 的 `dev`、`main`、`cla-signatures` 已快进到上游对应提交；`nightly` 因为 fork 有一条独有的 nightly 版本号提交，未强推，保持不动。
- 合并时有 6 个冲突文件，处理方式：

| 文件 | 冲突内容与处理 |
| --- | --- |
| `crates/winc-theme/src/custom.rs` | 采用上游新的 `color_groups!`/`Overrides` 机制；重新加回 `find.resultMatch`、`editor.rulerOccurrence`，并保留 `colors.search` 旧分组兼容与 3 个定制测试 |
| `crates/winc-theme/src/lib.rs` | 同时保留本分支的 `search_result` 和上游的 `search_overlay_alpha`、`search_overlay()` |
| `crates/winc-search/src/engine.rs` | 保留本分支的 `search_paths`/`walk_paths`、跳过统计和 `add_scanned`；上游的 `take_while stop` 本分支已有 |
| `crates/winc-editor/src/workspace/project_search.rs` | 合并 `stop()`（`&mut self`、清 refresh 队列、`mark_truncated`）并保留 `manual_stop`；保留已搜索文件数持久化 |
| `crates/winc-app/src/view/terminal.rs` | 两侧新增函数并存：本分支的搜索结果三按钮标题栏 + 上游的分屏/标签辅助函数 |
| `crates/winc-app/src/app/workspace/search_dialog.rs` | 以本分支版本为基准，补入上游的 `outdated` 标记与 `search_dialog_file_saved` |

- 额外修正：`lines.rs` 的定制测试适配上游的 `preview(line, indent, start, end)` 新签名；`hover.rs` 去掉合并后重复的 `AuxClose(Result(None))` 分支。
- 合并后测试：`winc-app` 629 passed / 6 ignored，`winc-theme` 13 passed，`winc-search` 18 passed，`winc-editor` 的 `project_search` 17 passed。

## 构建与发布

- Windows x64 NSIS setup 包名：`Winc-0.4.0-windows-x64-setup.exe`（发布资产按此名或带 `logsearch.1` 后缀的版本）。
- 构建命令（官方 `release/windows/package.ps1 -Phase installers -Target x86_64-pc-windows-msvc` 的 NSIS 部分）：
  - `cargo build --release --locked -p winc -p winc-pty -j 4`（带 `WINC_REMOTE_SERVERS` 环境变量）
  - `cargo xtask icons ...` 生成 `winc.ico`
  - `release/windows/conpty.ps1` 下载 conpty.dll / OpenConsole.exe
  - `makensis /V2 /INPUTCHARSET UTF8 /DVERSION=0.4.0 ... release/windows/installer.nsi`
- 这是**未签名的个人构建**；未配置上游更新公钥，因此应用内更新禁用（与旧 personal builds 相同）。
- 安装包附带 1 个 Linux x86_64 远端服务器（供 WSL 离线使用）；其余平台的服务器记录在 `WINC_REMOTE_SERVERS` 清单中。

## 复现验证

```powershell
git checkout feature/log-search-custom
cargo fmt --all -- --check
cargo check --locked -p winc-app
cargo test --locked -p winc-app --lib -- --test-threads=1
cargo test --locked -p winc-theme --lib
cargo test --locked -p winc-search --lib
cargo test --locked -p winc-editor --lib project_search
cargo test --locked -p winc-i18n --lib
```

完整验收细节见 [`scripts/log-search/ACCEPTANCE.md`](scripts/log-search/ACCEPTANCE.md)，
使用说明见 [`scripts/log-search/README.md`](scripts/log-search/README.md)。
