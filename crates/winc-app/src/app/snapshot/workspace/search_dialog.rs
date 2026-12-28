//! 按设置打开、放进底部面板、文件掩码和范围、预览的缓存、结果列表的滚动条。

use winc_keymap::Action;

use super::*;

#[test]
fn search_dialog_archived_hit_navigates_after_repeated_expansion() {
    use crate::app::workspace::search_dialog::{DialogPart, SearchScope};
    let mut app = blank_app(false);
    app.editor.open_untitled_with("events.log", "14:20:00 INFO  连接成功\r\n14:20:01 WARN  请求超时\r\n14:20:02 ERROR 连接已断开\r\n14:20:03 INFO  重新连接\r\n14:20:04 WARN  等待超时\r\n14:20:05 ERROR 连接超时");
    paint(&mut app);
    for query in ["INFO", "ERROR", "超时"] {
        app.open_search_dialog_with(Some(query.to_owned()));
        app.search_dialog.scope = SearchScope::File;
        app.submit_search_dialog();
        app.search_dialog.engine.wait();
        app.poll_search_dialog(Instant::now());
    }
    app.terminal.primary.motion = None;
    app.terminal.other.motion = None;
    app.relayout();
    assert_eq!(app.search_dialog.hits.len(), 3);
    for count in [5, 3, 5] {
        app.press_docked_search(DialogPart::QueryHeader(1), 0.0, 0.0);
        assert_eq!(app.search_dialog.hits.len(), count);
    }
    app.press_docked_search(DialogPart::Row(3), 0.0, 0.0);
    let doc = app.editor.active().unwrap();
    assert_eq!(
        doc.text_range(doc.selection.from(), doc.selection.to())
            .as_deref(),
        Some("ERROR")
    );
    assert_eq!(app.search_dialog.query_title(0), "超时");
    shoot_if_asked(&mut app, "v3-results");
    app.open_search_dialog_with(None);
    app.toggle_search_dialog_history();
    shoot_if_asked(&mut app, "v3-history");
}

#[test]
fn search_dialog_history_select_delete_clear_and_submission_persist() {
    use crate::app::workspace::search_dialog::{DialogPart, SearchScope};
    let mut app = blank_app(false);
    app.editor.open_untitled_with("test.log", "old\nnew");
    app.state.search_history = vec!["new".into(), "old".into()];
    paint(&mut app);
    app.open_search_dialog_with(Some("draft".into()));
    app.search_dialog.scope = SearchScope::File;
    let parts = app.search_dialog_parts();
    let (x, y) = (parts.history.x + 2.0, parts.history.y + 2.0);
    assert_eq!(app.search_dialog_part_at(x, y), Some(DialogPart::History));
    app.press_search_dialog(DialogPart::History, x, y);
    paint(&mut app);
    let layout = app
        .dialog_history_parts(&app.search_dialog_parts())
        .unwrap();
    assert_eq!(layout.count, 2);
    let row = layout.row(1);
    assert_eq!(
        app.search_dialog_part_at(row.x + 3.0, row.y + 3.0),
        Some(DialogPart::HistoryPick(1))
    );
    let remove = layout.remove(1);
    assert_eq!(
        app.search_dialog_part_at(remove.x + 3.0, remove.y + 3.0),
        Some(DialogPart::HistoryRemove(1))
    );
    app.press_search_dialog(DialogPart::HistoryPick(1), row.x, row.y);
    assert_eq!(app.search_dialog.query.text(), "old");
    assert!(app.search_dialog.engine.query().is_none());
    assert!(!app.search_dialog.history.open);
    app.submit_search_dialog();
    assert_eq!(app.state.search_history, vec!["old", "new"]);
    app.open_search_dialog_with(None);
    app.press_search_dialog(DialogPart::History, 0.0, 0.0);
    app.press_search_dialog(DialogPart::HistoryRemove(0), 0.0, 0.0);
    assert_eq!(app.state.search_history, vec!["new"]);
    assert!(app.search_dialog.history.open);
    app.press_search_dialog(DialogPart::HistoryClear, 0.0, 0.0);
    assert!(app.state.search_history.is_empty());
    app.close_search_dialog();
    assert!(app.state.search_history.is_empty());
    app.open_search_dialog_with(None);
    app.press_search_dialog(DialogPart::History, 0.0, 0.0);
    paint(&mut app);
    assert_eq!(
        app.dialog_history_parts(&app.search_dialog_parts())
            .unwrap()
            .count,
        0
    );
}

#[test]
fn search_dialog_history_pages_all_entries_and_retains_up_down_recall() {
    use crate::app::workspace::search_dialog::DialogPart;
    let mut app = blank_app(false);
    app.state.search_history = (0..50).map(|i| format!("query-{i}")).collect();
    paint(&mut app);
    app.open_search_dialog_with(Some("draft".into()));
    app.edit_field(|field| field.recall(true));
    assert_eq!(app.search_dialog.query.text(), "query-0");
    app.press_search_dialog(DialogPart::History, 0.0, 0.0);
    app.move_dialog_history(false, 49);
    let parts = app.search_dialog_parts();
    let layout = app.dialog_history_parts(&parts).unwrap();
    assert_eq!(app.search_dialog.history.selected, 49);
    assert!(layout.first > 0 && layout.first + layout.count == 50);
    assert!(layout.card.bottom() <= app.layout.window.bottom());
    paint(&mut app);
    app.pick_dialog_history(49);
    assert_eq!(app.search_dialog.query.text(), "query-49");
    assert!(app.search_dialog.engine.query().is_none());
}

#[test]
fn search_dialog_without_workspace_browses_and_remembers_directory() {
    use crate::app::workspace::search_dialog::{DialogPart, SearchScope};
    let dir = sample_folder("search-dialog-outside");
    std::fs::write(dir.join("one.log"), "needle").unwrap();
    std::fs::write(dir.join("src/two.log"), "needle").unwrap();
    std::fs::write(dir.join("skip.log"), "needle").unwrap();
    std::fs::write(dir.join(".ignore"), "skip.log\n").unwrap();
    let mut app = blank_app(false);
    paint(&mut app);
    app.open_search_dialog();
    assert_eq!(app.search_dialog.scope, SearchScope::Open);
    app.search_dialog.query.set_text("needle");
    for i in [3, 2, 1] {
        app.press_search_dialog(DialogPart::Scope(i), 0.0, 0.0);
        app.submit_search_dialog();
        assert!(app.search_dialog.form_error.is_some());
        assert!(app.search_dialog.open && app.search_dialog.engine.query().is_none());
    }
    app.cycle_search_dialog_focus(false);
    assert_eq!(app.focus, Focus::SearchDirectory);
    app.on_picked(crate::app::Pick::SearchDirectory(None), Some(dir.clone()));
    assert!(app.editor.root().is_none());
    assert_eq!(
        app.search_dialog.directory.text(),
        dir.to_string_lossy().as_ref()
    );
    app.toggle_search_mask();
    app.edit_field(|field| field.insert("*.log, *.txt"));
    paint(&mut app);
    let parts = app.search_dialog_parts();
    for (rect, expected) in [
        (parts.directory, DialogPart::Directory),
        (parts.browse, DialogPart::Browse),
        (parts.recursive, DialogPart::Recursive),
    ] {
        assert_eq!(
            app.search_dialog_part_at(rect.x + 2.0, rect.y + 2.0),
            Some(expected)
        );
    }
    app.press_search_dialog(DialogPart::Recursive, 0.0, 0.0);
    assert!(app.search_dialog.engine.query().is_none());
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert_eq!(app.search_dialog.hits.len(), 1);
    let session = winc_config::AuxSession {
        tabs: vec![(winc_config::AuxKind::Search, false)],
        search: app.search_session(),
        ..Default::default()
    };
    app.open_search_dialog_with(None);
    app.press_search_dialog(DialogPart::Recursive, 0.0, 0.0);
    app.press_search_dialog(DialogPart::Ignored, 0.0, 0.0);
    assert_eq!(app.search_dialog.hits.len(), 1);
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert_eq!(app.search_dialog.hits.len(), 3);
    app.restore_result_tabs(Some(&session));
    app.show_restored_result(None);
    app.poll_search_dialog(Instant::now());
    assert!(app.search_dialog.engine.query().is_none());
    assert_eq!(app.search_session(), session.search);
    assert!(app.search_dialog.shallow && !app.search_dialog.include_ignored);
    assert!(app.editor.root().is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_statistics_count_all_searched_files_not_only_files_with_hits() {
    use winc_i18n::t;
    let dir = search_folder("search-dialog-searched-count");
    for i in 0..10 {
        std::fs::write(
            dir.join(format!("extra-{i}.log")),
            format!("nothing to match {i}\n"),
        )
        .unwrap();
    }
    let mut app = app_with(&dir, false);
    paint(&mut app);
    app.open_search_dialog_with(Some("config".into()));
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());

    let engine = &app.search_dialog.engine;
    assert_eq!(engine.results.len(), 3);
    assert_eq!(engine.total(), 8);
    assert_eq!(engine.scanned(), 19);
    let stats = app.search_dialog.query_statistics(0);
    let expected = t!(
        "workspace-search-summary",
        files = 19usize,
        total = 8usize,
        more = ""
    );
    assert!(stats.starts_with(&expected), "{stats}");
    assert!(!stats.contains("3 个文件中有"), "{stats}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_dialog_invalid_draft_preserves_results_and_file_scope_ignores_filters() {
    use crate::app::workspace::search_dialog::DialogPart;
    let dir = search_folder("search-dialog-form-invalid");
    let mut app = app_with(&dir, false);
    app.open_path(&dir.join("a.txt"));
    app.run(Command::Insert("needle\n".into()));
    paint(&mut app);
    app.open_search_dialog_with(Some("config".into()));
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    let version = app.search_dialog.engine.version();
    app.open_search_dialog_with(None);
    for (text, pattern, mask) in [("", false, ""), ("[", true, ""), ("needle", false, "[z-a]")] {
        app.search_dialog.query.set_text(text);
        app.search_dialog.regex = pattern;
        app.search_dialog.mask_on = true;
        app.search_dialog.mask.set_text(mask);
        app.submit_search_dialog();
        assert!(app.search_dialog.open && app.search_dialog.form_error.is_some());
        assert_eq!(app.search_dialog.engine.version(), version);
        assert_eq!(app.search_dialog.engine.query().unwrap().text, "config");
    }
    app.press_search_dialog(DialogPart::Scope(2), 0.0, 0.0);
    assert!(app.search_dialog.form_error.is_none());
    assert_eq!(app.search_dialog_parts().mask.h, 0.0);
    assert_eq!(app.search_dialog_parts().mask_toggle.w, 0.0);
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert_eq!(app.search_dialog.hits.len(), 1);
    assert!(app.search_dialog.engine.query().unwrap().include.is_empty());
    assert!(app.search_session().unwrap().current_file);
    std::fs::remove_dir_all(dir).unwrap();
}

/// 查询、掩码和排除条件的编辑均保留已提交结果，包含清空查询和停靠后的查询输入。
#[test]
fn search_dialog_edits_keep_committed_results_until_submit() {
    let dir = search_folder("search-dialog-explicit-submit");
    let mut app = app_with(&dir, false);
    paint(&mut app);
    app.open_search_dialog();
    app.search_dialog.query.set_text("config");
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    let before = app.search_dialog.hits.len();
    assert!(before > 1);
    assert!(app.docked_search_shown());
    app.open_search_dialog_with(None);
    app.search_dialog_select(1);

    app.search_dialog.query.select_all();
    app.edit_field(|f| f.insert("load_config"));
    app.poll_search_dialog(Instant::now() + std::time::Duration::from_secs(2));
    assert!(!app.search_dialog.engine.is_running());
    assert_eq!(app.search_dialog.engine.query().unwrap().text, "config");
    assert_eq!(app.search_dialog.hits.len(), before);
    assert_eq!(app.search_dialog.selected, 1);
    assert!(!app.search_dialog.stale);

    app.toggle_search_mask();
    app.edit_field(|f| f.insert("*.rs"));
    app.set_focus(Focus::SearchExclude);
    app.edit_field(|f| f.insert("missing/**"));
    assert!(app.search_dialog.engine.query().unwrap().include.is_empty());
    assert!(app.search_dialog.engine.query().unwrap().exclude.is_empty());

    app.dock_search_results();
    app.set_focus(Focus::SearchDialog);
    app.search_dialog.query.select_all();
    app.edit_field(|f| f.delete(crate::field::Unit::Char, false));
    assert!(app.search_dialog.query.text().is_empty());
    app.poll_search_dialog(Instant::now() + std::time::Duration::from_secs(2));
    assert_eq!(app.search_dialog.hits.len(), before);
    assert_eq!(app.search_dialog.engine.query().unwrap().text, "config");
    app.open_docked_results_in_editor();
    let exported = app
        .editor
        .active()
        .unwrap()
        .text_range(0, usize::MAX)
        .unwrap();
    assert!(exported.contains("config"));

    app.search_dialog.query.set_text("load_config");
    app.submit_search_dialog();
    assert!(!app.search_dialog.open);
    assert_eq!(
        app.search_dialog.engine.query().unwrap().text,
        "load_config"
    );
    assert_eq!(app.search_dialog.engine.query().unwrap().include, "*.rs");
    assert_eq!(
        app.search_dialog.engine.query().unwrap().exclude,
        "missing/**"
    );
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert!(app.search_dialog.hits.len() < before);
    std::fs::remove_dir_all(dir).unwrap();
}

/// 浮窗搜索按钮能命中并提交，选项和目录变化需再次提交。
#[test]
fn search_dialog_button_submits_but_option_and_directory_changes_wait() {
    use crate::app::workspace::search_dialog::DialogPart;
    let dir = search_folder("search-dialog-submit-button");
    let mut app = app_with(&dir, false);
    paint(&mut app);
    app.open_search_dialog();
    app.search_dialog.query.set_text("CONFIG");
    let parts = app.search_dialog_parts();
    let (x, y) = (parts.search.x + 1.0, parts.search.y + 1.0);
    assert_eq!(app.search_dialog_part_at(x, y), Some(DialogPart::Search));
    assert!(parts.query.right() <= parts.options[0].x);
    assert!(parts.mask_toggle.right() <= parts.search.x);
    app.press_search_dialog(DialogPart::Search, x, y);
    assert!(!app.search_dialog.open && app.docked_search_shown());
    assert_eq!(app.search_dialog.engine.query().unwrap().text, "CONFIG");
    app.toggle_search_dialog_option(PanelButton::Case);
    assert!(!app.search_dialog.engine.query().unwrap().case_sensitive);
    app.submit_search_dialog();
    assert!(app.search_dialog.engine.query().unwrap().case_sensitive);
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert!(app.search_dialog.hits.is_empty());

    app.search_dialog.query.set_text("config");
    app.open_search_dialog_in_dir(dir.join("src"));
    assert_eq!(app.search_dialog.engine.query().unwrap().text, "CONFIG");
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert!(!app.search_dialog.hits.is_empty());
    app.dock_search_results();
    let dock = app.docked_parts().unwrap();
    assert_eq!(dock.summary.h, 0.0);
    assert!(matches!(
        app.docked_part_at(dock.list.list.x + 10.0, dock.list.list.y + 5.0),
        Some(DialogPart::QueryHeader(_))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

/// 新查询立即归档上一轮；展开旧结果不改变当前任务，关面板不清空搜索词。
#[test]
fn old_results_fold_and_close_independently_of_input_history() {
    use crate::app::workspace::search_dialog::DialogPart;
    let dir = search_folder("search-dialog-stale");
    let mut app = app_with(&dir, false);
    paint(&mut app);
    app.open_search_dialog();
    app.search_dialog.query.set_text("config");
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    let before = app.search_dialog.hits.len();
    assert!(before > 1);
    app.search_dialog_select(1);

    app.search_dialog.query.set_text("load_config");
    app.submit_search_dialog();
    assert_eq!(
        app.search_dialog.row_part(0),
        Some(DialogPart::QueryHeader(0))
    );
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    let latest = app.search_dialog.hits.len();
    assert!(latest < before);
    let header = app.search_dialog.row_count() - 1;
    assert_eq!(
        app.search_dialog.row_part(header),
        Some(DialogPart::QueryHeader(1))
    );
    app.press_docked_search(DialogPart::QueryHeader(1), 0.0, 0.0);
    paint(&mut app);
    assert_eq!(app.search_dialog.hits.len(), latest + before);
    assert_eq!(
        app.search_dialog.engine.query().unwrap().text,
        "load_config"
    );
    let words = app.state.search_history.clone();
    assert!(!words.is_empty());
    app.close_result_tab(None);
    assert_eq!(app.search_dialog.row_count(), 0);
    assert!(app.search_dialog.engine.query().is_none());
    assert_eq!(app.state.search_history, words);
    assert!(!app.docked_search_shown());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 焦点在对话框中时，「在文件中全部替换」不作用于侧栏中另一次搜索的结果。
#[test]
fn replace_all_in_files_ignores_the_search_dialog() {
    let mut app = blank_app(false);
    app.set_focus(Focus::GlobalReplace);
    assert!(app.action_available(Action::ReplaceAllInFiles));
    for focus in [Focus::SearchDialog, Focus::SearchMask, Focus::SearchExclude] {
        app.set_focus(focus);
        assert!(!app.run_action(Action::ReplaceAllInFiles));
    }
}

/// 当前文件查找（含无工作区的未命名文档）可直接停靠到底部「搜索」面板，并支持复制全部匹配行
/// 与在编辑器中打开结果。
#[test]
fn dock_find_in_current_file_works_on_untitled_and_exports_or_copies() {
    let mut app = blank_app(false);
    paint(&mut app);
    app.editor.open_untitled_with(
        "app.log",
        "INFO boot\nERROR first ERROR repeat\nWARN skip\nERROR second\n",
    );
    app.open_search(false);
    app.bars.search.query = "ERROR".to_owned();
    app.search_changed();

    app.dock_find_in_current_file();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());

    assert!(!app.bars.find.open);
    assert!(app.docked_search_shown());
    assert_eq!(
        app.search_dialog.scope,
        crate::app::workspace::search_dialog::SearchScope::File
    );
    assert_eq!(app.search_dialog.hits.len(), 3);
    assert_eq!(
        app.collect_engine_lines(&app.search_dialog.engine),
        "ERROR first ERROR repeat\nERROR second"
    );
    use crate::app::workspace::search_dialog::DialogPart;
    app.press_docked_search(DialogPart::File(0), 10.0, 10.0);
    assert_eq!(app.search_dialog.row_count(), 2); // 查询标题、文件标题
    app.search_dialog_accept();
    assert_eq!(app.search_dialog.row_count(), 5);
    app.press_docked_search(DialogPart::Row(1), 15.0, 15.0);
    let doc = app.editor.active().unwrap();
    assert_eq!(doc.selection.from(), 22);
    assert_eq!(doc.selection.to(), 27);
    // 重选其他文字和取消选区不受仍在底部显示的搜索结果影响。
    app.go_to(0, 0, 4);
    paint(&mut app);
    let selection = app.editor.active().unwrap().selection;
    assert_eq!((selection.from(), selection.to()), (0, 4));
    app.go_to(0, 0, 0);
    paint(&mut app);
    assert!(app.editor.active().unwrap().selection.is_empty());

    let before_tabs = app.editor.documents.len();
    app.open_docked_results_in_editor();
    assert_eq!(app.editor.documents.len(), before_tabs + 1);
    let exported = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(exported.contains("2: ERROR first ERROR repeat"));
    assert!(exported.contains("4: ERROR second"));
    assert!(!exported.contains("WARN skip"));
}

/// 指定目录查找只返回该目录下的匹配，停靠到底部面板后可导出到编辑器。
#[test]
fn open_search_dialog_in_dir_scopes_results_and_docks_to_panel() {
    let dir = search_folder("search-dialog-dir-dock");
    let sub_a = dir.join("sub_a");
    let sub_b = dir.join("sub_b");
    std::fs::create_dir_all(&sub_a).unwrap();
    std::fs::create_dir_all(&sub_b).unwrap();
    std::fs::write(sub_a.join("a.txt"), "needle in alpha\nother\n").unwrap();
    std::fs::write(sub_b.join("b.txt"), "needle in beta\n").unwrap();

    let mut app = app_with(&dir, false);
    paint(&mut app);
    app.open_search_dialog_in_dir(sub_a.clone());
    app.search_dialog.query.set_text("needle");
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());

    app.dock_search_results();
    assert!(app.docked_search_shown());
    assert_eq!(app.search_dialog.hits.len(), 1);
    assert_eq!(
        app.collect_engine_lines(&app.search_dialog.engine),
        "needle in alpha"
    );

    app.open_docked_results_in_editor();
    let exported = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(exported.contains("needle in alpha"));
    assert!(!exported.contains("needle in beta"));

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 搜索结果不加载右侧预览，超长行也使用整行宽度。
#[test]
fn search_dialog_uses_full_width_without_a_preview() {
    let dir = search_folder("search-dialog-preview-hbar");
    let long_line = format!("needle {}", "x".repeat(260));
    std::fs::write(dir.join("wide.txt"), format!("{long_line}\n")).unwrap();

    let mut app = app_with(&dir, false);
    paint(&mut app);
    app.open_search_dialog();
    app.search_dialog.query.set_text("needle");
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    paint(&mut app);

    let dock = app.docked_parts().unwrap();
    assert_eq!(dock.list.list.w, app.results_card().w);
    assert_eq!(dock.preview.w, 0.0);
    assert!(app.hits.search_preview.is_none());
    assert!(!app.search_dialog.preview.is_loading());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn compact_form_grows_only_for_fields_and_keeps_results_in_dock() {
    use crate::app::workspace::search_dialog::DialogPart;
    let mut app = blank_app(false);
    app.editor
        .open_untitled_with("test.log", "error one\nerror two");
    paint(&mut app);
    app.open_search_dialog_with(Some("error".into()));
    app.press_search_dialog(DialogPart::Scope(2), 0.0, 0.0);
    let compact = app.search_dialog_parts();
    assert!(compact.card.h < 150.0);
    assert!(compact.query_row.right() < compact.search.x);
    assert!(app.search_results_extent().is_none());
    app.press_search_dialog(DialogPart::Scope(1), 0.0, 0.0);
    app.toggle_search_mask();
    let full = app.search_dialog_parts();
    assert!(full.card.h > compact.card.h && full.card.h < 280.0);
    assert!(full.exclude.bottom() < full.hint.y && full.hint.bottom() < full.card.bottom());
    app.press_search_dialog(DialogPart::Scope(2), 0.0, 0.0);
    assert_eq!(app.search_dialog_rect().h, compact.card.h);
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    app.open_search_dialog_with(None);
    paint(&mut app);
    let dock = app.docked_parts().unwrap();
    assert_eq!(app.search_results_extent().unwrap().0.y, dock.list.list.y);
    assert_eq!(dock.copy_all.w, 0.0);
    assert_eq!(dock.open_in_editor.w, 0.0);
    assert_eq!(dock.summary.h, 0.0);
    app.close_search_dialog();
    app.open_docked_results_in_editor();
    assert!(
        app.editor
            .active()
            .unwrap()
            .text_range(0, usize::MAX)
            .unwrap()
            .contains("error two")
    );
}

#[test]
fn search_scope_segments_fit_measured_labels_without_overlap() {
    let mut app = App::for_test(
        winc_editor::Editor::default(),
        winc_config::Config::default(),
    );
    // 模拟较宽的界面字体（如 Linux 英文界面），确保每段宽度按实测文案留出左右边距且不重叠。
    app.layout.window = Rect::new(0.0, 0.0, 1280.0, 820.0);
    app.fonts.ui_small = 15.0;
    let parts = app.search_dialog_parts();
    let font = cpui_render::Font::ui(app.fonts.ui_small);
    let labels = crate::app::workspace::search_dialog::search_scope_labels();
    for (rect, label) in parts.scopes.iter().zip(labels) {
        let text_w = app.fonts().measure(font, label);
        assert!(rect.w >= text_w + 16.0);
        assert!(rect.x >= parts.track.x && rect.right() <= parts.track.right());
    }
    assert!(parts.scopes[0].right() <= parts.scopes[1].x);
    assert!(parts.scopes[1].right() <= parts.scopes[2].x);

    // 窗口缩得很窄时分段控件按比例收缩，不越出卡片左边界，各段依然互不重叠。
    app.layout.window = Rect::new(0.0, 0.0, 360.0, 500.0);
    let narrow = app.search_dialog_parts();
    assert!(narrow.track.x >= narrow.card.x + crate::app::workspace::search_dialog::SIDE);
    assert!(narrow.scopes[0].right() <= narrow.scopes[1].x);
    assert!(narrow.scopes[1].right() <= narrow.scopes[2].x);
    assert!(narrow.scopes[2].right() <= narrow.scopes[3].x);
    assert!(narrow.scopes[3].right() <= narrow.track.right());
}

/// 文档变化后重开弹窗仍保留旧结果，只有显式提交才重新收集已打开文档。
#[test]
fn open_files_scope_refreshes_on_submit_after_documents_change() {
    use crate::app::workspace::search_dialog::SearchScope;

    let dir = search_folder("search-dialog-open-refresh");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    std::fs::write(&a, "needle one\nneedle two\n\n").unwrap();
    std::fs::write(&b, "needle three\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&a);
    paint(&mut app);

    app.open_search_dialog();
    app.search_dialog.scope = SearchScope::Open;
    app.search_dialog.query.set_text("needle");
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert_eq!(app.search_dialog.hits.len(), 2);
    app.search_dialog_select(1);
    app.close_search_dialog();

    // 光标停在空白处（不产生新查询词）、打开的文档未变动时重开，保留先前选中的第 2 条。
    let end = app.editor.active().unwrap().text().end_pos();
    app.editor.active_mut().unwrap().selection = winc_core::Selection::point(end);
    app.open_search_dialog();
    assert_eq!(app.search_dialog.selected, 1);
    assert_eq!(app.search_dialog.hits.len(), 2);
    app.close_search_dialog();

    // 新打开另一个文件并添加未命名草稿后重开，提交前仍是旧结果。
    app.open_path(&b);
    app.new_file();
    app.run(Command::Insert("needle four\n".into()));
    let end = app.editor.active().unwrap().text().end_pos();
    app.editor.active_mut().unwrap().selection = winc_core::Selection::point(end);
    app.open_search_dialog();
    assert_eq!(app.search_dialog.hits.len(), 2);
    app.submit_search_dialog();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    assert_eq!(app.search_dialog.hits.len(), 4);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 侧栏的目录和「仅搜索打开的文件」开关决定对话框的搜索范围，即使查询文字未变。
#[test]
fn search_dialog_tracks_the_sidebar_directory_and_open_files_scope() {
    let dir = search_folder("panel-open-files");
    std::fs::create_dir(dir.join("other")).unwrap();
    for name in ["src/open.txt", "src/closed.txt", "other/open.txt"] {
        std::fs::write(dir.join(name), format!("needle {name}")).unwrap();
    }
    let mut app = app_with(&dir, false);
    app.open_path(&dir.join("src/open.txt"));
    app.open_path(&dir.join("other/open.txt"));
    app.panels.global.query.set_text("needle");

    let mut search = |folder: &str, open_only| {
        app.panels.global.include.set_text(folder);
        app.panels.global.open_only = open_only;
        app.open_search_dialog_from_panel();
        app.submit_search_dialog();
        app.search_dialog.engine.wait();
        app.poll_search_dialog(Instant::now());
        let lines = app.collect_engine_lines(&app.search_dialog.engine);
        app.close_search_dialog();
        lines
    };
    assert_eq!(search("./src", false).lines().count(), 2);
    assert_eq!(search("./other", false), "needle other/open.txt");
    assert_eq!(search("./src", true), "needle src/open.txt");
    assert_eq!(search("./src", false).lines().count(), 2);

    std::fs::remove_dir_all(dir).unwrap();
}

/// 拆分编辑器后打开全局搜索对话框且鼠标位于后台窗格上时，绘制帧不应重入借用字体系统导致崩溃。
#[test]
fn split_pane_search_dialog_draw_does_not_reborrow_font_system() {
    let dir = search_folder("split-search-draw");
    let a = dir.join("a.txt");
    std::fs::write(&a, "needle alpha\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&a);
    app.run_action(winc_keymap::Action::SplitRight);
    paint(&mut app);

    let bg_id = app
        .background_panes()
        .into_iter()
        .next()
        .expect("split should produce a background pane");
    let bg = app
        .panes
        .rects
        .iter()
        .find(|pane| pane.id == bg_id)
        .expect("background pane should be laid out")
        .editor;
    app.pointer.mouse = (bg.x + bg.w / 2.0, bg.y + bg.h / 2.0);
    app.open_search_dialog();
    app.search_dialog.query.set_text("needle");
    app.submit_search_dialog();
    app.open_search_dialog_with(None);
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    paint(&mut app);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clicking_outside_floating_search_dialog_closes_it_but_keeps_docked_panel() {
    let dir = search_folder("search-dialog-outside-click");
    let a = dir.join("a.txt");
    std::fs::write(&a, "needle alpha\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&a);
    paint(&mut app);

    app.open_search_dialog();
    paint(&mut app);
    assert!(app.search_dialog.open);

    // 点击浮窗内部保持打开。
    let card = app.search_dialog_parts().card;
    app.pointer.mouse = (card.x + 24.0, card.y + 44.0);
    app.on_mouse_down(MouseButton::Left);
    assert!(app.search_dialog.open);

    // 点击浮窗外部区域关闭浮窗并将焦点交还编辑区。
    let outside = (card.x - 20.0, app.layout.editor.y + 20.0);
    assert!(!card.contains(outside.0, outside.1));
    app.pointer.mouse = outside;
    app.on_mouse_down(MouseButton::Left);
    assert!(!app.search_dialog.open);
    assert_eq!(app.focus, Focus::Editor);

    // 停靠在底部面板后点击外部不会关闭停靠的搜索面板。
    app.open_search_dialog();
    app.dock_search_results();
    paint(&mut app);
    assert!(app.docked_search_shown());
    app.pointer.mouse = (app.layout.editor.x + 20.0, app.layout.editor.y + 20.0);
    app.on_mouse_down(MouseButton::Left);
    assert!(app.docked_search_shown());

    std::fs::remove_dir_all(dir).unwrap();
}
