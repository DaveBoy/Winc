# Winc 日志搜索定制版 · Windows x64

基于 DaveBoy/Winc dev 28942f8baf639b18e94be06a9136bef8949308c9（0.3.1030），分支 feature/log-search-custom。非官方修改版，2026-12-25，GPL-3.0-or-later；保留 LICENSE 和 NOTICE，分发时请一并提供对应源码。

## 快速使用

1. 将整个压缩包解压到可写的新目录，运行 winc.exe，不要覆盖原安装。保留同级 data 目录；包中提供空配置避免首次自动导入原安装的设置与最近记录。此包面向本地日志，不附带上游安装器、WSL 服务器和额外的 ConPTY 运行库。
2. 打开日志，按 Ctrl+Shift+F。若已显式选用侧栏模式，可用侧栏的打开对话框按钮，或在设置中将「在文件中查找」改为对话框。Ctrl+F 保留行内查找。可选中文字后打开弹窗。
3. 选择当前文件、打开的文件或目录。保留原项目范围。目录可键入或浏览，不会切换工作区；默认包含子目录。当前文件忽略过滤器。打开的文件含未保存的文本，未命名文档按文档 ID 导航。打开文件范围填写包含模式将排除未命名文档。
4. 点击过滤按钮展开包含和排除，例如包含 `*.log, *.txt`，排除 `archive, *.min.log`。使用英文逗号，花括号中的逗号不拆分。目录默认遵循 .gitignore、.ignore 等规则；展开过滤并开启包含被忽略文件可改变该行为，项目文件排除规则仍生效。关闭过滤时不使用隐藏的条件。
5. 弹窗仅用于编辑条件，随目录、过滤字段自动调整高度，可拖动标题或左右边缘移动、调宽。按 Enter 或点击「搜索」，弹窗关闭，结果、统计、上下文预览、复制和导出只在底部面板显示。修改条件不会自动重搜。点击文件标题折叠，点击行列号所在行跳转；列表获得焦点后用上下键和 Enter。拖分隔条调高度。隐藏辅助面板后可再展开；关闭搜索标签后也可重新打开弹窗并按 Ctrl+Enter 停靠。停止保留已接收结果；新查询替换旧任务。搜索标签随现场记忆条件，不在重启时自动扫描。
6. 上限为 20,000 处，达到上限或手动停止均不能视为完整搜索。跳过数可能包括二进制文件、读取错误及引擎无法处理的内容。日志被修改、轮转、删除或重命名后请重新提交；跳转前仅有限校验位置和预览片段，不是完整文件版本比对。超长、零宽和跨行匹配不能仅靠预览保证内容未变。大文件仍沿用原有的按需读取及跨行匹配限制。

## 配色

在设置的主题页选择「日志 · 日间」或「日志 · 夜间」，编辑便携目录 data/themes 下对应的 .json 文件，保存后由主题目录监听重新加载；也可在主题页从现有主题新建并编辑。文件使用 JSONC 语法，扩展名必须是 .json。

```json
{
  "name": "日志 · 日间",
  "base": "winc-day",
  "colors": {
    "search": {
      "match": "#FFEB3BA8",
      "current": "#FF9800D6",
      "resultMatch": "#FFE066C7",
      "ruler": "#F08C00D9"
    }
  }
}
```

match 为其他命中，current 为当前命中，resultMatch 为结果列表与上下文预览，ruler 为原查找标尺。支持 #RGB、#RGBA、#RRGGBB 和 #RRGGBBAA，最后一组为透明度。省略的字段继承基础主题；无效值给出诊断并回退。仍保留语法前景色，深色主题建议半透明背景。没有新增可视化调色器。原查找条处于高亮状态时优先展示其结果。点击底部命中后仅为对应文档及版本绘制已收到的匹配，不额外扫描全文。

## 重建

Windows x64、Rust 1.99.1 MSVC、Visual Studio Build Tools 2022 的 x64 C++ 工具和 Windows SDK。在仓库根目录运行：

```powershell
cargo build --release --locked -p winc -p winc-pty -j 4
cargo test --locked -p winc-app --lib search_dialog -- --test-threads=1
cargo test --locked -p winc-editor --lib project_search
cargo test --locked -p winc-search -p winc-theme --lib
```

打包时复制 target/release 中的 winc.exe、winc-pty.exe 及仓库许可证文件，在旁边创建 data/config.json（内容为 `{}`），将本目录的两个主题复制到 data/themes。性能测试见 scripts/perf。
