// SPDX-License-Identifier: GPL-3.0-only
//! Composite archive backend: pure-Rust built-ins plus the optional external RAR pipeline.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rv_core::document_ref::{ArchiveEntryId, ArchiveFormat, ArchiveLimits, ArchivePassword};
use rv_core::{ArchiveListing, ArchiveReadRequest, ArchiveSessionBackend, ImageError};

use crate::builtin::BuiltinArchiveBackend;
use crate::common::archive_err;
use crate::external_rar::{ExternalChildGuard, ExternalRarBackend};
use crate::rar_discovery::{ExternalToolInfo, discover_external_tools};

pub struct CompositeArchiveBackend {
    builtin: BuiltinArchiveBackend,
    external: Option<ExternalRarBackend>,
    explicit_tool_path: Option<PathBuf>,
    registry_candidates: Vec<PathBuf>,
    guard: Option<Arc<dyn ExternalChildGuard>>,
}

impl std::fmt::Debug for CompositeArchiveBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompositeArchiveBackend")
            .field("external", &self.external)
            .field("explicit_tool_path", &self.explicit_tool_path)
            .field("registry_candidates", &self.registry_candidates.len())
            .field("guard", &self.guard.is_some())
            .finish()
    }
}

impl Default for CompositeArchiveBackend {
    fn default() -> Self {
        Self {
            builtin: BuiltinArchiveBackend::new(),
            external: None,
            explicit_tool_path: None,
            registry_candidates: Vec::new(),
            guard: None,
        }
    }
}

impl CompositeArchiveBackend {
    /// Construct a backend with lazy external-tool discovery on the first RAR request.
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct a backend that validates and uses **only** the explicit tool path.
    ///
    /// Failure to validate is surfaced on the first RAR request; no silent fallback to other
    /// candidates occurs.
    pub fn with_external_tool_path(path: PathBuf) -> Self {
        Self {
            explicit_tool_path: Some(path),
            ..Self::default()
        }
    }

    /// Inject registry-derived candidate paths (from `rv-app`'s Windows-native probing) that
    /// are consulted before standard install locations. No effect when an explicit path is set.
    pub fn with_registry_candidates(mut self, candidates: Vec<PathBuf>) -> Self {
        self.registry_candidates = candidates;
        self
    }

    /// Attach an OS-level child guard hook (for example a Windows Job Object).
    pub fn with_guard(mut self, guard: Arc<dyn ExternalChildGuard>) -> Self {
        self.guard = Some(guard);
        self
    }

    /// Bind an already validated tool descriptor (for tests and `rv-app` injection).
    pub fn with_tool_override(mut self, tool: ExternalToolInfo) -> Self {
        self.external = Some(ExternalRarBackend::with_tool(tool));
        self
    }

    /// The explicit external tool path configured on this backend, if any.
    pub fn explicit_tool_path(&self) -> Option<&Path> {
        self.explicit_tool_path.as_deref()
    }

    /// Registry-derived candidate tool paths configured on this backend.
    pub fn registry_candidates(&self) -> &[PathBuf] {
        &self.registry_candidates
    }

    /// Build an independent backend sharing the same discovery configuration and guard.
    pub fn clone_for_service(&self) -> Self {
        Self {
            builtin: BuiltinArchiveBackend::new(),
            external: self.external.clone(),
            explicit_tool_path: self.explicit_tool_path.clone(),
            registry_candidates: self.registry_candidates.clone(),
            guard: self.guard.clone(),
        }
    }

    fn external_rar(&self) -> Result<ExternalRarBackend, ImageError> {
        if let Some(backend) = &self.external {
            let backend = backend.clone();
            return Ok(match &self.guard {
                Some(guard) => backend.with_guard(guard.clone()),
                None => backend,
            });
        }
        let tool = discover_external_tools(
            self.explicit_tool_path.as_deref(),
            &self.registry_candidates,
        )?
        .into_iter()
        .next()
        .ok_or_else(|| {
            archive_err(
                rv_core::document_ref::ArchiveErrorKind::ExternalToolMissing,
                "no external RAR extractor was discovered",
            )
        })?;
        let backend = ExternalRarBackend::with_tool(tool);
        Ok(match &self.guard {
            Some(guard) => backend.with_guard(guard.clone()),
            None => backend,
        })
    }
}

impl ArchiveSessionBackend for CompositeArchiveBackend {
    fn list_archive(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError> {
        match format {
            ArchiveFormat::Rar => {
                let backend = self.external_rar()?;
                backend.list_archive(
                    archive_path,
                    format,
                    nested_chain,
                    passwords,
                    limits,
                    cancel,
                )
            }
            _ => self.builtin.list_archive(
                archive_path,
                format,
                nested_chain,
                passwords,
                limits,
                cancel,
            ),
        }
    }

    fn read_entry_bytes(
        &self,
        req: &ArchiveReadRequest,
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, ImageError> {
        match req.format {
            ArchiveFormat::Rar => self.external_rar()?.read_entry_bytes(req, limits, cancel),
            _ => self.builtin.read_entry_bytes(req, limits, cancel),
        }
    }
}
