//! Structured result type shared by `preview()` and `apply()` so the UI
//! renders the same shape either way — the only difference is whether the
//! actions described actually happened.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ReportAction {
    /// A junction was (or would be) created.
    LinkCreated,
    /// Cross-volume fallback: a real copy was (or would be) made instead of
    /// a junction.
    CopiedInsteadOfLinked,
    /// A file was merged in place.
    Merged,
    /// A file was copied once (no ongoing link).
    Copied,
    /// A mod was (or would be) installed to satisfy the pack's mod list.
    ModInstalled,
    /// Nothing needed to change; already in the desired state.
    NoOp,
    /// A conflict was found that needs an explicit adopt-strategy decision
    /// before anything can be touched.
    ConflictNeedsResolution,
    /// The target was detached, materializing real content back into the
    /// instance.
    DetachedMaterialized,
    /// The target was detached and discarded.
    DetachedDiscarded,
    /// The operation failed; see `detail`.
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReportEntry {
    pub instance_id: String,
    pub target_label: String,
    pub action: ReportAction,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SyncReport {
    pub pack_id: String,
    /// True for a `preview()` result (nothing was touched), false for an
    /// `apply()`/`detach()` result.
    pub dry_run: bool,
    pub entries: Vec<ReportEntry>,
}

/// Per-outcome counts from [`SyncReport::summary`].
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncReportSummary {
    /// Entries that would create a link, copy, merge, install or detach.
    pub would_change: usize,
    /// Entries already in the desired state.
    pub unchanged: usize,
    /// Entries blocked until the user picks an adopt strategy.
    pub conflicts: usize,
    /// Entries that failed.
    pub failed: usize,
}

impl SyncReport {
    pub fn new(pack_id: impl Into<String>, dry_run: bool) -> Self {
        Self {
            pack_id: pack_id.into(),
            dry_run,
            entries: Vec::new(),
        }
    }

    pub fn push(
        &mut self,
        instance_id: impl Into<String>,
        target_label: impl Into<String>,
        action: ReportAction,
        detail: impl Into<String>,
    ) {
        self.entries.push(ReportEntry {
            instance_id: instance_id.into(),
            target_label: target_label.into(),
            action,
            detail: detail.into(),
        });
    }

    /// Counts per outcome, so the UI can state the blast radius of an apply
    /// ("3 will change, 1 needs a decision") before the user confirms.
    pub fn summary(&self) -> SyncReportSummary {
        let mut s = SyncReportSummary::default();
        for e in &self.entries {
            match e.action {
                ReportAction::NoOp => s.unchanged += 1,
                ReportAction::ConflictNeedsResolution => s.conflicts += 1,
                ReportAction::Failed => s.failed += 1,
                _ => s.would_change += 1,
            }
        }
        s
    }

    pub fn conflict_entries(&self) -> impl Iterator<Item = &ReportEntry> {
        self.entries
            .iter()
            .filter(|e| e.action == ReportAction::ConflictNeedsResolution)
    }

    pub fn has_unresolved_conflicts(&self) -> bool {
        self.entries
            .iter()
            .any(|e| e.action == ReportAction::ConflictNeedsResolution)
    }

    pub fn has_failures(&self) -> bool {
        self.entries
            .iter()
            .any(|e| e.action == ReportAction::Failed)
    }
}
