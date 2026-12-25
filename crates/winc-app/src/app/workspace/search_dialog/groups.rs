//! 搜索列表的显示行与原始命中索引。固定的书签、定义等标签仍使用平面列表。

use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResultRow {
    File {
        first: usize,
        count: usize,
        folded: bool,
    },
    Hit(usize),
}

#[derive(Default)]
pub(crate) struct Groups {
    collapsed: HashSet<PathBuf>,
    pub(crate) rows: Vec<ResultRow>,
    // 收起的组内各处均映射到同一标题；展开的标题不占键盘导航位置。
    positions: Vec<usize>,
}

impl Groups {
    pub(super) fn rebuild(&mut self, engine: &ProjectSearch) {
        self.rows.clear();
        self.positions.clear();
        for file in &engine.results {
            let count = file.matches.len();
            if count == 0 {
                continue;
            }
            let first = self.positions.len();
            let folded = self.collapsed.contains(&file.path);
            let header = self.rows.len();
            self.rows.push(ResultRow::File {
                first,
                count,
                folded,
            });
            if folded {
                self.positions.resize(first + count, header);
            } else {
                self.positions.extend(header + 1..header + 1 + count);
                self.rows.extend((first..first + count).map(ResultRow::Hit));
            }
        }
    }
}

impl SearchDialog {
    pub(crate) fn row_count(&self) -> usize {
        if self.pinned.is_some() {
            self.hits.len()
        } else {
            self.groups.rows.len()
        }
    }

    pub(crate) fn selected_row(&self) -> usize {
        if self.pinned.is_some() {
            return self.selected;
        }
        self.groups
            .positions
            .get(self.selected)
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn row_part(&self, row: usize) -> Option<DialogPart> {
        if self.pinned.is_some() {
            return self.hits.get(row).copied().map(DialogPart::Row);
        }
        Some(match *self.groups.rows.get(row)? {
            ResultRow::File { first, .. } => DialogPart::File(first),
            ResultRow::Hit(i) => DialogPart::Row(i),
        })
    }

    pub(crate) fn header_selected(&self) -> bool {
        matches!(
            self.row_part(self.selected_row()),
            Some(DialogPart::File(_))
        )
    }

    pub(super) fn selectable(&self, index: usize) -> usize {
        if self.pinned.is_some() {
            return index;
        }
        let Some(&row) = self.groups.positions.get(index) else {
            return index;
        };
        match self.groups.rows[row] {
            ResultRow::File { first, count, .. } if self.selected == first && index > first => {
                if first + count < self.hits.len() {
                    first + count
                } else {
                    first
                }
            }
            ResultRow::File { first, .. } => first,
            ResultRow::Hit(hit) => hit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_file_skips_hidden_hits_and_preserves_item_indices() {
        let d = SearchDialog {
            hits: (0..4).collect(),
            groups: Groups {
                rows: vec![
                    ResultRow::File {
                        first: 0,
                        count: 3,
                        folded: true,
                    },
                    ResultRow::File {
                        first: 3,
                        count: 1,
                        folded: false,
                    },
                    ResultRow::Hit(3),
                ],
                positions: vec![0, 0, 0, 2],
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(d.row_count(), 3);
        assert!(d.header_selected());
        assert_eq!(d.row_part(0), Some(DialogPart::File(0)));
        assert_eq!(d.row_part(2), Some(DialogPart::Row(3)));
        assert_eq!(d.row_part(3), None);
        assert_eq!(d.selectable(1), 3);
    }
}

impl App {
    pub(in crate::app) fn toggle_result_group(&mut self, first: usize) {
        let d = &mut self.search_dialog;
        if d.stale || d.pinned.is_some() {
            return;
        }
        let Some(place) = d.places.as_ref().and_then(|p| p.items.get(first)) else {
            return;
        };
        if !d.groups.collapsed.remove(&place.path) {
            d.groups.collapsed.insert(place.path.clone());
        }
        d.groups.rebuild(&d.engine);
        d.selected = first;
        d.picked = true;
        self.scroll_search_dialog(0.0);
        self.search_dialog_select(first);
    }
}
