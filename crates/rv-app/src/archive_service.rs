// SPDX-License-Identifier: GPL-3.0-only
//! Application-level archive runtime service wrapping `CompositeArchiveBackend`.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use rv_archive::composite::CompositeArchiveBackend;
use rv_archive::external_rar::ExternalChildGuard;
use rv_archive::rar_discovery::{ExternalToolInfo, discover_external_tools};
use rv_core::document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveLimits,
    ArchivePassword,
};
use rv_core::{
    AppConfig, ArchiveListing, ArchiveReadRequest, ArchiveSessionBackend, DecodedImage,
    DocumentList, DocumentRef, ImageError,
};

use crate::platform::archive_platform::{ProcessJobGuard, discover_registry_archive_tools};
use crate::platform::natural_sort::PlatformNaturalComparator;
use rv_image::DecodeLimits;

/// Configuration for constructing an [`ArchiveService`].
#[derive(Debug, Clone)]
pub struct ArchiveServiceConfig {
    /// Optional explicit external archive tool path from `AppConfig::external_archive_tool_path`.
    pub external_tool_path: Option<PathBuf>,
    /// Registry-derived candidates injected from `rv-app`.
    pub registry_candidates: Vec<PathBuf>,
    /// Archive resource limits (defaults to ADR-0014 defaults).
    pub limits: ArchiveLimits,
}

impl Default for ArchiveServiceConfig {
    fn default() -> Self {
        Self {
            external_tool_path: None,
            registry_candidates: discover_registry_archive_tools(),
            limits: ArchiveLimits::default(),
        }
    }
}

/// Result of opening an archive for document navigation: previewable image members and
/// separately-classified nested archives for Wave 3B drill-down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveOpenOutcome {
    pub listing: ArchiveListing,
    pub documents: Vec<DocumentRef>,
    pub nested_archives: Vec<ArchiveEntryRef>,
}

/// Thread-safe runtime adapter over [`CompositeArchiveBackend`].
pub struct ArchiveService {
    backend: Arc<Mutex<CompositeArchiveBackend>>,
    limits: ArchiveLimits,
    registry_candidates: Vec<PathBuf>,
    guard: Arc<ProcessJobGuard>,
}

impl std::fmt::Debug for ArchiveService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArchiveService")
            .field("limits", &self.limits)
            .field("registry_candidates", &self.registry_candidates.len())
            .field("guard", &self.guard)
            .finish()
    }
}

impl ArchiveService {
    /// Construct a service from configuration, wiring the platform Job Object guard and
    /// registry-derived external tool candidates.
    pub fn new(config: ArchiveServiceConfig) -> Self {
        let guard = Arc::new(ProcessJobGuard::new());
        let backend = Self::build_backend(
            config.external_tool_path.as_deref(),
            &config.registry_candidates,
            Arc::clone(&guard) as Arc<dyn ExternalChildGuard>,
        );
        Self {
            backend: Arc::new(Mutex::new(backend)),
            limits: config.limits,
            registry_candidates: config.registry_candidates,
            guard,
        }
    }

    fn build_backend(
        explicit_tool_path: Option<&Path>,
        registry_candidates: &[PathBuf],
        guard: Arc<dyn ExternalChildGuard>,
    ) -> CompositeArchiveBackend {
        let mut backend = match explicit_tool_path {
            Some(path) => CompositeArchiveBackend::with_external_tool_path(path.to_path_buf()),
            None => CompositeArchiveBackend::new(),
        };
        backend = backend.with_registry_candidates(registry_candidates.to_vec());
        backend.with_guard(guard)
    }

    /// Return the configured archive resource limits.
    pub fn limits(&self) -> &ArchiveLimits {
        &self.limits
    }

    /// Update the external archive tool path and rebuild the composite backend.
    pub fn set_external_tool_path(&self, path: Option<PathBuf>) {
        let backend = Self::build_backend(
            path.as_deref(),
            &self.registry_candidates,
            Arc::clone(&self.guard) as Arc<dyn ExternalChildGuard>,
        );
        let mut slot = self.lock_backend();
        *slot = backend;
    }

    /// Probe the currently discoverable external RAR extractor (7-Zip or UnRAR) and return
    /// its validated path/flavor/version for Settings display.
    pub fn probe_external_rar_tool(&self) -> Result<ExternalToolInfo, ImageError> {
        let explicit = {
            let slot = self.lock_backend();
            slot.explicit_tool_path().map(Path::to_path_buf)
        };
        let tools = discover_external_tools(explicit.as_deref(), &self.registry_candidates)?;
        tools.into_iter().next().ok_or_else(|| {
            ImageError::Archive(
                ArchiveErrorKind::ExternalToolMissing,
                "no external RAR extractor was discovered".to_owned(),
            )
        })
    }

    /// List an archive using the default [`AppConfig`] sorting policy, returning previewable
    /// image documents plus separately-classified nested archive entries.
    pub fn list_archive_docs(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<ArchiveOpenOutcome, ImageError> {
        self.list_archive_docs_with_config(
            archive_path,
            format,
            nested_chain,
            passwords,
            cancel,
            &AppConfig::default(),
        )
    }

    /// List an archive using an explicit [`AppConfig`] (sort order, natural collation mode,
    /// archive grouping policy).
    pub fn list_archive_docs_with_config(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
        config: &AppConfig,
    ) -> Result<ArchiveOpenOutcome, ImageError> {
        let backend = self.backend_snapshot();
        let listing = backend.list_archive(
            archive_path,
            format,
            nested_chain,
            passwords,
            &self.limits,
            cancel,
        )?;
        Ok(self.build_open_outcome(format, listing, config))
    }

    fn build_open_outcome(
        &self,
        format: ArchiveFormat,
        listing: ArchiveListing,
        config: &AppConfig,
    ) -> ArchiveOpenOutcome {
        let mut documents: Vec<DocumentRef> = Vec::new();
        let mut nested_archives: Vec<ArchiveEntryRef> = Vec::new();
        for entry in &listing.entries {
            if entry.archive_format.is_some() {
                nested_archives.push(entry.clone());
                continue;
            }
            if entry.format.is_none() {
                continue;
            }
            // `archive_path` always names the outermost host container, so store its declared
            // format. `listing.format` is the last listed layer (inner); a read request seeded
            // with that would open the outer file with the wrong backend for cross-format
            // nesting such as ZIP -> 7Z.
            documents.push(DocumentRef::ArchiveMember {
                archive_path: listing.archive_path.clone(),
                nested_chain: listing.nested_chain.clone(),
                entry_id: entry.id,
                raw_name: entry.raw_name.clone(),
                display_name: entry.display_name.clone(),
                logical_parent: entry.logical_parent.clone(),
                archive_format: format,
                size_hint: entry.size,
                modified_unix_secs: entry.modified_unix_secs,
                is_encrypted: entry.is_encrypted,
            });
        }

        let mut list = DocumentList::from_documents(documents, None);
        list.sort_documents_with_meta(
            config.sort_order,
            config.natural_sort_mode,
            config.archive_group_mode,
            &PlatformNaturalComparator,
            None,
        );
        let documents = list.docs().to_vec();

        ArchiveOpenOutcome {
            listing,
            documents,
            nested_archives,
        }
    }

    /// Decode an archive image member fully in memory under [`DecodeLimits::DEFAULT`].
    pub fn decode_archive_member(
        &self,
        doc: &DocumentRef,
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<DecodedImage, ImageError> {
        self.decode_member_with_limits(doc, passwords, cancel, DecodeLimits::DEFAULT)
    }

    /// Decode an archive image member as a thumbnail in memory under [`DecodeLimits::THUMBNAIL`].
    pub fn decode_archive_thumbnail(
        &self,
        doc: &DocumentRef,
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<DecodedImage, ImageError> {
        self.decode_member_with_limits(doc, passwords, cancel, DecodeLimits::THUMBNAIL)
    }

    fn decode_member_with_limits(
        &self,
        doc: &DocumentRef,
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
        limits: DecodeLimits,
    ) -> Result<DecodedImage, ImageError> {
        let DocumentRef::ArchiveMember {
            archive_path,
            nested_chain,
            entry_id,
            raw_name,
            archive_format,
            ..
        } = doc
        else {
            return Err(ImageError::Archive(
                ArchiveErrorKind::UnsupportedCompression,
                "document is not an archive member".to_owned(),
            ));
        };
        let request = ArchiveReadRequest {
            archive_path: archive_path.clone(),
            format: *archive_format,
            nested_chain: nested_chain.clone(),
            entry_id: *entry_id,
            raw_name: raw_name.clone(),
            password_chain: passwords.to_vec(),
        };
        let backend = self.backend_snapshot();
        let bytes = backend.read_entry_bytes(&request, &self.limits, cancel)?;
        let declared = doc.format_kind();
        rv_image::decode_bytes_with_limits(&bytes, declared, limits)
    }

    fn backend_snapshot(&self) -> Arc<CompositeArchiveBackend> {
        let slot = self.lock_backend();
        Arc::new(slot.clone_for_service())
    }

    fn lock_backend(&self) -> std::sync::MutexGuard<'_, CompositeArchiveBackend> {
        match self.backend.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

impl ArchiveSessionBackend for ArchiveService {
    fn list_archive(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError> {
        let backend = self.backend_snapshot();
        backend.list_archive(
            archive_path,
            format,
            nested_chain,
            passwords,
            limits,
            cancel,
        )
    }

    fn read_entry_bytes(
        &self,
        req: &ArchiveReadRequest,
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, ImageError> {
        let backend = self.backend_snapshot();
        backend.read_entry_bytes(req, limits, cancel)
    }
}
