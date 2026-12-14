use super::{ListKey, SortColumn};
use crate::model::custom_columns::{CustomColumnDef, EvaluatedCell, evaluate_column_cell};
use crate::model::document::{DocumentTab, LayerItem, PageModel, SpaceRegion};
use crate::model::markup::{Markup, MarkupStatus};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug)]
pub(super) struct MarkupRow {
    pub(super) id: Uuid,
    page: usize,
    pub(super) page_label: String,
    pub(super) space: String,
    pub(super) kind: &'static str,
    pub(super) subject: String,
    pub(super) label: String,
    pub(super) author: String,
    pub(super) status: MarkupStatus,
    pub(super) layer: String,
    pub(super) comment: String,
    pub(super) locked: bool,
    length_m: Option<f64>,
    perimeter_m: Option<f64>,
    area_m2: Option<f64>,
    volume_m3: Option<f64>,
    count: Option<usize>,
    pub(super) primary_display: Option<String>,
    pub(super) total_cost: Option<f64>,
    pub(super) custom_cells: Vec<EvaluatedCell>,
    searchable: String,
}

impl MarkupRow {
    fn build(
        markup: &Markup,
        page: &PageModel,
        tab: &DocumentTab,
        columns: &[CustomColumnDef],
    ) -> Self {
        let kind = markup.type_name_es();
        let space = tab.resolve_space_for_markup(markup).unwrap_or_default();
        let page_label = page.short_label();
        let searchable = format!(
            "{kind} {} {} {} {} {} {space} {page_label}",
            markup.subject, markup.label, markup.author, markup.layer, markup.comment,
        )
        .to_lowercase();
        let metrics = markup.compute_metrics(&page.scale, &page.viewports);
        let total_cost = markup.cost_from_metrics(&page.scale, &page.viewports, &metrics);
        let custom_cells = columns
            .iter()
            .map(|column| {
                evaluate_column_cell(
                    column,
                    &tab.custom_columns,
                    markup,
                    &metrics,
                    &page.scale,
                    &page.viewports,
                )
            })
            .collect();
        Self {
            id: markup.id,
            page: markup.page_index,
            page_label,
            space,
            kind,
            subject: markup.subject.clone(),
            label: markup.label.clone(),
            author: markup.author.clone(),
            status: markup.status,
            layer: markup.layer.clone(),
            comment: markup.comment.clone(),
            locked: tab.is_markup_locked(markup),
            length_m: metrics.length_m,
            perimeter_m: metrics.perimeter_m,
            area_m2: metrics.area_m2,
            volume_m3: metrics.volume_m3,
            count: metrics.count,
            primary_display: metrics.primary_display,
            total_cost,
            custom_cells,
            searchable,
        }
    }

    fn measurement_sort_key(&self) -> f64 {
        self.volume_m3
            .or(self.area_m2)
            .or(self.length_m)
            .or(self.perimeter_m)
            .or(self.count.map(|count| count as f64))
            .unwrap_or(0.)
    }
}

#[derive(Debug)]
struct RowInputs {
    document: Uuid,
    pages: Vec<PageModel>,
    spaces: Vec<SpaceRegion>,
    layers: Vec<LayerItem>,
    columns: Vec<CustomColumnDef>,
}

impl RowInputs {
    fn matches(&self, tab: &DocumentTab) -> bool {
        self.document == tab.id
            && self.pages == tab.pages
            && self.spaces == tab.spaces
            && self.layers == tab.layers
            && self.columns == tab.custom_columns
    }
}

#[derive(Debug)]
struct CachedRow {
    source: Markup,
    row: Arc<MarkupRow>,
    seen: bool,
}

#[derive(Debug, Default)]
pub(super) struct MarkupRows {
    inputs: Option<RowInputs>,
    entries: HashMap<Uuid, CachedRow>,
    revision: Option<(u64, u64)>,
    ordered: Vec<Arc<MarkupRow>>,
    order: Option<(SortColumn, bool)>,
}

impl MarkupRows {
    pub(super) fn project(&mut self, tab: &DocumentTab, key: &ListKey) -> MarkupsTable {
        let revision = (tab.edit_revision, tab.render_revision);
        if self
            .inputs
            .as_ref()
            .is_none_or(|inputs| !inputs.matches(tab))
        {
            self.entries.clear();
            self.revision = None;
            self.inputs = Some(RowInputs {
                document: tab.id,
                pages: tab.pages.clone(),
                spaces: tab.spaces.clone(),
                layers: tab.layers.clone(),
                columns: tab.custom_columns.clone(),
            });
        }

        let visible_cols: Vec<_> = tab
            .custom_columns
            .iter()
            .filter(|col| col.visible)
            .cloned()
            .collect();
        if self.revision != Some(revision) {
            self.refresh(tab, &visible_cols);
            self.revision = Some(revision);
            self.order = None;
        }
        let order = (key.sort, key.ascending);
        if self.order != Some(order) {
            // Reestablish document order before a stable sort, including ties.
            if self.order.is_some() {
                self.ordered.clear();
                self.ordered.extend(
                    tab.markups.iter().filter_map(|m| {
                        self.entries.get(&m.id).map(|entry| Arc::clone(&entry.row))
                    }),
                );
            }
            sort_rows(&mut self.ordered, key);
            self.order = Some(order);
        }
        let mut table = MarkupsTable {
            custom_sums: vec![(0.0, 0); visible_cols.len()],
            visible_cols,
            rows: Vec::with_capacity(tab.markups.len()),
            ..Default::default()
        };

        for row in &self.ordered {
            if key.page_filter.is_none_or(|page| row.page == page)
                && key.status.is_none_or(|status| row.status == status)
                && row.searchable.contains(&key.query)
            {
                table.add(Arc::clone(row));
            }
        }
        table
    }

    fn refresh(&mut self, tab: &DocumentTab, columns: &[CustomColumnDef]) {
        self.ordered.clear();
        for markup in &tab.markups {
            let Some(page) = tab.pages.get(markup.page_index) else {
                continue;
            };
            if let Some(entry) = self.entries.get_mut(&markup.id)
                && entry.source == *markup
            {
                entry.seen = true;
                self.ordered.push(Arc::clone(&entry.row));
            } else {
                let row = Arc::new(MarkupRow::build(markup, page, tab, columns));
                self.entries.insert(
                    markup.id,
                    CachedRow {
                        source: markup.clone(),
                        row: Arc::clone(&row),
                        seen: true,
                    },
                );
                self.ordered.push(row);
            }
        }
        self.entries
            .retain(|_, entry| std::mem::take(&mut entry.seen));
    }
}

#[derive(Debug, Default)]
pub(super) struct MarkupsTable {
    pub(super) rows: Vec<Arc<MarkupRow>>,
    pub(super) visible_cols: Vec<CustomColumnDef>,
    pub(super) custom_sums: Vec<(f64, usize)>,
    pub(super) sum_len_m: f64,
    pub(super) sum_perim_m: f64,
    pub(super) sum_area_m2: f64,
    pub(super) sum_vol_m3: f64,
    pub(super) sum_count: usize,
    pub(super) sum_cost: f64,
}

impl MarkupsTable {
    pub(super) fn narrow(&self, query: &str) -> Self {
        let mut result = Self {
            visible_cols: self.visible_cols.clone(),
            custom_sums: vec![(0., 0); self.visible_cols.len()],
            ..Default::default()
        };
        for row in &self.rows {
            if row.searchable.contains(query) {
                result.add(row.clone());
            }
        }
        result
    }

    fn add(&mut self, row: Arc<MarkupRow>) {
        self.sum_len_m += row.length_m.unwrap_or(0.);
        self.sum_perim_m += row.perimeter_m.unwrap_or(0.);
        self.sum_area_m2 += row.area_m2.unwrap_or(0.);
        self.sum_vol_m3 += row.volume_m3.unwrap_or(0.);
        self.sum_count += row.count.unwrap_or(0);
        self.sum_cost += row.total_cost.unwrap_or(0.);
        for (ci, col) in self.visible_cols.iter().enumerate() {
            if col.include_in_totals()
                && let Some(value) = row.custom_cells[ci].numeric
                && value.is_finite()
            {
                self.custom_sums[ci].0 += value;
                self.custom_sums[ci].1 += 1;
            }
        }
        self.rows.push(row);
    }
}

fn sort_rows(rows: &mut [Arc<MarkupRow>], key: &ListKey) {
    rows.sort_by(|a, b| {
        let order = match key.sort {
            SortColumn::Page => a.page.cmp(&b.page),
            SortColumn::Space => a.space.cmp(&b.space),
            SortColumn::Type => a.kind.cmp(b.kind),
            SortColumn::Subject => a.subject.cmp(&b.subject),
            SortColumn::Author => a.author.cmp(&b.author),
            SortColumn::Status => a.status.label().cmp(b.status.label()),
            SortColumn::Measurement => a
                .measurement_sort_key()
                .partial_cmp(&b.measurement_sort_key())
                .unwrap_or(std::cmp::Ordering::Equal),
            SortColumn::Total => a
                .total_cost
                .unwrap_or(0.)
                .partial_cmp(&b.total_cost.unwrap_or(0.))
                .unwrap_or(std::cmp::Ordering::Equal),
        };
        if key.ascending {
            order
        } else {
            order.reverse()
        }
    });
}
