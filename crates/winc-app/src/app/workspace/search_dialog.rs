//! 在文件中查找的对话框：标题行是标题、结果统计，右端是范围（项目、目录、当前文件或打开的文件）、「在底
//! 部显示」和关闭按钮。下面依次是查询框（右端是搜索选项和「过滤」）、文件掩码和「排除」、各处匹配和
//! 选中处的上下文。拖动标题行的空白处移动、拖动边缘改变大小，按 Esc、关闭按钮或打开一处结果时关闭。
//!
//! 「在面板中显示」把结果放进面板的「搜索」标签：顶部一行是查询和结果统计，左边是各处匹配，右边是
//! 选中处的上下文，与对话框共用查询、结果和选中项；面板标题栏上的「在对话框中打开」回到对话框。
//! 位置浮窗（书签、用法、定义）中按 `⌘↩` 把条目放进面板，每种条目一个标签，与「搜索」标签并列。

mod dock;
mod groups;
pub(crate) use groups::ResultRow;
pub(crate) mod preview;
pub(crate) mod rows;
mod session;

use std::path::PathBuf;
use std::time::Instant;

use cpui_render::Rect;
use winc_editor::{ProjectSearch, Query};

use super::picker::PICKER_ROW;
use super::*;
use crate::app::editor::definition::{Place, Places, PlacesKind};
use winc_layout::{PanelButton, PickerParts};

/// 对话框中输入框和预览标题行的高度（逻辑像素）。
const FIELD_H: f32 = 28.0;
const PREVIEW_HEAD: f32 = 30.0;
/// 卡片顶边到标题行里按钮的距离（逻辑像素）；标题行下面、输入框下面也留这么多。
const INSET: f32 = 12.0;
/// 卡片左右两边到内容的距离（逻辑像素），同其他对话框：输入框的边框、列表和预览中选中一行的
/// 底色、标题的左边、关闭按钮里叉的右边都在这条线上。
pub(crate) const SIDE: f32 = winc_theme::SETTINGS_PAD;
/// 快速打开面板的一行里，底色比行缩进的距离（逻辑像素，见 `draw_rows`）。
const ROW_INSET: f32 = 6.0;
/// 输入的文字、列表和预览的文件图标共用的左边（离卡片左边，逻辑像素）：输入框的边框往里
/// 8，列表的图标在行里缩进 `PICKER_ICON_X`。
const TEXT_X: f32 = SIDE - ROW_INSET + crate::app::PICKER_ICON_X;
/// 关闭按钮里叉的边长（逻辑像素）。
pub(crate) const CLOSE_MARK: f32 = 7.0;
/// 范围分段控件中一段的最小宽度与左右内边距（逻辑像素）。
const SEGMENT_MIN_W: f32 = 52.0;
const SEGMENT_PAD: f32 = 10.0;

/// 范围分段控件四段的文案（整个项目、目录、当前文件、打开的文件）。
pub(crate) fn search_scope_labels() -> [&'static str; 4] {
    [
        winc_i18n::t!("workspace-search-scope-project"),
        winc_i18n::t!("workspace-search-scope-directory"),
        winc_i18n::t!("workspace-search-scope-file"),
        winc_i18n::t!("workspace-search-scope-open"),
    ]
}
/// 预览区上下的留白（逻辑像素）。
pub(crate) const PREVIEW_PAD: f32 = 4.0;
/// 边缘上可以拖动改变大小的宽度（逻辑像素）。
const EDGE: f32 = 6.0;
/// 对话框的默认大小和最小大小（逻辑像素）。
const DEFAULT_SIZE: (f32, f32) = (760.0, 600.0);
const MIN_SIZE: (f32, f32) = (520.0, 360.0);

/// 对话框中可以点击的部位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPart {
    /// 标题行的空白处：按住拖动。
    Title,
    /// 右上角的关闭按钮。
    Close,
    /// 关闭按钮左边的「在底部显示」。
    Dock,
    /// 复制全部匹配行。
    CopyAll,
    /// 在编辑器中打开结果。
    OpenInEditor,
    /// 停止正在进行的搜索，只在搜索途中显示。
    Stop,
    /// 查询输入框。
    Query,
    Directory,
    Browse,
    Recursive,
    /// 提交当前查询。
    Search,
    /// 查询框右端的「过滤」：显示或隐藏文件掩码和「排除」。
    MaskToggle,
    /// 文件掩码输入框。
    Mask,
    /// 「排除」输入框。
    Exclude,
    /// 「排除」输入框右端的「搜索被忽略的文件」。
    Ignored,
    /// 范围：0 整个项目，1 目录，2 当前文件，3 打开的文件。
    Scope(usize),
    /// 搜索选项开关：0 区分大小写，1 全字匹配，2 正则。
    Option(usize),
    /// 结果列表中的一行。
    Row(usize),
    /// 文件分组的第一条命中索引。
    File(usize),
    /// 其余部分（预览区）。
    Body,
    /// 边缘：横向、纵向各自是 -1（左、上）、0 或 1（右、下）。
    Edge(i8, i8),
}

/// 「在文件中查找」的搜索范围：整个项目、指定目录、当前文件或打开的文件。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchScope {
    #[default]
    Project,
    Directory,
    File,
    Open,
}

impl SearchScope {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Project => 0,
            Self::Directory => 1,
            Self::File => 2,
            Self::Open => 3,
        }
    }
}

/// 对话框各部件的位置。
#[derive(Debug, Clone, Copy)]
pub(crate) struct DialogParts {
    pub card: Rect,
    /// 标题行：按住可以拖动对话框，从卡片顶边到 `bar` 的下沿。
    pub header: Rect,
    /// 标题行里放标题、结果统计和按钮的一条：左边是标题和结果统计，右端依次是范围、「在底部
    /// 显示」和关闭按钮。
    pub bar: Rect,
    pub close: Rect,
    pub dock: Rect,
    pub open_in_editor: Rect,
    pub copy_all: Rect,
    /// 范围左边的「停止搜索」，没有搜索在进行时宽度为 0。
    pub stop: Rect,
    /// 范围分段控件的底槽和其中的四段（整个项目、目录、当前文件、打开的文件）。
    pub track: Rect,
    pub scopes: [Rect; 4],
    /// 查询框、其中查询文字的区域、搜索选项开关和「过滤」。
    pub query_row: Rect,
    pub query: Rect,
    pub search: Rect,
    pub options: [Rect; 3],
    pub mask_toggle: Rect,
    pub directory: Rect,
    pub browse: Rect,
    pub recursive: Rect,
    /// 表单的校验错误或过滤范围说明，不占用旧结果的状态行。
    pub hint: Rect,
    /// 文件掩码的输入框；隐藏时高度为 0。
    pub mask: Rect,
    /// 「排除」的输入框和其中靠右的「搜索被忽略的文件」，隐藏时高度为 0。
    pub exclude: Rect,
    pub ignored_toggle: Rect,
    /// 结果列表，按快速打开面板的行排布。
    pub list: PickerParts,
    /// 预览的标题行（文件名和所在目录）和代码区。
    pub preview_head: Rect,
    pub preview: Rect,
}

/// 在文件中查找的对话框的状态；关闭后保留，下次打开沿用位置、大小、查询、选项和结果。
#[derive(Default)]
pub struct SearchDialog {
    pub(crate) open: bool,
    /// 拖动或改过大小后的位置；`None` 时在编辑区中居中。
    pub(crate) frame: Option<Rect>,
    pub(crate) query: crate::field::TextField,
    /// 文件掩码：逗号分隔的 glob；显示时只搜索匹配的文件。
    pub(crate) mask: crate::field::TextField,
    /// 「排除」：逗号分隔的 glob，不搜索匹配的文件。
    pub(crate) exclude: crate::field::TextField,
    /// 是否也搜索被忽略的文件。
    pub(crate) include_ignored: bool,
    /// 是否显示并应用文件掩码、「排除」和「搜索被忽略的文件」。
    pub(crate) mask_on: bool,
    /// 搜索范围：整个项目、目录、当前文件或打开的文件。
    pub(crate) scope: SearchScope,
    /// 目录草稿；切换范围时保留，提交时才解析并校验。
    pub(crate) directory: crate::field::TextField,
    /// 仅搜索指定目录的第一层。默认递归，兼容旧现场。
    pub(crate) shallow: bool,
    pub(crate) form_error: Option<String>,
    /// 范围是「当前文件」时搜索的文档（未命名文档也支持）。
    pub(crate) file_doc: Option<DocumentId>,
    pub(crate) engine: ProjectSearch,
    // 跳转时绑定文档版本；后续批次按路径插入，不能长存文件下标。
    target: Option<(DocumentId, u64, PathBuf, usize, usize)>,
    target_index: Option<usize>,
    pub(crate) case_sensitive: bool,
    pub(crate) whole_word: bool,
    pub(crate) regex: bool,
    /// 列出的各处匹配，沿用位置浮窗的条目。
    pub(crate) places: Option<Places>,
    /// 列出的条目序号（全部条目）。
    pub(crate) hits: Vec<usize>,
    pub(crate) groups: groups::Groups,
    /// 各条目匹配的长度（字符）。
    pub(crate) lens: Vec<usize>,
    version: Option<u64>,
    pub(crate) selected: usize,
    /// 在这批结果中选过一条：搜索途中插入新结果时选中项留在那一条上，否则停在第一条。
    pub(crate) picked: bool,
    pub(crate) scroll: f32,
    /// 预览区的内容。
    pub(crate) preview: preview::Preview,
    /// 结果各行的高亮状态，见 [`rows::RowStates`]。
    pub(crate) rows: rows::RowStates,
    /// 新的搜索还没有结果，列出的仍是上一次的结果（淡色显示）。
    pub(crate) stale: bool,
    /// 上一次的结果换成新的结果时回到第一条。
    reset_pending: bool,
    /// 面板里有「搜索」标签，列出查找结果。
    pub(crate) docked: bool,
    /// 列出的不是查找结果，而是从位置浮窗放进面板的书签、用法或定义（见
    /// [`App::pin_places`]）；再次查找时换回查找结果。
    pub(crate) pinned: Option<PlacesKind>,
    /// 列出的是书签时，排在最前的文档和列出时书签的摘要：书签增删或文档修改后重新列出（见
    /// [`App::refresh_pinned_bookmarks`]）。
    pinned_bookmarks: Option<PinnedBookmarks>,
    /// 放进面板的各种条目，每种一个标签，按放进来的先后排列。正在列出的一种的条目在上面各字段中，
    /// 它在这里的一项存着换下来的查找结果的列表；切换时互换（见 [`Listed`]）。
    pins: Vec<(PlacesKind, Listed)>,
    /// 面板正在显示结果标签（而不是终端）。
    pub(crate) in_panel: bool,
    /// 本次运行中移动过的结果标签各在哪一侧（右侧为真），最近移动的在后（见
    /// [`App::result_tab_right`]）。
    pub(crate) sides: Vec<(ResultTab, bool)>,
    /// Vim 模式中对话框处于普通模式：输入框按 `Esc` 进入，字母键在结果中移动而不输入查询（见
    /// [`App::vim_list_key`]）；回到输入、重新打开或点击输入框时结束。
    pub(crate) vim_normal: bool,
}

/// 面板里的一个结果标签：`None` 是「搜索」标签，其余是放进来的某一种条目。
pub(crate) type ResultTab = Option<PlacesKind>;

/// 一份列表：条目、选中项、滚动量，以及列出书签时排在最前的文档和书签的摘要（见
/// [`SearchDialog::pinned_bookmarks`]）。
#[derive(Default)]
struct Listed {
    places: Option<Places>,
    hits: Vec<usize>,
    lens: Vec<usize>,
    selected: usize,
    picked: bool,
    scroll: f32,
    bookmarks: Option<PinnedBookmarks>,
}

/// 辅助栏列出的书签：哪个文档的书签排在最前（见 [`App::bookmark_places`]），以及列出时整个
/// 工作区书签的摘要（见 [`App::bookmarks_digest`]）。摘要为 `None` 时下次唤醒就重新列出。
#[derive(Clone, Copy)]
struct PinnedBookmarks {
    first: Option<DocumentId>,
    digest: Option<u64>,
}

impl SearchDialog {
    /// 列出的条目与 `list` 互换，预览和各行的高亮状态重新生成。
    fn swap_list(&mut self, list: &mut Listed) {
        std::mem::swap(&mut self.places, &mut list.places);
        std::mem::swap(&mut self.hits, &mut list.hits);
        std::mem::swap(&mut self.lens, &mut list.lens);
        std::mem::swap(&mut self.selected, &mut list.selected);
        std::mem::swap(&mut self.picked, &mut list.picked);
        std::mem::swap(&mut self.scroll, &mut list.scroll);
        std::mem::swap(&mut self.pinned_bookmarks, &mut list.bookmarks);
        self.rows.reset();
        self.preview = Default::default();
        self.stale = false;
    }
}

/// 辅助栏的「搜索」标签中各部件的位置。
#[derive(Debug, Clone, Copy)]
pub(crate) struct DockParts {
    /// 顶部一行，与快速打开的输入行相同：放大镜、查询，右端是结果统计、搜索选项和导出按钮；
    /// `query` 是查询文字最多能占的区域。
    pub summary: Rect,
    pub query: Rect,
    /// 搜索选项左边的「停止搜索」，没有搜索在进行时宽度为 0。
    pub stop: Rect,
    pub options: [Rect; 3],
    pub actions_divider: Rect,
    pub copy_all: Rect,
    pub open_in_editor: Rect,
    /// 结果列表，按快速打开面板的行排布。
    pub list: PickerParts,
    /// 右边的预览区。
    pub preview: Rect,
}

impl SearchDialog {
    pub(crate) fn filters_visible(&self) -> bool {
        self.scope != SearchScope::File && self.mask_on
    }

    pub(crate) fn tree_scope(&self) -> bool {
        matches!(self.scope, SearchScope::Directory | SearchScope::Project)
    }

    fn query_of(&self) -> Query {
        let filter = |field: &crate::field::TextField| match self.filters_visible() {
            true => field.text().to_owned(),
            false => String::new(),
        };
        Query {
            text: self.query.text().to_owned(),
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
            include: filter(&self.mask),
            exclude: filter(&self.exclude),
            include_ignored: self.tree_scope() && self.mask_on && self.include_ignored,
            ..Query::default()
        }
    }
}

impl App {
    /// 默认使用显式提交的查找弹窗；保留用户明确选择的侧栏模式。
    pub(crate) fn search_style(&self) -> winc_config::SearchStyle {
        self.config
            .find_in_files
            .unwrap_or(winc_config::SearchStyle::Dialog)
    }

    /// 打开对话框：焦点在编辑区、有合适的选区（没有选区时为光标所在的词）时用它作为查询，否则
    /// 沿用上次的查询（见 [`Self::files_search_seed`]）；查询全选，焦点放进输入框。
    pub(in crate::app) fn open_search_dialog(&mut self) {
        let seed = self.files_search_seed();
        self.open_search_dialog_with(seed);
    }

    /// 从侧栏的搜索面板打开对话框，带上面板的查询、范围、过滤条件和搜索选项；面板没有查询时与
    /// [`Self::open_search_dialog`] 相同。
    pub(in crate::app) fn open_search_dialog_from_panel(&mut self) {
        let g = &self.panels.global;
        let query = g.query.text().to_owned();
        let include = match g.mask_applied() {
            true => g.include.text().trim().to_owned(),
            false => String::new(),
        };
        let exclude = g.exclude.text().trim().to_owned();
        let ignored = g.include_ignored;
        let (case, word, regex, open_only) = (g.case_sensitive, g.whole_word, g.regex, g.open_only);
        // 只搜索打开的文件时，目录仍是文件掩码，不能改为遍历整个目录。「排除」里有路径时同样如此：
        // 路径相对于工作区的根目录，而不是所选的目录。
        let whole = open_only || exclude.contains(['/', '\\']);
        let dir = (!whole && !include.is_empty() && !include.contains([',', '*', '?', '[', '{']))
            .then(|| {
                let root = self.editor.root()?;
                let rel = include.strip_prefix("./").unwrap_or(&include);
                let path = root.join(rel);
                winc_backend::fs::is_dir(&path).then_some(path)
            })
            .flatten();
        let d = &mut self.search_dialog;
        let scope = if open_only {
            SearchScope::Open
        } else if dir.is_some() {
            SearchScope::Directory
        } else {
            SearchScope::Project
        };
        let masked = dir.is_none() && !include.is_empty();
        (d.case_sensitive, d.whole_word, d.regex) = (case, word, regex);
        (d.scope, d.mask_on) = (scope, masked || !exclude.is_empty() || ignored);
        if d.mask_on {
            d.mask.set_text(if masked { &include } else { "" });
            d.exclude.set_text(&exclude);
            d.include_ignored = ignored;
        }
        if let Some(dir) = dir {
            d.directory.set_text(&dir.to_string_lossy());
        }
        if query.is_empty() {
            return self.open_search_dialog();
        }
        self.open_search_dialog_with(Some(query));
    }

    /// 打开对话框并限定在指定目录 `dir` 中搜索（如文件树右键「在文件夹中查找」）。
    pub(in crate::app) fn open_search_dialog_in_dir(&mut self, dir: PathBuf) {
        let seed = self.files_search_seed();
        let d = &mut self.search_dialog;
        d.scope = SearchScope::Directory;
        d.directory.set_text(&dir.to_string_lossy());
        self.open_search_dialog_with(seed);
    }

    /// 打开对话框，`seed` 有值时作为查询。
    pub(in crate::app) fn open_search_dialog_with(&mut self, seed: Option<String>) {
        // 对话框画在完整引用弹窗上面，弹窗不留在它下面接收滚轮和按键。
        self.close_log_refs_popover();
        self.sync_search_history_fields();
        let active_doc = self.active_searchable_document().map(|d| d.id);
        let dir = self
            .editor
            .active()
            .and_then(|doc| doc.path.as_deref()?.parent())
            .or_else(|| self.editor.root());
        let d = &mut self.search_dialog;
        d.open = true;
        d.form_error = None;
        if d.directory.text().is_empty()
            && let Some(dir) = dir
        {
            d.directory.set_text(&dir.to_string_lossy());
        }
        d.file_doc = active_doc;
        if d.scope == SearchScope::Project && self.editor.workspace.is_none() {
            d.scope = SearchScope::Open;
        }
        if let Some(seed) = seed
            && seed != d.query.text()
        {
            d.query.remember();
            d.query.set_text(&seed);
        }
        d.query.select_all();
        d.vim_normal = false;
        self.set_focus(Focus::SearchDialog);
        self.list_results();
        // 重新滚动，让选中的一行在对话框的列表中可见。
        let selected = self.search_dialog.selected;
        self.search_dialog_select(selected);
        self.reset_blink();
        self.request_redraw();
    }

    /// 返回当前激活的、支持单文件全文搜索的文本文档（排除终端、差异、表格与非文本文档）。
    pub(crate) fn active_searchable_document(&self) -> Option<&winc_editor::Document> {
        if self.combined_active() || self.table_find_active() {
            return None;
        }
        self.editor
            .active()
            .filter(|d| !d.terminal && d.title.is_none() && d.edits_text() && d.diff.is_none())
    }

    /// 把当前文件查找条的查询和选项直接送到辅助栏的「搜索」标签，列出当前文件的全部匹配。
    ///
    /// 支持已保存文件、未保存修改和未命名文档，即使未打开工作区也能使用。
    pub(in crate::app) fn dock_find_in_current_file(&mut self) {
        let Some(doc) = self.active_searchable_document() else {
            return self.flash(winc_i18n::t!("workspace-search-no-current"));
        };
        let doc_id = doc.id;
        let dir = doc
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .map(PathBuf::from);
        let query = self.bars.search.query.clone();
        if query.is_empty() {
            return self.flash(winc_i18n::t!("workspace-search-empty"));
        }
        let (case, word, regex) = (
            self.bars.search.case_sensitive,
            self.bars.search.whole_word,
            self.bars.search.regex,
        );
        self.close_search();
        self.list_results();
        let d = &mut self.search_dialog;
        d.query.remember();
        d.query.set_text(&query);
        (d.case_sensitive, d.whole_word, d.regex) = (case, word, regex);
        d.scope = SearchScope::File;
        d.file_doc = Some(doc_id);
        if d.directory.text().is_empty()
            && let Some(dir) = dir
        {
            d.directory.set_text(&dir.to_string_lossy());
        }
        self.submit_search_dialog();
    }

    /// 对话框是否处于 Vim 的普通模式（见 [`SearchDialog::vim_normal`]）：Vim 模式关掉以后不算。
    pub(crate) fn search_dialog_normal(&self) -> bool {
        self.vim.is_some() && self.search_dialog.vim_normal
    }

    /// 对话框中按 `Esc`：关闭对话框。Vim 模式中先进入普通模式，在结果中移动（见
    /// [`SearchDialog::vim_normal`]），普通模式中再按一次才关闭。
    pub(in crate::app) fn search_dialog_escape(&mut self) {
        if self.vim.is_some() && !self.search_dialog_normal() {
            self.search_dialog.vim_normal = true;
            self.request_redraw();
        } else {
            self.close_search_dialog();
        }
    }

    /// 关闭对话框，焦点回到编辑区。
    pub(in crate::app) fn close_search_dialog(&mut self) {
        self.search_dialog.open = false;
        self.search_dialog.query.remember();
        let query = self.search_dialog.query.text().to_owned();
        self.record_search_history(&query);
        if matches!(
            self.focus,
            Focus::SearchDialog | Focus::SearchDirectory | Focus::SearchMask | Focus::SearchExclude
        ) {
            self.set_focus(Focus::Editor);
        }
        self.request_redraw();
    }

    /// 所有表单编辑都只改变草稿，不干预正在执行或已完成的查询。
    pub(in crate::app) fn search_dialog_changed(&mut self) {
        self.search_dialog.form_error = None;
        self.request_redraw();
    }

    /// 相对路径以项目根目录为基准；无工作区时相对当前进程目录。
    fn search_directory(&self) -> Option<PathBuf> {
        let text = self.search_dialog.directory.text().trim().trim_matches('"');
        if text.is_empty() {
            return None;
        }
        let path = PathBuf::from(text);
        if path.is_absolute() || winc_backend::is_remote(&path) {
            Some(path)
        } else if let Some(root) = self.editor.root() {
            Some(root.join(path))
        } else {
            std::path::absolute(path).ok()
        }
    }

    pub(in crate::app) fn search_directory_picked(&mut self, path: PathBuf) {
        let d = &mut self.search_dialog;
        if d.open && d.scope == SearchScope::Directory {
            d.directory.set_text(&path.to_string_lossy());
            self.set_focus(Focus::SearchDirectory);
            self.search_dialog_changed();
        }
    }

    /// 校验失败时不切换标签、不取消现有任务，也不覆盖旧结果。
    pub(in crate::app) fn submit_search_dialog(&mut self) {
        if let Err(error) = self.run_search_dialog() {
            if !self.search_dialog.open {
                self.open_search_dialog_with(None);
            }
            self.search_dialog.form_error = Some(error.replace(['\r', '\n'], " "));
            return self.request_redraw();
        }
        let d = &mut self.search_dialog;
        d.query.remember();
        d.mask.remember();
        d.exclude.remember();
        d.directory.remember();
        // 提交时只移动搜索标签，终端及其他辅助标签保留各自的布局。
        self.move_aux_tab(crate::app::AuxTab::Result(None), false);
        self.dock_search_results();
    }

    /// 先收集本次查询所需的范围，再一次性替换任务。大文件快照在后台按需读取。
    fn run_search_dialog(&mut self) -> Result<(), String> {
        use winc_i18n::t;
        let query = self.search_dialog.query_of();
        if query.text.is_empty() {
            return Err(t!("workspace-search-empty").to_owned());
        }
        ProjectSearch::validate_query(&query)?;
        let scope = self.search_dialog.scope;
        let proxy = self.link.proxy.clone();
        let wake = move || {
            if let Some(proxy) = &proxy {
                let _ = proxy.send_event(UserEvent::Searched);
            }
        };
        if self.search_dialog.tree_scope() {
            let (root, extra) = if scope == SearchScope::Directory {
                let dir = self
                    .search_directory()
                    .filter(|dir| winc_backend::fs::is_dir(dir))
                    .ok_or_else(|| t!("workspace-search-invalid-directory").to_owned())?;
                (dir, Vec::new())
            } else {
                let root = self
                    .editor
                    .root()
                    .ok_or_else(|| t!("workspace-search-no-folder").to_owned())?;
                (root.to_path_buf(), self.extra_folders())
            };
            let dirty = self.dirty_ropes();
            self.list_results();
            let d = &mut self.search_dialog;
            d.engine.set_extra_folders(extra);
            d.engine
                .set_recursive(scope != SearchScope::Directory || !d.shallow);
            d.engine.start(&root, &query, dirty, wake);
        } else {
            let docs = if scope == SearchScope::File {
                let doc = self
                    .active_searchable_document()
                    .ok_or_else(|| t!("workspace-search-no-current").to_owned())?;
                let mut docs = winc_editor::OpenDocuments::default();
                docs.push(doc);
                self.search_dialog.file_doc = Some(doc.id);
                docs
            } else {
                let docs = self.open_search_documents();
                if docs.is_empty() {
                    return Err(t!("workspace-search-no-open").to_owned());
                }
                docs
            };
            self.list_results();
            let engine = &mut self.search_dialog.engine;
            engine.set_extra_folders(Vec::new());
            engine.start_in_documents(self.editor.root(), &query, docs, wake);
        }
        self.search_dialog.form_error = None;
        self.search_dialog.rows.reset();
        self.sync_search_dialog(true);
        Ok(())
    }

    /// 仅接收后台搜索的进展，不从尚未提交的表单启动任务。
    pub(in crate::app) fn poll_search_dialog(&mut self, now: Instant) -> Option<Instant> {
        self.refresh_pinned_bookmarks();
        let d = &mut self.search_dialog;
        let running = d.engine.is_running();
        d.engine.poll();
        // 即使这次没有新增命中，停止和完成状态也需要重绘。
        if running
            && (d.engine.total() == 0 || !d.engine.is_running())
            && (d.open || self.docked_search_shown())
        {
            self.request_redraw();
        }
        self.sync_search_dialog(false);
        // 列表显示在对话框里或辅助栏中时，推算看得到的各行的高亮状态。
        let list = match self.docked_parts() {
            Some(dock) if self.search_dialog.docked => Some(dock.list.list),
            _ => self
                .search_dialog
                .open
                .then(|| self.search_dialog_body_parts().list.list),
        };
        if let Some(list) = list {
            self.advance_row_states(list.h);
        }
        running.then_some(now + crate::app::GLOBAL_POLL)
    }

    /// 结果变化后重新生成列表；`reset` 为 `true` 时回到第一条。
    fn sync_search_dialog(&mut self, reset: bool) {
        let d = &mut self.search_dialog;
        if reset {
            d.target = None;
            d.target_index = None;
            d.preview.forget();
        }
        if d.pinned.is_some() {
            return;
        }
        let version = d.engine.version();
        if d.version == Some(version) && !reset {
            return;
        }
        d.version = Some(version);
        d.target_index = d.target.as_ref().and_then(|(_, _, path, _, _)| {
            d.engine.results.iter().position(|file| file.path == *path)
        });
        // 新的搜索还没有结果时留着上一次的结果，避免列表先变空再出现。
        let waiting = d.engine.is_running() && d.engine.results.is_empty();
        if waiting && !d.hits.is_empty() {
            d.stale = true;
            d.reset_pending |= reset;
            return self.request_redraw();
        }
        let reset = std::mem::take(&mut d.reset_pending) || reset;
        let previous_row = d.selected_row();
        d.stale = false;
        let picked = (d.places.as_ref())
            .filter(|_| d.picked && !reset)
            .and_then(|places| places.items.get(d.selected))
            .map(|place| (place.path.clone(), place.line, place.col));
        // 一次搜索中只会插入新的文件，已列出的文件的条目移过来，不重新生成。
        let mut listed = (d.places.take())
            .filter(|_| !reset)
            .map_or_else(Vec::new, |places| places.items)
            .into_iter()
            .peekable();
        let mut items = Vec::new();
        d.lens.clear();
        for file in &d.engine.results {
            d.lens.extend(file.matches.iter().map(|m| m.cols.len()));
            if listed
                .peek()
                .is_some_and(|p| p.path == file.path && p.relative == file.relative)
            {
                items.extend(listed.by_ref().take(file.matches.len()));
                continue;
            }
            for m in &file.matches {
                let start = m.preview[..m.highlight.start].chars().count();
                let len = m.preview[m.highlight.clone()].chars().count();
                items.push(Place {
                    path: file.path.clone(),
                    relative: file.relative.clone(),
                    line: m.line,
                    col: Some(m.cols.start),
                    protocol_range: None,
                    preview: m.preview.clone(),
                    marks: std::iter::once(start..start + len).collect(),
                });
            }
        }
        let kept = picked.and_then(|(path, line, col)| {
            (items.iter()).position(|p| p.line == line && p.col == col && p.path == path)
        });
        d.hits = (0..items.len()).collect();
        let query = d.engine.query().map_or("", |q| q.text.as_str());
        d.places = Some(Places::search(query.to_owned(), items));
        if reset {
            d.groups = Default::default();
        }
        d.groups.rebuild(&d.engine);
        if reset {
            d.selected = 0;
            d.picked = false;
            d.scroll = 0.0;
        } else if let Some(index) = kept {
            // 新结果按路径插入，选中的一条在列表中的位置随之移动，滚动量同样移动。
            d.selected = index;
            let moved = d.selected_row() as f32 - previous_row as f32;
            self.scroll_search_dialog(moved * PICKER_ROW);
        } else {
            d.selected = d.selected.min(d.hits.len().saturating_sub(1));
        }
        self.request_redraw();
    }

    /// 打开选中的一处并选中匹配的文字；在对话框中时关闭对话框，在辅助栏中时结果留着。新的搜索
    /// 还没有结果时不打开。
    pub(in crate::app) fn search_dialog_accept(&mut self) {
        let d = &self.search_dialog;
        // 列出的还是上一次的结果，不打开。
        if d.stale {
            return;
        }
        if d.header_selected() {
            return self.toggle_result_group(d.selected);
        }
        let Some(place) = d.places.as_ref().and_then(|p| p.items.get(d.selected)) else {
            return;
        };
        let (path, line, col) = (place.path.clone(), place.line, place.col.unwrap_or(0));
        let len = d.lens.get(d.selected).copied().unwrap_or(0);
        if let Some(pinned) = d.pinned_bookmarks {
            return self.open_bookmark(pinned.first, &path, line);
        }
        let search = d.pinned.is_none();
        let destination = path.clone();
        let jump = move |app: &mut App| {
            if !search {
                return app.jump_to(line, col, len);
            }
            app.set_focus(Focus::Editor);
            app.when_loaded(move |app| app.jump_search_hit(destination, line, col, len));
        };
        if self.search_dialog.open {
            self.close_search_dialog();
        }
        if let Some(id) = winc_editor::untitled_id(&path) {
            if let Some(index) = self.editor.index_of(id) {
                self.activate_tab(index);
                jump(self);
            } else {
                self.flash(winc_i18n::t!("workspace-search-outdated"));
            }
            return;
        }
        self.open_path_then(&path, jump);
    }

    fn jump_search_hit(&mut self, path: PathBuf, line: usize, col: usize, len: usize) {
        let Some(doc) = self.editor.active() else {
            return;
        };
        let d = &mut self.search_dialog;
        let Some(index) = d.engine.results.iter().position(|file| file.path == path) else {
            return;
        };
        let matches = &d.engine.results[index].matches;
        let at = matches.partition_point(|m| (m.line, m.cols.start) < (line, col));
        let Some(hit) = matches
            .get(at)
            .filter(|m| m.line == line && m.cols.start == col && m.cols.len() == len)
        else {
            return;
        };
        let text = doc.text();
        // 只校验预览里的命中片段，不提取整个超长行或多 MiB 正则命中。
        let valid = line < text.line_count() && {
            let span = text.line_span(line);
            let expected = &hit.preview[hit.highlight.clone()];
            let n = expected.chars().count();
            col <= span.len()
                && span.start + col + len <= text.end_pos()
                && (n != len
                    || text
                        .substring(span.start + col, span.start + col + n)
                        .chars()
                        .map(|c| if c.is_control() { ' ' } else { c })
                        .eq(expected.chars()))
        };
        if !valid {
            return self.flash(winc_i18n::t!("workspace-search-outdated"));
        }
        d.target = Some((doc.id, doc.revision, path, line, col));
        d.target_index = Some(index);
        self.go_to(line, col, len);
    }

    /// 只检查可见行的命中；文件内容变化后不再使用旧列号。
    pub(crate) fn log_marks(
        &self,
        doc: &winc_editor::Document,
        line: usize,
    ) -> Option<(&[winc_editor::LineMatch], Option<usize>)> {
        let d = &self.search_dialog;
        let (id, revision, _, current, col) = d.target.as_ref()?;
        if !d.docked || *id != doc.id || *revision != doc.revision {
            return None;
        }
        let all = &d.engine.results.get(d.target_index?)?.matches;
        let rest = &all[all.partition_point(|m| m.line < line)..];
        Some((
            &rest[..rest.partition_point(|m| m.line == line)],
            (*current == line).then_some(*col),
        ))
    }

    /// 焦点在辅助栏的「搜索」标签里：结果列表，或对话框关着时的查询。
    pub(in crate::app) fn focus_in_docked_search(&self) -> bool {
        match self.focus {
            Focus::SearchDock => true,
            Focus::SearchDialog | Focus::SearchMask | Focus::SearchExclude => {
                !self.search_dialog.open
            }
            _ => false,
        }
    }

    /// 辅助栏中的查询框有焦点（对话框关着，焦点在查询中）。
    pub(crate) fn docked_query_focused(&self) -> bool {
        self.focus == Focus::SearchDialog && !self.search_dialog.open && self.docked_search_shown()
    }

    /// 选中第 `index` 条并滚动到可见；超出范围时停在两端。
    pub(in crate::app) fn search_dialog_select(&mut self, index: usize) {
        let count = self.search_dialog.hits.len();
        if count == 0 {
            return;
        }
        let index = self.search_dialog.selectable(index.min(count - 1));
        let list = self.shown_list();
        let d = &mut self.search_dialog;
        d.picked |= index != d.selected;
        d.selected = index;
        let top = d.selected_row() as f32 * PICKER_ROW;
        if top < d.scroll {
            d.scroll = top;
        } else if top + PICKER_ROW > d.scroll + list.list.h {
            d.scroll = top + PICKER_ROW - list.list.h;
        }
        self.request_redraw();
    }

    /// 结果列表一页的行数。
    pub(in crate::app) fn search_dialog_page(&self) -> usize {
        let list = self.shown_list().list;
        ((list.h / PICKER_ROW).floor() as usize)
            .saturating_sub(1)
            .max(1)
    }

    /// 滚动结果列表 `dy`（逻辑像素，向下为正）。
    pub(in crate::app) fn scroll_search_dialog(&mut self, dy: f32) {
        let list = self.shown_list().list;
        let d = &mut self.search_dialog;
        let max = (d.row_count() as f32 * PICKER_ROW - list.h).max(0.0);
        d.scroll = (d.scroll + dy).clamp(0.0, max);
        self.request_redraw();
    }

    /// 横向滚动预览区的代码 `dx`（逻辑像素，向右滚动为负），范围按上一帧绘制的预览计算，见
    /// [`Hits::search_preview`](crate::app::hits::Hits::search_preview)；返回预览是否可以
    /// 横向滚动。
    pub(in crate::app) fn scroll_search_preview(&mut self, dx: f32) -> bool {
        let Some(preview) = self.hits.search_preview.filter(|p| p.max > 0.0) else {
            return false;
        };
        self.search_dialog.preview.x = Some((preview.scroll - dx).clamp(0.0, preview.max));
        self.request_redraw();
        true
    }

    /// 拖动预览区底部的水平滚动条：按鼠标横坐标 `x` 与按下时在滑块上的偏移 `grab` 更新横向滚动位置。
    pub(in crate::app) fn drag_search_preview_scrollbar(&mut self, x: f32, grab: f32) {
        let Some(preview) = self.hits.search_preview.filter(|p| p.max > 0.0) else {
            return;
        };
        let track = preview.area;
        let Some(thumb) =
            winc_layout::hscrollbar_thumb(track, preview.scroll, track.w + preview.max)
        else {
            return;
        };
        let to = winc_layout::scroll_for_thumb(track.x, track.w, thumb.w, x, grab, preview.max);
        self.search_dialog.preview.x = Some(to.clamp(0.0, preview.max));
        self.request_redraw();
    }

    /// 切换搜索选项（区分大小写、全字匹配、正则）。
    pub(in crate::app) fn toggle_search_dialog_option(&mut self, button: PanelButton) {
        let d = &mut self.search_dialog;
        match button {
            PanelButton::Case => d.case_sensitive ^= true,
            PanelButton::Word => d.whole_word ^= true,
            PanelButton::Regex => d.regex ^= true,
            _ => return,
        }
        self.search_dialog_changed();
    }

    /// 返回对话框的位置：拖动或改过大小后用记下的位置，否则在窗口中居中；都限制在窗口内。
    pub(crate) fn search_dialog_rect(&self) -> Rect {
        let window = self.layout.window;
        let rect = self.search_dialog.frame.unwrap_or_else(|| {
            let (w, h) = DEFAULT_SIZE;
            let (w, h) = (w.min(window.w - 48.0), h.min(window.h - 96.0));
            let x = window.x + (window.w - w) / 2.0;
            let y = (self.layout.editor.y + 24.0).min(window.bottom() - h - 24.0);
            Rect::new(x, y, w, h)
        });
        clamp_dialog(rect, window)
    }

    /// 返回对话框各部件的位置。
    ///
    /// 左右两边对齐在 [`SIDE`]：输入框的边框、列表和预览中选中一行的底色、标题的左边和关闭按钮
    /// 里叉的右边；输入的文字、列表和预览的图标在它往里的同一列（[`TEXT_X`]）。顶边到标题行、
    /// 标题行到输入框、输入框到列表都隔 [`INSET`]。
    pub(crate) fn search_dialog_parts(&self) -> DialogParts {
        let fonts = self.fonts();
        let font = cpui_render::Font::ui(self.fonts.ui_small);
        self.search_dialog_parts_with(|label| fonts.measure(font, label))
    }

    /// 仅读取不依赖范围分段宽度的区域（列表、预览等），避免重复测量文字或在绘制帧内借用字体系统。
    pub(super) fn search_dialog_body_parts(&self) -> DialogParts {
        self.search_dialog_parts_with(|_| 0.0)
    }

    /// 用调用方提供的文字测量函数计算对话框各部件的位置（绘制帧内须经 `frame.measure` 测量）。
    pub(crate) fn search_dialog_parts_with(
        &self,
        mut measure: impl FnMut(&str) -> f32,
    ) -> DialogParts {
        use crate::app::PICKER_PAD;
        use winc_theme::{BUTTON, BUTTON_GAP, DIALOG_GAP};
        let card = self.search_dialog_rect();
        let row = |y: f32, h: f32| Rect::new(card.x, y, card.w, h);
        // 列表、预览按快速打开面板的行排：行的底色从行内缩进 6，这里让行本身缩进 `SIDE - 6`。
        let lane = |y: f32, h: f32| {
            let inset = SIDE - ROW_INSET;
            Rect::new(card.x + inset, y, (card.w - 2.0 * inset).max(0.0), h)
        };
        let (x, w) = (card.x + SIDE, (card.w - 2.0 * SIDE).max(0.0));

        // 标题行（按住可以拖动）从卡片顶边算起，标题和按钮在离顶边 `INSET` 的一条里；右端从右
        // 往左：关闭、「在底部显示」、范围。
        let header = row(card.y, INSET + BUTTON);
        let bar = row(card.y + INSET, BUTTON);
        let button = |right: f32| Rect::new(right - BUTTON, bar.y, BUTTON, BUTTON);
        // 叉的右边对齐在 `SIDE`，按钮的悬停底色伸进边距；右端从右往左：关闭、「在底部显示」、
        // 「在编辑器中打开结果」、「复制全部匹配行」、范围。
        let close = button(card.right() - SIDE + (BUTTON - CLOSE_MARK) / 2.0);
        let dock = button(close.x - BUTTON_GAP);
        let open_in_editor = button(dock.x - BUTTON_GAP);
        let copy_all = button(open_in_editor.x - BUTTON_GAP);
        let mut widths = search_scope_labels().map(|label| {
            (measure(label) + SEGMENT_PAD * 2.0)
                .ceil()
                .max(SEGMENT_MIN_W)
        });
        // 左边留出「停止搜索」的位置。
        let max_inner = (copy_all.x - 8.0 - (card.x + SIDE) - 4.0 - 8.0 - BUTTON).max(0.0);
        let sum: f32 = widths.iter().sum();
        if sum > max_inner && sum > 0.0 {
            let scale = max_inner / sum;
            widths = widths.map(|sw| (sw * scale).floor());
        }
        let track_w = widths.iter().sum::<f32>() + 4.0;
        let track = Rect::new(
            copy_all.x - 8.0 - track_w,
            bar.y + (bar.h - FIELD_H) / 2.0,
            track_w,
            FIELD_H,
        );
        let stop = if self.search_dialog.engine.is_running() {
            button(track.x - 8.0)
        } else {
            Rect::new(track.x, bar.y, 0.0, 0.0)
        };
        let mut sx = track.x + 2.0;
        let scopes = widths.map(|sw| {
            let rect = Rect::new(sx, track.y + 2.0, sw, track.h - 4.0);
            sx += sw;
            rect
        });

        // 查询框内靠右依次是三个开关和「过滤」，都是正方形。
        let query_row = Rect::new(x, bar.bottom() + DIALOG_GAP, w, FIELD_H);
        let side = FIELD_H - 6.0;
        let square = |right: f32| Rect::new(right - side, query_row.y + 3.0, side, side);
        let search = square(query_row.right() - 3.0);
        let d = &self.search_dialog;
        let mask_toggle = if d.scope == SearchScope::File {
            Rect::new(search.x, search.y, 0.0, 0.0)
        } else {
            square(search.x - BUTTON_GAP)
        };
        let regex = square(mask_toggle.x - BUTTON_GAP);
        let word = square(regex.x - BUTTON_GAP);
        let case = square(word.x - BUTTON_GAP);
        let text_x = card.x + TEXT_X;
        let query = Rect::new(
            text_x,
            query_row.y,
            (case.x - 8.0 - text_x).max(0.0),
            FIELD_H,
        );
        let (directory, browse, recursive) = if d.scope == SearchScope::Directory {
            let y = query_row.bottom() + DIALOG_GAP;
            let rw = (measure(winc_i18n::t!("workspace-search-recursive")) + 30.0).min(w * 0.45);
            let recursive = Rect::new(x + w - rw, y, rw, FIELD_H);
            let browse = Rect::new(recursive.x - FIELD_H, y, FIELD_H, FIELD_H);
            let directory = Rect::new(x, y, (browse.x - x - BUTTON_GAP).max(0.0), FIELD_H);
            (directory, browse, recursive)
        } else {
            (Rect::default(), Rect::default(), Rect::default())
        };
        let main = if directory.h > 0.0 {
            directory
        } else {
            query_row
        };
        let mask_h = if d.filters_visible() { FIELD_H } else { 0.0 };
        let mask = Rect::new(x, main.bottom() + DIALOG_GAP, w, mask_h);
        let gap = if mask_h > 0.0 { DIALOG_GAP } else { 0.0 };
        let exclude = Rect::new(x, mask.bottom() + gap, w, mask_h);
        let ignored_toggle = match mask_h > 0.0 && d.tree_scope() {
            true => Rect::new(search.x, exclude.y + 3.0, side, side),
            false => Rect::new(exclude.right() - 8.0, exclude.y, 0.0, 0.0),
        };
        let fields = if mask_h > 0.0 { exclude } else { main };
        let hint = Rect::new(x, fields.bottom() + 3.0, w, 21.0);

        // 输入框下面隔一条分隔线是各处匹配，再下面是预览，一直到卡片底边：预览同编辑区一样，
        // 放不下的最后一行露出一部分，底下不留成段的空白。
        let top = hint.bottom() + 4.0;
        let bottom = card.bottom() - RADIUS_CARD / 2.0;
        // 列表和预览平分剩下的高度；列表放整数行，不露出半行，零头归预览。
        let rows = (((bottom - top) / 2.0 - 2.0 * PICKER_PAD) / PICKER_ROW)
            .floor()
            .max(1.0);
        let list_h = rows * PICKER_ROW + 2.0 * PICKER_PAD;
        let list = PickerParts {
            bar: lane(top, 0.0),
            actions: lane(top, 0.0),
            list: lane(top + PICKER_PAD, (list_h - 2.0 * PICKER_PAD).max(0.0)),
            footer: lane(top + list_h, 0.0),
        };
        let preview_head = lane(top + list_h, PREVIEW_HEAD);
        let preview = lane(
            preview_head.bottom(),
            (bottom - preview_head.bottom()).max(0.0),
        );
        DialogParts {
            card,
            header,
            bar,
            close,
            dock,
            open_in_editor,
            copy_all,
            stop,
            track,
            scopes,
            query_row,
            query,
            search,
            options: [case, word, regex],
            mask_toggle,
            directory,
            browse,
            recursive,
            hint,
            mask,
            exclude,
            ignored_toggle,
            list,
            preview_head,
            preview,
        }
    }

    /// 对话框和辅助栏中较大的预览区放得下的行数。
    pub(crate) fn search_dialog_preview_lines(&self) -> usize {
        let dialog = self
            .search_dialog
            .open
            .then(|| self.search_dialog_body_parts().preview.h);
        let dock = self.docked_parts().map(|dock| dock.preview.h);
        let h = dialog.into_iter().chain(dock).fold(0.0, f32::max) - 2.0 * PREVIEW_PAD;
        // 最后一行可能只露出一部分，也要取来（见 `draw_context`）。
        (h / self.fonts.line_height).ceil().max(1.0) as usize
    }

    /// 返回 (`x`, `y`) 处的部位；不在对话框上时返回 `None`。
    pub(crate) fn search_dialog_part_at(&self, x: f32, y: f32) -> Option<DialogPart> {
        if !self.search_dialog.open {
            return None;
        }
        let parts = self.search_dialog_parts();
        let card = parts.card;
        let grow = Rect::new(
            card.x - EDGE,
            card.y - EDGE,
            card.w + 2.0 * EDGE,
            card.h + 2.0 * EDGE,
        );
        if !grow.contains(x, y) {
            return None;
        }
        let side = |at: f32, low: f32, high: f32| {
            if at < low + EDGE {
                -1
            } else if at > high - EDGE {
                1
            } else {
                0
            }
        };
        let edge = (
            side(x, card.x, card.right()),
            side(y, card.y, card.bottom()),
        );
        if edge != (0, 0) {
            return Some(DialogPart::Edge(edge.0, edge.1));
        }
        if parts.close.contains(x, y) {
            return Some(DialogPart::Close);
        }
        if parts.search.contains(x, y) {
            return Some(DialogPart::Search);
        }
        if let Some(i) = parts.options.iter().position(|r| r.contains(x, y)) {
            return Some(DialogPart::Option(i));
        }
        if parts.mask_toggle.contains(x, y) {
            return Some(DialogPart::MaskToggle);
        }
        if parts.dock.contains(x, y) {
            return Some(DialogPart::Dock);
        }
        if parts.open_in_editor.contains(x, y) {
            return Some(DialogPart::OpenInEditor);
        }
        if parts.copy_all.contains(x, y) {
            return Some(DialogPart::CopyAll);
        }
        if parts.stop.contains(x, y) {
            return Some(DialogPart::Stop);
        }
        if parts.query_row.contains(x, y) {
            return Some(DialogPart::Query);
        }
        if parts.directory.contains(x, y) {
            return Some(DialogPart::Directory);
        }
        if parts.browse.contains(x, y) {
            return Some(DialogPart::Browse);
        }
        if parts.recursive.contains(x, y) {
            return Some(DialogPart::Recursive);
        }
        if parts.mask.contains(x, y) {
            return Some(DialogPart::Mask);
        }
        if parts.ignored_toggle.contains(x, y) {
            return Some(DialogPart::Ignored);
        }
        if parts.exclude.contains(x, y) {
            return Some(DialogPart::Exclude);
        }
        if let Some(i) = parts.scopes.iter().position(|r| r.contains(x, y)) {
            return Some(DialogPart::Scope(i));
        }
        if parts.header.contains(x, y) {
            return Some(DialogPart::Title);
        }
        let row = parts
            .list
            .row_at(y, winc_layout::drawn_scroll(self.search_dialog.scroll));
        if let Some(part) = row.and_then(|i| self.search_dialog.row_part(i)) {
            return Some(part);
        }
        Some(DialogPart::Body)
    }

    pub(in crate::app) fn cycle_search_dialog_focus(&mut self, reverse: bool) {
        let d = &self.search_dialog;
        if !d.open || d.scope == SearchScope::File {
            return;
        }
        let dir = d.scope == SearchScope::Directory;
        let next = match (self.focus, reverse) {
            (Focus::SearchDialog, false) if dir => Focus::SearchDirectory,
            (Focus::SearchDirectory, true) | (Focus::SearchExclude, false) => Focus::SearchDialog,
            (Focus::SearchMask, true) if dir => Focus::SearchDirectory,
            (Focus::SearchMask, true) => Focus::SearchDialog,
            (Focus::SearchDialog, true) | (Focus::SearchMask, false) => Focus::SearchExclude,
            _ => Focus::SearchMask,
        };
        if !d.mask_on && matches!(next, Focus::SearchMask | Focus::SearchExclude) {
            self.toggle_search_mask();
        }
        self.set_focus(next);
        self.reset_blink();
        self.request_redraw();
    }

    /// 显示或隐藏文件掩码和「排除」：显示时焦点移进掩码框，隐藏后不再过滤。
    pub(in crate::app) fn toggle_search_mask(&mut self) {
        let d = &mut self.search_dialog;
        if d.scope == SearchScope::File {
            return;
        }
        d.mask_on ^= true;
        let focus = if d.mask_on {
            Focus::SearchMask
        } else {
            Focus::SearchDialog
        };
        self.set_focus(focus);
        self.reset_blink();
        self.search_dialog_changed();
    }

    /// 处理在部位 `part` 上按下鼠标左键。
    pub(in crate::app) fn press_search_dialog(&mut self, part: DialogPart, x: f32, y: f32) {
        let rect = self.search_dialog_rect();
        match part {
            DialogPart::Search => return self.submit_search_dialog(),
            DialogPart::Dock => return self.dock_search_results(),
            DialogPart::CopyAll => return self.copy_all_docked_results(),
            DialogPart::OpenInEditor => {
                if self.docked_has_results() {
                    self.close_search_dialog();
                    self.open_docked_results_in_editor();
                }
                return;
            }
            DialogPart::Close => return self.close_search_dialog(),
            DialogPart::Stop => self.search_dialog.engine.stop(),
            DialogPart::Title => {
                self.pointer.drag = Drag::SearchDialog {
                    grab: (x - rect.x, y - rect.y),
                };
            }
            DialogPart::Edge(h, v) => {
                self.pointer.drag = Drag::SearchDialogEdge {
                    edge: (h, v),
                    from: (x, y),
                    rect,
                };
            }
            DialogPart::Option(i) => {
                let buttons = [PanelButton::Case, PanelButton::Word, PanelButton::Regex];
                self.toggle_search_dialog_option(buttons[i]);
            }
            DialogPart::File(first) => return self.toggle_result_group(first),
            DialogPart::Row(i) => {
                let double = self.click_count(x, y) == 2;
                self.search_dialog.picked = true;
                self.search_dialog_select(i);
                if double {
                    self.set_focus(Focus::SearchDialog);
                    return self.search_dialog_accept();
                }
            }
            DialogPart::Query => {
                self.search_dialog.vim_normal = false;
                self.set_focus(Focus::SearchDialog);
                self.click_field(x, y);
            }
            DialogPart::Browse => {
                let dir = self
                    .search_directory()
                    .filter(|path| !winc_backend::is_remote(path));
                return self.pick(crate::app::Pick::SearchDirectory(dir));
            }
            DialogPart::Recursive => {
                self.search_dialog.shallow ^= true;
                self.search_dialog_changed();
            }
            DialogPart::Directory | DialogPart::Mask | DialogPart::Exclude => {
                self.search_dialog.vim_normal = false;
                self.set_focus(match part {
                    DialogPart::Directory => Focus::SearchDirectory,
                    DialogPart::Mask => Focus::SearchMask,
                    _ => Focus::SearchExclude,
                });
                self.click_field(x, y);
                return self.request_redraw();
            }
            DialogPart::MaskToggle => return self.toggle_search_mask(),
            DialogPart::Ignored => {
                self.search_dialog.include_ignored ^= true;
                self.search_dialog_changed();
            }
            DialogPart::Scope(i) => {
                let d = &mut self.search_dialog;
                let scope = match i {
                    0 if self.editor.workspace.is_some() => SearchScope::Project,
                    1 => SearchScope::Directory,
                    2 => SearchScope::File,
                    3 => SearchScope::Open,
                    _ => d.scope,
                };
                if d.scope != scope {
                    d.scope = scope;
                    self.set_focus(Focus::SearchDialog);
                    self.search_dialog_changed();
                }
            }
            DialogPart::Body => {}
        }
        // 焦点已在表单中时留在原处。
        if !matches!(
            self.focus,
            Focus::SearchDialog | Focus::SearchDirectory | Focus::SearchMask | Focus::SearchExclude
        ) {
            self.set_focus(Focus::SearchDialog);
        }
        self.reset_blink();
        self.request_redraw();
    }

    /// 拖动标题行：左上角移到 (`x`, `y`) 减去按下处 `grab`。
    pub(in crate::app) fn move_search_dialog(&mut self, x: f32, y: f32, grab: (f32, f32)) {
        let rect = self.search_dialog_rect();
        let moved = Rect::new(x - grab.0, y - grab.1, rect.w, rect.h);
        self.search_dialog.frame = Some(clamp_dialog(moved, self.layout.window));
        self.request_redraw();
    }

    /// 拖动边缘改变大小：`edge` 是拖动的边，`start` 是按下时的位置和对话框。
    pub(in crate::app) fn resize_search_dialog(
        &mut self,
        (x, y): (f32, f32),
        edge: (i8, i8),
        (from, rect): ((f32, f32), Rect),
    ) {
        let (dx, dy) = (x - from.0, y - from.1);
        let (mut left, mut top, mut right, mut bottom) =
            (rect.x, rect.y, rect.right(), rect.bottom());
        match edge.0 {
            -1 => left = (left + dx).min(right - MIN_SIZE.0),
            1 => right = (right + dx).max(left + MIN_SIZE.0),
            _ => {}
        }
        match edge.1 {
            -1 => top = (top + dy).min(bottom - MIN_SIZE.1),
            1 => bottom = (bottom + dy).max(top + MIN_SIZE.1),
            _ => {}
        }
        let resized = Rect::new(left, top, right - left, bottom - top);
        self.search_dialog.frame = Some(clamp_dialog(resized, self.layout.window));
        self.request_redraw();
    }

    /// 加载选中处的预览（见 [`SearchDialog::preview`]）。
    pub(crate) fn load_search_preview(&mut self) {
        let d = &self.search_dialog;
        let Some(place) = d.places.as_ref().and_then(|p| p.items.get(d.selected)) else {
            return;
        };
        let at = (place.path.clone(), place.line);
        let first = d.pinned_bookmarks.and_then(|pinned| pinned.first);
        let count = self.search_dialog_preview_lines();
        let mut preview = std::mem::take(&mut self.search_dialog.preview);
        self.load_preview(&mut preview, at, first, count);
        self.search_dialog.preview = preview;
    }
}

/// 把对话框限制在窗口 `window` 之内，并保证不小于最小大小（窗口放得下时）。
fn clamp_dialog(rect: Rect, window: Rect) -> Rect {
    let w = rect.w.max(MIN_SIZE.0).min(window.w - 16.0).max(0.0);
    let h = rect.h.max(MIN_SIZE.1).min(window.h - 16.0).max(0.0);
    let x = rect.x.clamp(
        window.x + 8.0,
        (window.right() - 8.0 - w).max(window.x + 8.0),
    );
    let y = rect.y.clamp(
        window.y + 8.0,
        (window.bottom() - 8.0 - h).max(window.y + 8.0),
    );
    Rect::new(x.round(), y.round(), w.round(), h.round())
}
