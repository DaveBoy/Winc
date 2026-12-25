//! 搜索结果标题栏与最小化布局的回归。

use super::*;
use crate::app::terminal::{self, HeaderHit};
use std::time::Instant;

fn result_app() -> App {
    let mut app = blank_app(false);
    app.editor.open_untitled_with("log", "needle\nneedle");
    paint(&mut app);
    app.open_search(false);
    app.bars.search.query = "needle".into();
    app.search_changed();
    app.dock_find_in_current_file();
    app.search_dialog.engine.wait();
    app.poll_search_dialog(Instant::now());
    app.terminal.primary.motion = None;
    app.terminal.other.motion = None;
    app.relayout();
    paint(&mut app);
    app
}

#[test]
fn search_panel_has_three_actions_and_minimizes_without_losing_results() {
    let mut app = result_app();
    let dock = app.aux_tab_dock(crate::app::AuxTab::Result(None));
    let height = app.terminal_dock_card(dock).h;
    let count = app.search_dialog.engine.total();
    let hits = app.hits.terminal.clone();
    assert_eq!(hits.len(), 4); // 标题和三个按钮
    let rect = |hit| hits.iter().find(|(_, h)| *h == hit).unwrap().0;
    let maximize = rect(HeaderHit::Maximize);
    let minimize = rect(HeaderHit::Hide);
    let close = rect(HeaderHit::AuxClose(crate::app::AuxTab::Result(None)));
    assert!(maximize.right() <= minimize.x && minimize.right() <= close.x);
    click(&mut app, (minimize.x + 4.0, minimize.y + 4.0));
    assert!(app.search_panel_minimized());
    paint(&mut app);
    assert!(app.docked_search_shown());
    assert!(app.docked_parts().is_none());
    assert_eq!(app.terminal_dock_card(dock).h, terminal::HEADER);
    assert_eq!(app.search_dialog.engine.total(), count);
    let hits = app.hits.terminal.clone();
    let title = hits
        .iter()
        .find(|(_, hit)| *hit == HeaderHit::AuxTab(crate::app::AuxTab::Result(None)))
        .unwrap()
        .0;
    click(&mut app, (title.x + 5.0, title.y + 5.0));
    paint(&mut app);
    assert!(!app.search_panel_minimized());
    assert_eq!(app.terminal_dock_card(dock).h, height);
    assert_eq!(app.search_dialog.engine.total(), count);
}

#[test]
fn maximized_search_panel_stays_below_window_controls() {
    let mut app = result_app();
    let dock = app.aux_tab_dock(crate::app::AuxTab::Result(None));
    app.toggle_terminal_maximized_dock(dock);
    app.terminal.dock_mut(dock).grow = None;
    app.relayout();
    paint(&mut app);
    let card = app.terminal_dock_card(dock);
    assert!(card.y >= app.layout.top_bar.bottom());
    assert!(card.y >= app.layout.controls.bottom());
    assert!(app.layout.top_bar.w > 0.0);
    app.toggle_search_panel_minimized();
    assert!(!app.terminal.dock(dock).maximized);
    assert_eq!(app.terminal_dock_card(dock).h, terminal::HEADER);
    app.restore_search_panel();
    app.relayout();
    assert!(!app.search_panel_minimized());
}
