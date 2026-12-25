//! 查询词历史沿用全局状态，选择只填入草稿，搜索仍须显式提交。

use super::*;

pub(crate) const HISTORY_ROW: f32 = 28.0;
const MAX_VISIBLE: usize = 8;

#[derive(Default)]
pub(crate) struct History {
    pub(crate) open: bool,
    pub(crate) selected: usize,
    pub(crate) first: usize,
}

pub(crate) struct HistoryParts {
    pub(crate) card: Rect,
    pub(crate) list: Rect,
    pub(crate) clear: Rect,
    pub(crate) first: usize,
    pub(crate) count: usize,
}

impl HistoryParts {
    pub(crate) fn row(&self, index: usize) -> Rect {
        Rect::new(
            self.list.x,
            self.list.y + (index - self.first) as f32 * HISTORY_ROW,
            self.list.w,
            HISTORY_ROW,
        )
    }

    pub(crate) fn remove(&self, index: usize) -> Rect {
        let row = self.row(index);
        Rect::new(row.right() - HISTORY_ROW, row.y, HISTORY_ROW, HISTORY_ROW)
    }
}

impl App {
    pub(crate) fn dialog_history_parts(&self, parts: &DialogParts) -> Option<HistoryParts> {
        let d = &self.search_dialog;
        if !d.open || !d.history.open {
            return None;
        }
        let window = self.layout.window;
        let width = (parts.history.right() - parts.query_row.x).max(0.0);
        let y = parts.query_row.bottom() + 3.0;
        let below = (window.bottom() - 8.0 - y).max(0.0);
        let above = (parts.query_row.y - window.y - 11.0).max(0.0);
        let room = below.max(above);
        let slots = ((room - HISTORY_ROW - 8.0) / HISTORY_ROW).floor().max(0.0) as usize;
        let count = self.state.search_history.len().min(MAX_VISIBLE).min(slots);
        let height = (count.max(1) + 1) as f32 * HISTORY_ROW + 8.0;
        let y = if below >= height || below >= above {
            y
        } else {
            parts.query_row.y - height - 3.0
        };
        let card = Rect::new(parts.query_row.x, y, width, height);
        let list = Rect::new(
            card.x + 4.0,
            card.y + 4.0,
            (card.w - 8.0).max(0.0),
            count.max(1) as f32 * HISTORY_ROW,
        );
        let clear = Rect::new(list.x, list.bottom(), list.w, HISTORY_ROW);
        let first = d
            .history
            .first
            .min(self.state.search_history.len().saturating_sub(count));
        Some(HistoryParts {
            card,
            list,
            clear,
            first,
            count,
        })
    }

    pub(crate) fn search_dialog_history_part_at(
        &self,
        x: f32,
        y: f32,
        parts: &DialogParts,
    ) -> Option<DialogPart> {
        let layout = self.dialog_history_parts(parts)?;
        if !layout.card.contains(x, y) {
            return None;
        }
        if layout.clear.contains(x, y) {
            return Some(DialogPart::HistoryClear);
        }
        if layout.list.contains(x, y) {
            let index = layout.first + ((y - layout.list.y) / HISTORY_ROW) as usize;
            if index < self.state.search_history.len() && index < layout.first + layout.count {
                return Some(if layout.remove(index).contains(x, y) {
                    DialogPart::HistoryRemove(index)
                } else {
                    DialogPart::HistoryPick(index)
                });
            }
        }
        Some(DialogPart::Body)
    }

    pub(in crate::app) fn toggle_search_dialog_history(&mut self) {
        let open = !self.search_dialog.history.open;
        self.search_dialog.history = History {
            open,
            ..Default::default()
        };
        self.set_focus(Focus::SearchDialog);
        self.request_redraw();
    }

    pub(in crate::app) fn pick_dialog_history(&mut self, index: usize) {
        let Some(query) = self.state.search_history.get(index).cloned() else {
            return;
        };
        self.search_dialog.query.set_text(&query);
        self.search_dialog.query.select_all();
        self.search_dialog.history.open = false;
        self.search_dialog.form_error = None;
        self.set_focus(Focus::SearchDialog);
        self.reset_blink();
        self.request_redraw();
    }

    pub(in crate::app) fn remove_dialog_history(&mut self, index: usize) {
        let Some(query) = self.state.search_history.get(index).cloned() else {
            return;
        };
        self.update_state(move |state| state.search_history.retain(|item| item != &query));
        self.sync_search_history_fields();
        let h = &mut self.search_dialog.history;
        h.selected = h
            .selected
            .min(self.state.search_history.len().saturating_sub(1));
        h.first = h.first.min(h.selected);
        self.request_redraw();
    }

    pub(in crate::app) fn clear_dialog_history(&mut self) {
        self.clear_search_history();
        self.search_dialog.history.selected = 0;
        self.search_dialog.history.first = 0;
    }

    pub(in crate::app) fn move_dialog_history(&mut self, backwards: bool, step: usize) {
        let count = self.state.search_history.len();
        let h = &mut self.search_dialog.history;
        h.selected = if backwards {
            h.selected.saturating_sub(step)
        } else {
            h.selected.saturating_add(step).min(count.saturating_sub(1))
        };
        let capacity = self
            .dialog_history_parts(&self.search_dialog_parts())
            .map_or(1, |parts| parts.count.max(1));
        let h = &mut self.search_dialog.history;
        h.first = h.first.min(h.selected);
        if h.selected >= h.first + capacity {
            h.first = h.selected + 1 - capacity;
        }
        self.request_redraw();
    }

    /// 点到下拉之外先收起，让这次点击继续到原本的控件。
    pub(in crate::app) fn dismiss_dialog_history_at(&mut self, x: f32, y: f32) {
        if !self.search_dialog.history.open {
            return;
        }
        let parts = self.search_dialog_parts();
        if !parts.history.contains(x, y)
            && !self
                .dialog_history_parts(&parts)
                .is_some_and(|p| p.card.contains(x, y))
        {
            self.search_dialog.history.open = false;
            self.request_redraw();
        }
    }
}
