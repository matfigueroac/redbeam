//! Search is independent of egui. Keep one query, with one hit per markup or sheet.
use super::{document::DocumentTab, markup::Markup};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Markup(Uuid),
    Page(usize),
}

pub struct Hit {
    pub target: Target,
    pub page: usize,
    pub snippet: String,
}

// Edits and undo can replace individual fields without changing modified_at.
// Compare only searchable fields, never geometry, attachments or undo history.
struct MarkupText {
    id: Uuid,
    page: usize,
    fields: [String; 5],
}

fn fields(m: &Markup) -> [&str; 5] {
    [
        &m.subject,
        &m.label,
        &m.comment,
        &m.author,
        m.text_content().unwrap_or(""),
    ]
}

impl MarkupText {
    fn matches(&self, m: &Markup) -> bool {
        self.id == m.id && self.page == m.page_index && self.fields == fields(m)
    }
}

#[derive(Default)]
pub struct SearchResults {
    source: Option<(Uuid, u64, bool)>,
    query: String,
    marks: Vec<MarkupText>,
    pub mark_hits: Vec<Hit>,
    pub page_hits: Vec<Hit>,
}

impl SearchResults {
    /// Returns true when the list may have changed. PDF text is replaced once
    /// per render revision, independently of edits to the markups.
    pub fn refresh(&mut self, tab: &DocumentTab, query: &str) -> bool {
        let source = (tab.id, tab.render_revision, tab.search_ready);
        let query = query.trim();
        let changed = self.source != Some(source) || self.query != query;
        let edits = self.marks.len() != tab.markups.len()
            || self
                .marks
                .iter()
                .zip(&tab.markups)
                .any(|(old, m)| !old.matches(m));
        if !changed && !edits {
            return false;
        }
        let needle = query.to_lowercase();
        if edits {
            self.marks = tab
                .markups
                .iter()
                .map(|m| MarkupText {
                    id: m.id,
                    page: m.page_index,
                    fields: fields(m).map(str::to_owned),
                })
                .collect();
        }
        self.mark_hits.clear();
        for m in &self.marks {
            if let Some(snippet) = extract_snippet(&m.fields.join(" "), &needle) {
                self.mark_hits.push(Hit {
                    target: Target::Markup(m.id),
                    page: m.page,
                    snippet,
                });
            }
        }
        if changed {
            self.query = query.to_owned();
            self.source = Some(source);
            self.page_hits.clear();
            if tab.search_ready {
                for (page, text) in tab.search_text_by_page.iter().enumerate() {
                    if let Some(snippet) = extract_snippet(text, &needle) {
                        self.page_hits.push(Hit {
                            target: Target::Page(page),
                            page,
                            snippet,
                        });
                    }
                }
            }
        }
        true
    }
}

fn extract_snippet(text: &str, needle: &str) -> Option<String> {
    let pos = text.to_lowercase().find(needle)?;
    let original = if text.is_ascii() {
        pos
    } else {
        // Unicode lowercase may change byte lengths (e.g. İ).
        let mut folded = 0;
        text.char_indices()
            .find(|(_, c)| {
                folded += c.to_lowercase().map(char::len_utf8).sum::<usize>();
                folded > pos
            })?
            .0
    };
    let start = text[..original]
        .char_indices()
        .rev()
        .nth(23)
        .map_or(0, |(i, _)| i);
    let end = text[original..]
        .char_indices()
        .nth(64)
        .map_or(text.len(), |(i, _)| original + i);
    Some(
        text[start..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::io::open_demo_chile_document;

    #[test]
    fn snippets_preserve_drawing_codes_and_unicode() {
        let text = "İZMİR — ÁREA CUBIERTA\nPV-01";
        assert_eq!(
            extract_snippet(text, "pv-01").as_deref(),
            Some("İZMİR — ÁREA CUBIERTA PV-01")
        );
        assert!(extract_snippet(text, "cimentación").is_none());
    }

    #[test]
    fn cache_tracks_worker_revisions_documents_and_edits() {
        let mut tab = open_demo_chile_document().unwrap();
        let mut results = SearchResults::default();
        tab.search_text_by_page[0] = "CÓDIGO Z99".into();
        assert!(results.refresh(&tab, "z99"));
        assert!(results.page_hits.is_empty());
        tab.search_ready = true;
        assert!(results.refresh(&tab, "z99"));
        assert_eq!(results.page_hits.len(), 1);
        assert!(!results.refresh(&tab, "  z99 "));
        let page = results.page_hits[0].snippet.as_ptr();
        tab.markups[0].comment = "Revisar Z99".into();
        assert!(results.refresh(&tab, "z99"));
        assert_eq!(
            results.mark_hits[0].target,
            Target::Markup(tab.markups[0].id)
        );
        assert_eq!(results.page_hits[0].snippet.as_ptr(), page);
        tab.markups.remove(0);
        assert!(results.refresh(&tab, "z99"));
        assert!(results.mark_hits.is_empty());
        tab.render_revision += 1;
        tab.search_text_by_page.swap(0, 1);
        assert!(results.refresh(&tab, "z99"));
        assert_eq!(results.page_hits[0].target, Target::Page(1));
        tab.id = Uuid::new_v4();
        tab.search_text_by_page[1].clear();
        assert!(results.refresh(&tab, "z99"));
        assert!(results.page_hits.is_empty());
    }
}
