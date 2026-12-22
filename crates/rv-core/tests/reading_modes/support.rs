// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_core::{DecodedImage, DocumentList, FormatKind};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

pub(super) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(super) fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_nanos(),
            Err(err) => panic!("system clock should be after Unix epoch: {err}"),
        };
        let path = std::env::temp_dir().join(format!(
            "rookieview-rv-core-v103-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        if let Err(err) = fs::create_dir_all(&path) {
            panic!("create temp dir: {err}");
        }
        Self { path }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) fn make_image(width: u32, height: u32) -> Arc<DecodedImage> {
    let pixel_count = (width as usize) * (height as usize) * 4;
    Arc::new(DecodedImage {
        width,
        height,
        rgba8: vec![0; pixel_count],
        format: FormatKind::Png,
    })
}

pub(super) fn make_list(names: &[&str], current: Option<usize>) -> DocumentList {
    let paths = names.iter().map(PathBuf::from).collect();
    DocumentList::from_paths(paths, current)
}
