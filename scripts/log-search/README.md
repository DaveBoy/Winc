# Winc 日志搜索定制版 · Windows x64

基于 DaveBoy/Winc dev 28942f8baf639b18e94be06a9136bef8949308c9（0.3.1030），分支 feature/log-search-custom。非官方修改版，2026-12-25，GPL-3.0-or-later；保留 LICENSE 和 NOTICE，分发时请一并提供对应源码。

## 从 V2 升级

退出便携版，备份旧目录。可以只用 V3 的 winc.exe 替换 V2 的同名程序，保留原 data 目录（历史与设置）。新解压的独立目录默认不导入旧配置。如使用旧的自定义主题，请按下面示例更新 selection。

## 快速使用

1. 将整个压缩包解压到可写的新目录，运行 winc.exe，不要覆盖原安装。保留同级 data 目录；包中提供空配置避免首次自动导入原安装的设置与最近记录。此包面向本地日志，不附带上游安装器、WSL 服务器和额外的 ConPTY 运行库。
2. 打开日志，按 Ctrl+Shift+F。若已显式选用侧栏模式，可用侧栏的打开对话框按钮，或在设置中将「在文件中查找」改为对话框。Ctrl+F 保留行内查找。可选中文字后打开弹窗。
3. 选择当前文件、打开的文件或目录。保留原项目范围。目录可键入或浏览，不会切换工作区；默认包含子目录。当前文件忽略过滤器。打开的文件含未保存的文本，未命名文档按文档 ID 导航。打开文件范围填写包含模式将排除未命名文档。
4. 点击过滤按钮展开包含和排除，例如包含 `*.log, *.txt`，排除 `archive, *.min.log`。使用英文逗号，花括号中的逗号不拆分。目录默认遵循 .gitignore、.ignore 等规则；展开过滤并开启包含被忽略文件可改变该行为，项目文件排除规则仍生效。关闭过滤时不使用隐藏的条件。
5. 弹窗仅用于编辑条件，随目录、过滤字段自动调整高度，可拖动标题或左右边缘移动、调宽。查找框右侧可打开搜索历史下拉，点击词只回填草稿，按 Delete 删除单项，底部按钮清空全部历史，回车或点击「搜索」才提交。搜索词历史与 Ctrl+F、侧栏搜索共享。提交后弹窗关闭，底部只读显示查询、文件数、命中数和状态。修改条件不会自动重搜。点击查询标题可展开或折叠本轮，最近一次默认展开，最多保留十轮，旧轮可手动展开。点击文件标题折叠，点击命中行跳转并使用普通选区高亮，移动光标或重新选择后不保留搜索底色。搜索结果栏不再显示重复的右侧上下文预览。隐藏搜索面板后只保留标题栏，点击标题恢复；最大化、最小化和关闭在最右侧，关闭会清空结果轮次但保留搜索词历史。
6. 上限为 20,000 处，达到上限或手动停止均不能视为完整搜索。跳过数可能包括二进制文件、读取错误及引擎无法处理的内容。日志被修改、轮转、删除或重命名后请重新提交；跳转前仅有限校验位置和预览片段，不是完整文件版本比对。超长、零宽和跨行匹配不能仅靠预览保证内容未变。大文件仍沿用原有的按需读取及跨行匹配限制。

## 配色

在设置的主题页选择「日志 · 日间」或「日志 · 夜间」，编辑便携目录 data/themes 下对应的 .json 文件，保存后由主题目录监听重新加载；也可在主题页从现有主题新建并编辑。文件使用 JSONC 语法，扩展名必须是 .json。

```json
{
  "name": "日志 · 日间",
  "base": "winc-day",
  "colors": {
    "selection": "#FF9800D6",
    "search": {
      "match": "#FFEB3BA8",
      "current": "#FF9800D6",
      "resultMatch": "#FFE066C7",
      "ruler": "#F08C00D9"
    }
  }
}
```

selection 用于正文选区，包括从底部跳转时选中的文字。search.match、current、ruler 分别用于原 Ctrl+F 查找的其他命中、当前命中和标尺；resultMatch 用于列表关键词。支持 #RGB、#RGBA、#RRGGBB 和 #RRGGBBAA，最后一组为透明度。省略的字段继承基础主题；无效值给出诊断并回退。底部结果不再为正文叠加常驻高亮。要停止进行中的查询，可按 Ctrl+Shift+F 打开弹窗，点击停止按钮。

## 重建

Windows x64、Rust 1.99.1 MSVC、Visual Studio Build Tools 2022 的 x64 C++ 工具和 Windows SDK。在仓库根目录运行：

```powershell
cargo build --release --locked -p winc -p winc-pty -j 4
cargo test --locked -p winc-app --lib search_dialog -- --test-threads=1
cargo test --locked -p winc-editor --lib project_search
cargo test --locked -p winc-search -p winc-theme --lib
```

打包时复制 target/release 中的 winc.exe、winc-pty.exe 及仓库许可证文件，在旁边创建 data/config.json（内容为 `{}`），将本目录的两个主题复制到 data/themes。性能测试见 scripts/perf。
