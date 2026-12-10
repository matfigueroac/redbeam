//! Shared selection commands for keyboard, canvas, properties and menus.
use super::{document::DocumentTab, markup::Markup};
use crate::geometry::{hit_test::translate_markup, math::Point2};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

impl DocumentTab {
    pub(crate) fn editable_selection(&self) -> HashSet<Uuid> {
        let selected: HashSet<_> = self.selected_ids.iter().copied().collect();
        self.markups
            .iter()
            .filter(|m| selected.contains(&m.id) && !self.is_markup_locked(m))
            .map(|m| m.id)
            .collect()
    }

    pub fn move_selection(&mut self, delta: Point2) -> bool {
        self.translate_selection(delta, true)
    }

    pub(crate) fn translate_selection(&mut self, delta: Point2, start_undo: bool) -> bool {
        if self.selected_ids.is_empty()
            || !delta.x.is_finite()
            || !delta.y.is_finite()
            || (delta.x == 0. && delta.y == 0.)
        {
            return false;
        }
        let ids = self.editable_selection();
        if ids.is_empty() {
            return false;
        }
        if start_undo {
            self.push_undo();
        } else {
            self.mark_edited();
        }
        let now = chrono::Utc::now();
        for m in &mut self.markups {
            if ids.contains(&m.id) {
                translate_markup(m, delta);
                m.modified_at = now;
            }
        }
        true
    }

    pub fn toggle_selection_lock(&mut self) -> Option<bool> {
        let eligible: Vec<_> = self
            .selected_markups()
            .into_iter()
            .filter(|m| !self.is_layer_locked(&m.layer))
            .collect();
        let lock = eligible.iter().any(|m| !m.locked);
        let ids: HashSet<_> = eligible
            .into_iter()
            .filter(|m| m.locked != lock)
            .map(|m| m.id)
            .collect();
        if ids.is_empty() {
            return None;
        }
        self.push_undo();
        for m in &mut self.markups {
            if ids.contains(&m.id) {
                m.locked = lock;
                m.modified_at = chrono::Utc::now();
            }
        }
        Some(lock)
    }

    pub fn insert_copies(
        &mut self,
        mut copies: Vec<Markup>,
        page: Option<usize>,
        offset: f64,
    ) -> usize {
        copies.retain(|m| {
            !self.is_layer_locked(&m.layer) && page.unwrap_or(m.page_index) < self.pages.len()
        });
        if copies.is_empty() {
            return 0;
        }
        self.push_undo();
        let mut groups = HashMap::new();
        let now = chrono::Utc::now();
        self.selected_ids.clear();
        for m in &mut copies {
            m.id = Uuid::new_v4();
            m.locked = false;
            m.page_index = page.unwrap_or(m.page_index);
            m.group_id = m
                .group_id
                .map(|id| *groups.entry(id).or_insert_with(Uuid::new_v4));
            self.ensure_layer(&m.layer);
            if offset != 0. {
                translate_markup(m, Point2::new(offset, offset));
            }
            m.created_at = now;
            m.modified_at = now;
            self.selected_ids.push(m.id);
        }
        let count = copies.len();
        self.markups.extend(copies);
        count
    }

    pub fn bring_selected_to_front(&mut self) {
        self.reorder_selection(true);
    }
    pub fn send_selected_to_back(&mut self) {
        self.reorder_selection(false);
    }

    fn reorder_selection(&mut self, front: bool) {
        let ids = self.editable_selection();
        if ids.is_empty() {
            return;
        }
        let back = |m: &Markup| ids.contains(&m.id) != front;
        if self.markups.is_sorted_by_key(|m| !back(m)) {
            return;
        }
        self.push_undo();
        let (mut first, last): (Vec<_>, Vec<_>) = self.markups.drain(..).partition(back);
        first.extend(last);
        self.markups = first;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::io::open_demo_chile_document;

    #[test]
    fn mixed_selection_respects_locks_and_restores_selection() {
        let mut tab = open_demo_chile_document().unwrap();
        tab.markups[0].locked = true;
        tab.markups[1].locked = false;
        let ids: Vec<_> = tab.markups[..2].iter().map(|m| m.id).collect();
        tab.selected_ids = ids.clone();
        let before = tab.markups.clone();
        assert!(!tab.group_selected());
        assert!(!tab.move_selection(Point2::new(0., 0.)));
        assert!(tab.move_selection(Point2::new(7., 9.)));
        let revision = tab.edit_revision;
        assert!(tab.translate_selection(Point2::new(1., 2.), false));
        assert!(tab.edit_revision > revision);
        assert_eq!(tab.markups[0], before[0]);
        assert_ne!(tab.markups[1], before[1]);
        assert_eq!(tab.undo_stack.len(), 1);
        assert!(tab.undo());
        assert_eq!(tab.markups, before);
        assert_eq!(tab.delete_selected(), 1);
        assert!(tab.undo());
        assert_eq!(tab.selected_ids, ids);
        assert!(tab.redo());
        assert_eq!(tab.selected_ids, vec![ids[0]]);
    }

    #[test]
    fn copying_groups_is_atomic_and_does_not_reuse_ids() {
        let mut tab = open_demo_chile_document().unwrap();
        for m in &mut tab.markups[..2] {
            m.locked = false;
            m.group_id = None;
        }
        tab.selected_ids = tab.markups[..2].iter().map(|m| m.id).collect();
        assert!(tab.group_selected());
        let old = tab.markups[..2].to_vec();
        let n = tab.markups.len();
        assert_eq!(tab.insert_copies(old.clone(), Some(1), 0.), 2);
        assert_ne!(tab.markups[n].group_id, old[0].group_id);
        assert_eq!(tab.markups[n].group_id, tab.markups[n + 1].group_id);
        assert_eq!(tab.markups[n].page_index, 1);
        assert!(tab.undo());
        assert_eq!(tab.markups.len(), n);
        for layer in &mut tab.layers {
            layer.locked = true;
        }
        assert_eq!(tab.toggle_selection_lock(), None);
        assert!(!tab.ungroup_selected());
        assert_eq!(tab.insert_copies(old, Some(1), 0.), 0);
        assert!(tab.redo());
    }
}
