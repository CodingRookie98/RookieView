// SPDX-License-Identifier: GPL-3.0-only
//! Directory image collection and document navigation state.
//!
//! This module is UI-independent: it reads one directory layer and keeps the ordered image
//! paths plus the current position.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::document_ref::{
    ArchiveGroupMode, DocumentRef, NaturalComparator, NaturalSortMode, SortKeyMeta,
    compare_sort_meta,
};
use crate::ports::DateTakenProvider;
use crate::reading::SortOrder;
use crate::settings::NavBoundaryPolicy;
use crate::{FormatKind, ImageError};

pub use crate::natural_sort::natural_cmp;

/// Result of a bounded or wrapping navigation step inside [`DocumentList`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavOutcome {
    /// Successfully moved to the returned image path.
    Moved(PathBuf),
    /// Successfully moved to an archive or disk document without fabricating a path.
    MovedDocument(DocumentRef),
    /// Hit the beginning of the list under [`NavBoundaryPolicy::StopWithHint`].
    HitFirst,
    /// Alias of [`NavOutcome::HitFirst`] for document-oriented callers.
    DocHitFirst,
    /// Hit the end of the list under [`NavBoundaryPolicy::StopWithHint`].
    HitLast,
    /// Alias of [`NavOutcome::HitLast`] for document-oriented callers.
    DocHitLast,
    /// The document list is empty.
    Empty,
}

impl NavOutcome {
    /// Return the moved path for legacy disk callers.
    pub fn moved_path(&self) -> Option<&Path> {
        match self {
            Self::Moved(path) => Some(path),
            Self::MovedDocument(doc) => doc.as_disk_path(),
            _ => None,
        }
    }

    /// Return the moved typed document for both disk and archive members.
    pub fn moved_document(&self) -> Option<&DocumentRef> {
        match self {
            Self::MovedDocument(doc) => Some(doc),
            _ => None,
        }
    }
}

/// Collect supported image files directly inside `dir`.
///
/// Only immediate children are inspected. Non-files (including directories whose names end in
/// an image extension) and files whose extensions are not recognized by
/// [`FormatKind::from_path`] are skipped. Results are sorted with [`natural_cmp`] on the file
/// name, with the full path as a final deterministic tie-break.
///
/// # Errors
///
/// Returns [`ImageError::Io`] if `dir` cannot be read or an entry cannot be inspected.
pub fn collect_images(dir: &Path) -> Result<Vec<PathBuf>, ImageError> {
    let mut images = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        if FormatKind::from_path(&path).is_none() {
            continue;
        }
        images.push(path);
    }

    images.sort_by(|left, right| {
        let left_name = left
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let right_name = right
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        natural_cmp(&left_name, &right_name).then_with(|| left.cmp(right))
    });

    Ok(images)
}

/// Ordered image files from one directory and the current position in that list.
///
/// A non-empty list always has a current index. Navigation wraps around; an empty list has no
/// current file, and all navigation methods return `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentList {
    pub(crate) docs: Vec<DocumentRef>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) current: Option<usize>,
}

impl DocumentList {
    /// Build a list directly from an ordered slice of paths in memory (zero disk I/O).
    ///
    /// When `files` is empty, `current` is `None`. Otherwise, an out-of-range or `None`
    /// selection falls back to `Some(0)`.
    pub fn from_paths(files: Vec<PathBuf>, current: Option<usize>) -> Self {
        let docs = files
            .iter()
            .cloned()
            .map(DocumentRef::Disk)
            .collect::<Vec<_>>();
        let current = if docs.is_empty() {
            None
        } else {
            Some(current.filter(|&index| index < docs.len()).unwrap_or(0))
        };
        Self {
            docs,
            files,
            current,
        }
    }

    /// Build a list directly from typed documents (disk files and/or archive members).
    pub fn from_documents(docs: Vec<DocumentRef>, current: Option<usize>) -> Self {
        let current = if docs.is_empty() {
            None
        } else {
            Some(current.filter(|&index| index < docs.len()).unwrap_or(0))
        };
        let files = docs
            .iter()
            .filter_map(|doc| doc.as_disk_path().map(Path::to_path_buf))
            .collect();
        Self {
            docs,
            files,
            current,
        }
    }

    /// Return all documents (disk and archive) in display order.
    pub fn docs(&self) -> &[DocumentRef] {
        &self.docs
    }

    /// Return the current typed document, or `None` for an empty list.
    pub fn current_doc(&self) -> Option<&DocumentRef> {
        let index = self.current?;
        self.docs.get(index)
    }

    /// Return the typed document at `index`.
    pub fn doc_at(&self, index: usize) -> Option<&DocumentRef> {
        self.docs.get(index)
    }

    /// Return `true` when the list contains any archive member.
    pub fn is_archive_session(&self) -> bool {
        self.docs.iter().any(DocumentRef::is_archive_member)
    }

    /// Return the current document as a disk path only for [`DocumentRef::Disk`].
    pub fn current_path(&self) -> Option<&Path> {
        self.current_doc().and_then(DocumentRef::as_disk_path)
    }

    /// Build a list from the parent directory of `path` and select `path`.
    ///
    /// The file name is matched against the collected image files in its parent directory.
    /// An empty parent (for example `image.png`) is treated as the current directory.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Unsupported`] when `path` has an unsupported extension (checked
    /// before reading the directory), and [`ImageError::Io`] when the parent directory cannot
    /// be read or `path` is not a collected image file in that directory.
    pub fn from_file(path: &Path) -> Result<Self, ImageError> {
        if FormatKind::from_path(path).is_none() {
            return Err(ImageError::Unsupported(format!(
                "unsupported file extension: {}",
                path.display()
            )));
        }

        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let files = collect_images(parent)?;
        let name = path.file_name().ok_or_else(|| {
            ImageError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("file has no name: {}", path.display()),
            ))
        })?;
        let current = files
            .iter()
            .position(|candidate| candidate.file_name() == Some(name))
            .ok_or_else(|| {
                ImageError::Io(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("image not found in directory: {}", path.display()),
                ))
            })?;

        Ok(Self::from_paths(files, Some(current)))
    }

    /// Build a list from the image files directly inside `dir`.
    ///
    /// The first file is selected when the directory contains images; an empty directory
    /// produces an empty list.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Io`] when `dir` cannot be read or an entry cannot be inspected.
    pub fn from_dir(dir: &Path) -> Result<Self, ImageError> {
        let files = collect_images(dir)?;
        Ok(Self::from_paths(files, None))
    }

    /// Return all collected image paths in natural order (disk documents only).
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Return the number of documents in the list (disk and archive members).
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    /// Return `true` when the list contains no documents.
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Return the zero-based index of the current image, or `None` for an empty list.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// Return the current image path, or `None` for an empty list or archive member.
    pub fn current(&self) -> Option<&Path> {
        self.current_path()
    }

    /// Move to the next typed document, wrapping from the last document to the first.
    pub fn next_doc(&mut self) -> Option<&DocumentRef> {
        self.step_doc(1)
    }

    /// Move to the previous typed document, wrapping from the first document to the last.
    pub fn prev_doc(&mut self) -> Option<&DocumentRef> {
        self.step_doc(-1)
    }

    /// Select the first typed document.
    pub fn first_doc(&mut self) -> Option<&DocumentRef> {
        self.jump_doc(0)
    }

    /// Select the last typed document.
    pub fn last_doc(&mut self) -> Option<&DocumentRef> {
        let index = self.docs.len().checked_sub(1)?;
        self.jump_doc(index)
    }

    /// Move by `delta` documents with modulo wrapping.
    pub fn step_doc(&mut self, delta: isize) -> Option<&DocumentRef> {
        let len = self.docs.len();
        if len == 0 {
            return None;
        }
        let index =
            (self.current.unwrap_or(0) as i128 + delta as i128).rem_euclid(len as i128) as usize;
        self.current = Some(index);
        self.current_doc()
    }

    /// Select the typed document at `index`.
    pub fn jump_doc(&mut self, index: usize) -> Option<&DocumentRef> {
        if index >= self.docs.len() {
            return None;
        }
        self.current = Some(index);
        self.current_doc()
    }

    /// Return typed neighbors ordered by `+1, -1, +2, -2, ...` priority.
    pub fn neighbor_docs(&self, radius: usize) -> Vec<DocumentRef> {
        let Some(cur) = self.current else {
            return Vec::new();
        };
        let len = self.docs.len();
        if len == 0 || radius == 0 {
            return Vec::new();
        }
        let mut neighbors = Vec::with_capacity(radius.saturating_mul(2));
        for offset in 1..=radius {
            if let Some(next_idx) = cur.checked_add(offset)
                && next_idx < len
            {
                neighbors.push(self.docs[next_idx].clone());
            }
            if let Some(prev_idx) = cur.checked_sub(offset) {
                neighbors.push(self.docs[prev_idx].clone());
            }
        }
        neighbors
    }

    /// Move to the next image, wrapping from the last image to the first.
    ///
    /// Returns the new current path, or `None` if the list is empty.
    #[expect(
        clippy::should_implement_trait,
        reason = "wrapping navigation returns a borrowed &Path and does not match Iterator::next semantics"
    )]
    pub fn next(&mut self) -> Option<&Path> {
        self.step(1)
    }

    /// Move to the previous image, wrapping from the first image to the last.
    ///
    /// Returns the new current path, or `None` if the list is empty.
    pub fn prev(&mut self) -> Option<&Path> {
        self.step(-1)
    }

    /// Select the first image and return it, or `None` if the list is empty.
    pub fn first(&mut self) -> Option<&Path> {
        self.jump(0)
    }

    /// Select the last image and return it, or `None` if the list is empty.
    pub fn last(&mut self) -> Option<&Path> {
        let index = self.docs.len().checked_sub(1)?;
        self.jump(index)
    }

    /// Move by `delta` images with modulo wrapping (positive forward, negative backward).
    ///
    /// For example, `step(10)` moves ten positions forward and `step(-10)` ten positions
    /// backward; values larger than the list length wrap. Returns the new current path, or
    /// `None` if the list is empty.
    pub fn step(&mut self, delta: isize) -> Option<&Path> {
        self.step_doc(delta);
        self.current_path()
    }

    /// Select the image at `index`.
    ///
    /// An out-of-range index returns `None` and leaves the current selection unchanged.
    /// Returns the selected path on success; an empty list always returns `None`.
    pub fn jump(&mut self, index: usize) -> Option<&Path> {
        self.jump_doc(index)?;
        self.current_path()
    }

    /// Return the current image's file name without formatting decorations.
    pub fn file_name(&self) -> Option<Cow<'_, str>> {
        let doc = self.current_doc()?;
        Some(Cow::Owned(doc.display_name().to_owned()))
    }

    /// Return the parent folder name of the current image, if available.
    pub fn folder_name(&self) -> Option<Cow<'_, str>> {
        let doc = self.current_doc()?;
        match doc {
            DocumentRef::Disk(path) => {
                let parent = path.parent()?;
                let name = parent.file_name()?;
                Some(Cow::Owned(name.to_string_lossy().into_owned()))
            }
            DocumentRef::ArchiveMember {
                archive_path,
                logical_parent,
                ..
            } => {
                if logical_parent.is_empty() {
                    archive_path
                        .file_name()
                        .map(|name| Cow::Owned(name.to_string_lossy().into_owned()))
                } else {
                    Some(Cow::Owned(logical_parent.clone()))
                }
            }
        }
    }

    /// Return the 1-based `(index, total)` position in the list, or `None` if empty.
    pub fn position(&self) -> Option<(usize, usize)> {
        let index = self.current?;
        if self.docs.is_empty() {
            return None;
        }
        Some((index + 1, self.docs.len()))
    }

    /// Move to the next image according to `policy`.
    pub fn next_with(&mut self, policy: NavBoundaryPolicy) -> NavOutcome {
        self.step_with(1, policy)
    }

    /// Move to the previous image according to `policy`.
    pub fn prev_with(&mut self, policy: NavBoundaryPolicy) -> NavOutcome {
        self.step_with(-1, policy)
    }

    /// Move by `delta` images according to `policy`.
    pub fn step_with(&mut self, delta: isize, policy: NavBoundaryPolicy) -> NavOutcome {
        self.step_with_result(delta, policy)
    }

    /// Map a typed moved document back to legacy `Moved(path)` for disk documents.
    fn moved_outcome(&self, doc: DocumentRef) -> NavOutcome {
        match &doc {
            DocumentRef::Disk(path) if !self.is_archive_session() => {
                NavOutcome::Moved(path.clone())
            }
            _ => NavOutcome::MovedDocument(doc),
        }
    }

    /// Move by `delta` documents according to `policy`.
    fn step_with_result(&mut self, delta: isize, policy: NavBoundaryPolicy) -> NavOutcome {
        let Some(current) = self.current else {
            return NavOutcome::Empty;
        };
        let len = self.docs.len();
        if len == 0 {
            return NavOutcome::Empty;
        }
        match policy {
            NavBoundaryPolicy::Wrap => {
                let index = (current as i128 + delta as i128).rem_euclid(len as i128) as usize;
                self.current = Some(index);
                self.moved_outcome(self.docs[index].clone())
            }
            NavBoundaryPolicy::StopWithHint => {
                let target = current as i128 + delta as i128;
                if target < 0 {
                    if current == 0 {
                        return NavOutcome::HitFirst;
                    }
                    self.current = Some(0);
                    return self.moved_outcome(self.docs[0].clone());
                }
                if target >= len as i128 {
                    let last = len - 1;
                    if current == last {
                        return NavOutcome::HitLast;
                    }
                    self.current = Some(last);
                    return self.moved_outcome(self.docs[last].clone());
                }
                let index = target as usize;
                self.current = Some(index);
                self.moved_outcome(self.docs[index].clone())
            }
        }
    }

    /// Re-sort the list deterministically by `order`, preserving the current image selection.
    pub fn sort_by(&mut self, order: SortOrder) {
        self.sort_by_with_provider(order, None);
    }

    /// Re-sort by `order`, using `provider` for `Taken*` keys, preserving the current image.
    pub fn sort_by_with_provider(
        &mut self,
        order: SortOrder,
        provider: Option<&dyn DateTakenProvider>,
    ) {
        self.sort_documents_with_meta(
            order,
            NaturalSortMode::ExplorerLogical,
            ArchiveGroupMode::Mixed,
            &crate::UnicodeNaturalComparator,
            provider,
        );
    }

    /// Re-sort typed documents with explicit natural-collation and archive/folder grouping policy.
    ///
    /// Disk documents read host metadata only when needed by `order`; archive members use only
    /// their header-provided `size_hint` / `modified_unix_secs` and never call `fs::metadata`.
    /// The current selection follows the original [`DocumentRef::cache_key`].
    pub fn sort_documents_with_meta(
        &mut self,
        order: SortOrder,
        natural_mode: NaturalSortMode,
        group_mode: ArchiveGroupMode,
        comparator: &dyn NaturalComparator,
        provider: Option<&dyn DateTakenProvider>,
    ) {
        if self.docs.len() <= 1 {
            return;
        }
        let selected_key = self.current_doc().map(DocumentRef::cache_key);
        let mut rows: Vec<SortRow> = self
            .docs
            .drain(..)
            .map(|doc| SortRow::load(doc, order, provider))
            .collect();
        rows.sort_by(|left, right| {
            compare_sort_row(left, right, order, natural_mode, group_mode, comparator)
        });
        self.docs = rows.into_iter().map(|row| row.doc).collect();
        self.files = self
            .docs
            .iter()
            .filter_map(|doc| doc.as_disk_path().map(Path::to_path_buf))
            .collect();
        self.current = selected_key
            .and_then(|key| self.docs.iter().position(|doc| doc.cache_key() == key))
            .or_else(|| (!self.docs.is_empty()).then_some(0));
    }

    /// Return up to `2 * radius` neighboring paths ordered by `+1, -1, +2, -2, ...` priority.
    pub fn neighbor_paths(&self, radius: usize) -> Vec<PathBuf> {
        self.neighbor_docs(radius)
            .into_iter()
            .filter_map(|doc| doc.as_disk_path().map(Path::to_path_buf))
            .collect()
    }
}

struct SortRow {
    doc: DocumentRef,
    meta: SortKeyMeta,
    parent_key: String,
}

impl SortRow {
    fn load(doc: DocumentRef, order: SortOrder, provider: Option<&dyn DateTakenProvider>) -> Self {
        let meta = match &doc {
            DocumentRef::Disk(path) => load_disk_sort_meta(path, order, provider),
            DocumentRef::ArchiveMember {
                size_hint,
                modified_unix_secs,
                ..
            } => SortKeyMeta {
                size: *size_hint,
                modified_unix_secs: *modified_unix_secs,
                created_unix_secs: None,
                taken_unix_secs: None,
                is_archive_member: true,
            },
        };
        let parent_key = doc_parent_key(&doc);
        Self {
            doc,
            meta,
            parent_key,
        }
    }
}

fn load_disk_sort_meta(
    path: &Path,
    order: SortOrder,
    provider: Option<&dyn DateTakenProvider>,
) -> SortKeyMeta {
    let needs_fs = matches!(
        order,
        SortOrder::ModifiedAsc
            | SortOrder::ModifiedDesc
            | SortOrder::SizeAsc
            | SortOrder::SizeDesc
            | SortOrder::CreatedAsc
            | SortOrder::CreatedDesc
    );
    let (size, modified_unix_secs, created_unix_secs) = if needs_fs {
        match fs::metadata(path) {
            Ok(meta) => {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_nanos() as i64);
                let created = meta
                    .created()
                    .or_else(|_| meta.modified())
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_nanos() as i64);
                (Some(meta.len()), modified, created)
            }
            Err(_) => (None, None, None),
        }
    } else {
        (None, None, None)
    };
    let taken_unix_secs = if matches!(order, SortOrder::TakenAsc | SortOrder::TakenDesc) {
        provider.and_then(|provider| provider.taken_key(path))
    } else {
        None
    };
    SortKeyMeta {
        size,
        modified_unix_secs,
        created_unix_secs,
        taken_unix_secs,
        is_archive_member: false,
    }
}

fn doc_parent_key(doc: &DocumentRef) -> String {
    match doc {
        DocumentRef::Disk(path) => path
            .parent()
            .map(|parent| parent.to_string_lossy().into_owned())
            .unwrap_or_default(),
        DocumentRef::ArchiveMember {
            archive_path,
            nested_chain,
            logical_parent,
            ..
        } => format!(
            "{}|{:?}|{}",
            archive_path.to_string_lossy(),
            nested_chain,
            logical_parent
        ),
    }
}

fn doc_container_key(doc: &DocumentRef) -> String {
    match doc {
        DocumentRef::Disk(_) => String::new(),
        DocumentRef::ArchiveMember {
            archive_path,
            nested_chain,
            ..
        } => format!("{}|{:?}", archive_path.to_string_lossy(), nested_chain),
    }
}

fn compare_sort_row(
    left: &SortRow,
    right: &SortRow,
    order: SortOrder,
    natural_mode: NaturalSortMode,
    group_mode: ArchiveGroupMode,
    comparator: &dyn NaturalComparator,
) -> Ordering {
    let grouped = match group_mode {
        ArchiveGroupMode::Mixed => Ordering::Equal,
        ArchiveGroupMode::FoldersAndArchivesFirst => {
            let left_rank = if left.doc.is_archive_member() { 1 } else { 0 };
            let right_rank = if right.doc.is_archive_member() { 1 } else { 0 };
            left_rank
                .cmp(&right_rank)
                .then_with(|| left.parent_key.cmp(&right.parent_key))
        }
        ArchiveGroupMode::ArchiveGrouping => {
            let left_rank = if left.doc.is_archive_member() { 0 } else { 1 };
            let right_rank = if right.doc.is_archive_member() { 0 } else { 1 };
            left_rank
                .cmp(&right_rank)
                .then_with(|| doc_container_key(&left.doc).cmp(&doc_container_key(&right.doc)))
                .then_with(|| left.parent_key.cmp(&right.parent_key))
        }
    };
    grouped.then_with(|| {
        compare_sort_meta(
            &left.meta,
            &right.meta,
            order,
            left.doc.display_name(),
            right.doc.display_name(),
            natural_mode,
            comparator,
        )
    })
}
