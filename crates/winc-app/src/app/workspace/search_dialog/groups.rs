//! 多轮搜索按查询、文件、命中三级显示。旧轮次冻结为只读快照，不持有后台任务。

use super::*;
use std::collections::HashSet;

const QUERY_HISTORY_LIMIT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResultRow {
    Query(usize),
    File {
        first: usize,
        count: usize,
        folded: bool,
    },
    Hit(usize),
}

#[derive(Default)]
pub(crate) struct Groups {
    collapsed: HashSet<(usize, PathBuf)>,
    pub(crate) rows: Vec<ResultRow>,
    positions: Vec<usize>,
}

/// 保存一次已经提交的查询。停止后仅保留可导航的位置及统计，释放引擎线程、文件快照和缓存。
pub(super) struct QuerySnapshot {
    places: Places,
    lens: Vec<usize>,
    counts: Vec<usize>,
    collapsed: HashSet<PathBuf>,
    folded: bool,
    stats: String,
    /// 仅保存本轮内的选中偏移和相对滚动量，不绑定会随新结果变化的绝对行号。
    cursor: Option<(usize, f32)>,
}

impl Groups {
    fn append(&mut self, query: usize, places: &Places, counts: &[usize], offset: usize) {
        let mut at = 0;
        for &count in counts {
            if count == 0 {
                continue;
            }
            let Some(place) = places.items.get(at) else {
                break;
            };
            let first = offset + at;
            let folded = self.collapsed.contains(&(query, place.path.clone()));
            let header = self.rows.len();
            self.rows.push(ResultRow::File {
                first,
                count,
                folded,
            });
            if folded {
                self.positions.extend(std::iter::repeat_n(header, count));
            } else {
                self.positions.extend(header + 1..header + 1 + count);
                self.rows.extend((first..first + count).map(ResultRow::Hit));
            }
            at += count;
        }
    }
}

fn statistics(engine: &ProjectSearch) -> String {
    use winc_i18n::t;
    let mut parts = vec![t!(
        "workspace-search-summary",
        files = engine.results.len(),
        total = engine.total(),
        more = ""
    )];
    if let Some(error) = engine.error() {
        parts.push(error.to_owned());
    } else if engine.stopped() {
        parts.push(t!("workspace-search-manual").to_owned());
    } else if engine.is_running() {
        parts.push(t!("workspace-search-searching").to_owned());
    } else if engine.is_truncated() {
        parts.push(format!(
            "{} ({})",
            t!("workspace-search-cap"),
            winc_editor::MAX_RESULTS
        ));
    } else if engine.remote_failed() {
        parts.push(t!("workspace-search-remote-failed").to_owned());
    } else if engine.gave_up() {
        parts.push(t!("editor-replace-all-gave-up").to_owned());
    } else {
        parts.push(t!("workspace-search-finished").to_owned());
    }
    if engine.skipped() > 0 {
        parts.push(t!("workspace-search-unsearched", count = engine.skipped()));
    }
    parts.join(" · ")
}

impl SearchDialog {
    /// 每轮标题的查询文本与统计分开提供，以便绘制时为计数保留空间。
    pub(crate) fn query_title(&self, index: usize) -> &str {
        if index == 0 {
            self.engine.query().map_or("", |q| q.text.as_str())
        } else {
            self.queries
                .get(index - 1)
                .map_or("", |q| q.places.name.as_str())
        }
    }

    pub(crate) fn query_statistics(&self, index: usize) -> String {
        if index == 0 {
            statistics(&self.engine)
        } else {
            self.queries
                .get(index - 1)
                .map_or_else(String::new, |q| q.stats.clone())
        }
    }

    pub(crate) fn query_folded(&self, index: usize) -> bool {
        if index == 0 {
            self.current_folded
        } else {
            self.queries.get(index - 1).is_none_or(|q| q.folded)
        }
    }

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
        if let Some(index) = self.selected_query {
            return self
                .groups
                .rows
                .iter()
                .position(|row| *row == ResultRow::Query(index))
                .unwrap_or(0);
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
            ResultRow::Query(index) => DialogPart::QueryHeader(index),
            ResultRow::File { first, .. } => DialogPart::File(first),
            ResultRow::Hit(i) => DialogPart::Row(i),
        })
    }

    pub(crate) fn header_selected(&self) -> bool {
        matches!(
            self.row_part(self.selected_row()),
            Some(DialogPart::File(_) | DialogPart::QueryHeader(_))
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
            ResultRow::Query(_) => index,
        }
    }

    /// 在当前引擎结果已同步之后冻结该轮。最多十轮，包含正在运行的新查询。
    pub(super) fn archive_current_query(&mut self) {
        if self.engine.query().is_some() {
            let stats = statistics(&self.engine);
            let places = self
                .current_places
                .take()
                .unwrap_or_else(|| Places::search(self.query_title(0).to_owned(), Vec::new()));
            let collapsed = self
                .groups
                .collapsed
                .iter()
                .filter(|(i, _)| *i == 0)
                .map(|(_, p)| p.clone())
                .collect();
            let cursor = (self.picked
                && !self.current_folded
                && self.selected_query.is_none()
                && self.selected < places.items.len())
            .then_some((self.selected, self.scroll));
            self.queries.insert(
                0,
                QuerySnapshot {
                    places,
                    lens: std::mem::take(&mut self.current_lens),
                    counts: self
                        .engine
                        .results
                        .iter()
                        .map(|file| file.matches.len())
                        .collect(),
                    collapsed,
                    folded: true,
                    stats,
                    cursor,
                },
            );
            self.queries.truncate(QUERY_HISTORY_LIMIT - 1);
        }
        for old in &mut self.queries {
            old.folded = true;
        }
        self.engine = ProjectSearch::default();
        self.current_places = None;
        self.current_lens.clear();
        self.current_folded = false;
        self.selected_query = None;
        self.version = None;
        self.groups = Groups::default();
        self.selected = 0;
        self.picked = false;
        self.scroll = 0.0;
        self.stale = false;
    }

    /// 展开的查询把位置移交给当前列表，折叠或增量刷新前移回，避免深拷贝每个路径和预览。
    pub(super) fn split_queries(&mut self) {
        let Some(places) = self.places.take() else {
            return;
        };
        let mut items = places.items.into_iter();
        if !self.current_folded
            && let Some(current) = &mut self.current_places
        {
            current
                .items
                .extend(items.by_ref().take(self.current_lens.len()));
        }
        for old in &mut self.queries {
            if !old.folded {
                old.places.items.extend(items.by_ref().take(old.lens.len()));
            }
        }
    }

    /// 把展开的查询组合到同一份可导航列表，显示行始终映射到原始 Place 索引。
    pub(super) fn rebuild_queries(&mut self) {
        let current = self.current_places.as_mut();
        let mut groups = Groups {
            collapsed: std::mem::take(&mut self.groups.collapsed),
            ..Groups::default()
        };
        let mut items = Vec::new();
        let mut lens = Vec::new();
        if self.engine.query().is_some() {
            groups.rows.push(ResultRow::Query(0));
            if !self.current_folded
                && let Some(places) = current
            {
                let counts: Vec<_> = self
                    .engine
                    .results
                    .iter()
                    .map(|file| file.matches.len())
                    .collect();
                groups.append(0, places, &counts, items.len());
                items.append(&mut places.items);
                lens.extend_from_slice(&self.current_lens);
            }
        }
        for (i, old) in self.queries.iter_mut().enumerate() {
            let i = i + 1;
            groups.rows.push(ResultRow::Query(i));
            groups.collapsed.retain(|(q, _)| *q != i);
            groups
                .collapsed
                .extend(old.collapsed.iter().cloned().map(|p| (i, p)));
            if !old.folded {
                groups.append(i, &old.places, &old.counts, items.len());
                items.append(&mut old.places.items);
                lens.extend_from_slice(&old.lens);
            }
        }
        self.groups = groups;
        self.hits = (0..items.len()).collect();
        self.lens = lens;
        self.places = Some(Places::search(self.query_title(0).to_owned(), items));
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }

    /// 关闭结果标签时清空所有轮次；最小化不调用。
    pub(crate) fn clear_query_results(&mut self) {
        self.engine.clear();
        self.queries.clear();
        self.current_places = None;
        self.current_lens.clear();
        self.current_folded = false;
        self.selected_query = None;
        self.version = None;
        self.groups = Groups::default();
        if self.pinned.is_none() {
            self.places = None;
            self.hits.clear();
            self.lens.clear();
            self.selected = 0;
            self.picked = false;
            self.scroll = 0.0;
            self.stale = false;
        } else if let Some((_, saved)) = self
            .pins
            .iter_mut()
            .find(|(kind, _)| Some(*kind) == self.pinned)
        {
            *saved = Listed::default();
        }
        self.rows.reset();
    }
}

impl App {
    /// 新任务启动前只收下已经到达的批次，不等待旧查询扫描完成。
    pub(super) fn archive_search_dialog(&mut self) {
        self.search_dialog.engine.poll();
        self.search_dialog.engine.stop();
        self.sync_search_dialog(false);
        self.search_dialog.split_queries();
        self.search_dialog.archive_current_query();
    }

    pub(in crate::app) fn toggle_query_group(&mut self, index: usize) {
        let d = &mut self.search_dialog;
        if d.pinned.is_some() || index > d.queries.len() {
            return;
        }
        d.split_queries();
        let mut restore = None;
        if index == 0 {
            d.current_folded = !d.current_folded;
        } else {
            let offset = if d.current_folded {
                0
            } else {
                d.current_lens.len()
            } + d.queries[..index - 1]
                .iter()
                .filter(|old| !old.folded)
                .map(|old| old.lens.len())
                .sum::<usize>();
            let old = &mut d.queries[index - 1];
            let header = d
                .groups
                .rows
                .iter()
                .position(|row| *row == ResultRow::Query(index))
                .unwrap_or(0) as f32
                * PICKER_ROW;
            if old.folded {
                restore = old
                    .cursor
                    .map(|(at, scroll)| (offset + at, header + scroll));
            } else if d.selected_query.is_none()
                && (offset..offset + old.lens.len()).contains(&d.selected)
            {
                old.cursor = Some((d.selected - offset, d.scroll - header));
            }
            old.folded = !old.folded;
        }
        d.selected_query = Some(index);
        d.rebuild_queries();
        if let Some((selected, scroll)) = restore {
            d.selected_query = None;
            d.selected = selected;
            d.picked = true;
            d.scroll = scroll;
        }
        d.rows.reset();
        self.scroll_search_dialog(0.0);
        self.request_redraw();
    }

    pub(in crate::app) fn toggle_result_group(&mut self, first: usize) {
        let d = &mut self.search_dialog;
        if d.stale || d.pinned.is_some() {
            return;
        }
        let Some(place) = d.places.as_ref().and_then(|p| p.items.get(first)) else {
            return;
        };
        let row = d.groups.positions.get(first).copied().unwrap_or(0);
        let query = d.groups.rows[..=row]
            .iter()
            .rev()
            .find_map(|r| match r {
                ResultRow::Query(q) => Some(*q),
                _ => None,
            })
            .unwrap_or(0);
        let key = (query, place.path.clone());
        if !d.groups.collapsed.remove(&key) {
            d.groups.collapsed.insert(key.clone());
        }
        if query > 0
            && let Some(old) = d.queries.get_mut(query - 1)
        {
            if d.groups.collapsed.contains(&key) {
                old.collapsed.insert(key.1);
            } else {
                old.collapsed.remove(&key.1);
            }
        }
        d.selected_query = None;
        d.split_queries();
        d.rebuild_queries();
        d.selected = first;
        d.picked = true;
        self.scroll_search_dialog(0.0);
        self.search_dialog_select(first);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_queries_keep_zero_match_headers_and_clear_with_the_panel() {
        let mut d = SearchDialog::default();
        d.engine.start_in_open(
            None,
            &Query {
                text: "first".into(),
                ..Query::default()
            },
            Vec::new(),
            Vec::new(),
            || {},
        );
        d.engine.wait();
        d.current_places = Some(Places::search("first".into(), Vec::new()));
        d.archive_current_query();
        d.engine.start_in_open(
            None,
            &Query {
                text: "second".into(),
                ..Query::default()
            },
            Vec::new(),
            Vec::new(),
            || {},
        );
        d.engine.wait();
        d.current_places = Some(Places::search("second".into(), Vec::new()));
        d.rebuild_queries();
        assert_eq!(d.row_count(), 2);
        assert_eq!(d.row_part(0), Some(DialogPart::QueryHeader(0)));
        assert_eq!(d.row_part(1), Some(DialogPart::QueryHeader(1)));
        assert_eq!(d.query_title(1), "first");
        assert!(d.query_folded(1));
        d.clear_query_results();
        assert_eq!(d.row_count(), 0);
        assert!(d.engine.query().is_none());
    }

    #[test]
    fn place_ownership_survives_repeated_history_folds_and_the_ten_query_limit() {
        let mut d = SearchDialog::default();
        for n in 0..12 {
            d.split_queries();
            d.archive_current_query();
            let text = format!("query-{n}");
            d.engine.start_in_open(
                None,
                &Query {
                    text: text.clone(),
                    ..Query::default()
                },
                Vec::new(),
                Vec::new(),
                || {},
            );
            d.engine.wait();
            d.current_places = Some(Places::search(
                text.clone(),
                vec![Place {
                    path: PathBuf::from(format!("{n}.log")),
                    relative: format!("{n}.log"),
                    line: n,
                    col: Some(0),
                    protocol_range: None,
                    preview: text,
                    marks: vec![0..1],
                }],
            ));
            d.current_lens = vec![1];
            d.rebuild_queries();
        }
        assert_eq!(d.queries.len(), 9);
        assert_eq!(d.query_title(0), "query-11");
        assert_eq!(d.query_title(9), "query-2");
        for _ in 0..3 {
            d.split_queries();
            d.queries[0].folded = false;
            d.rebuild_queries();
            assert_eq!(d.places.as_ref().unwrap().items.len(), 2);
            assert_eq!(d.places.as_ref().unwrap().items[1].line, 10);
            d.split_queries();
            d.queries[0].folded = true;
            d.rebuild_queries();
            assert_eq!(d.places.as_ref().unwrap().items.len(), 1);
            assert_eq!(d.queries[0].places.items.len(), 1);
        }
    }
}
