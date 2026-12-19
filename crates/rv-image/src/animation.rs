// SPDX-License-Identifier: GPL-3.0-only
//! Streaming GIF and animated WebP decoder with bounded frame residency.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};

use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::LoopCount;
use image::{AnimationDecoder as _, ImageDecoder as _, Limits};
use rv_core::{AnimatedImageStream, AnimationFrame, AnimationOpener, FormatKind, ImageError};

const MIN_FRAME_DELAY_MS: u32 = 16;

/// Default [`AnimationOpener`] supporting animated GIF and animated WebP streams.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultAnimationOpener;

impl AnimationOpener for DefaultAnimationOpener {
    fn open_animation(
        &self,
        path: &Path,
    ) -> Result<Option<Box<dyn AnimatedImageStream>>, ImageError> {
        open_animation_impl(path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AnimKind {
    Gif,
    Webp,
}

fn open_animation_impl(path: &Path) -> Result<Option<Box<dyn AnimatedImageStream>>, ImageError> {
    let metadata = std::fs::metadata(path)?;
    let declared = FormatKind::from_path(path).ok_or_else(|| {
        ImageError::Unsupported(format!("unsupported file extension: {}", path.display()))
    })?;

    let anim_kind = match declared {
        FormatKind::Gif => AnimKind::Gif,
        FormatKind::Webp => AnimKind::Webp,
        _ => {
            // Confirm file is readable, then report static (non-animated format).
            let _ = File::open(path)?;
            return Ok(None);
        }
    };

    let bytes = crate::read_capped_file(path, metadata.len())?;
    if bytes.is_empty() {
        return Err(ImageError::Decode("empty image data".into()));
    }

    match crate::sniff_format(&bytes) {
        Some(actual) if actual == declared => {}
        Some(actual) => {
            return Err(ImageError::Decode(format!(
                "format mismatch: declared {declared:?} but content is {actual:?}"
            )));
        }
        None => {
            return Err(ImageError::Decode(format!(
                "content does not match declared format {declared:?}"
            )));
        }
    }

    let shared: Arc<[u8]> = Arc::from(bytes);

    if anim_kind == AnimKind::Webp {
        let is_animated = catch_unwind(AssertUnwindSafe(|| {
            let decoder = WebPDecoder::new(Cursor::new(Arc::clone(&shared)))
                .map_err(crate::map_image_error)?;
            let (width, height) = decoder.dimensions();
            crate::check_dimensions(width, height)?;
            crate::check_memory(width, height, decoder.total_bytes())?;
            Ok::<bool, ImageError>(decoder.has_animation())
        }))
        .map_err(|_| {
            ImageError::Decode("decoder panicked while probing WebP animation".into())
        })??;

        if !is_animated {
            return Ok(None);
        }
    }

    let (cmd_tx, cmd_rx) = mpsc::sync_channel::<StreamCmd>(1);
    let (init_tx, init_rx) = mpsc::sync_channel::<Result<InitProbe, ImageError>>(1);
    let (resp_tx, resp_rx) = mpsc::sync_channel::<WorkerResponse>(1);

    let worker_bytes = Arc::clone(&shared);
    let handle = thread::Builder::new()
        .name("rv-anim-stream".into())
        .spawn(move || run_worker(worker_bytes, anim_kind, init_tx, cmd_rx, resp_tx))
        .map_err(ImageError::Io)?;

    let probe = init_rx.recv().map_err(|_| {
        ImageError::Decode("animation decoder worker terminated unexpectedly".into())
    })?;

    match probe {
        Ok(InitProbe::Static) => {
            let _ = handle.join();
            Ok(None)
        }
        Ok(InitProbe::Animated {
            loop_count,
            first,
            second,
        }) => {
            let mut buffered = VecDeque::with_capacity(2);
            buffered.push_back(Ok(first));
            buffered.push_back(Ok(second));
            Ok(Some(Box::new(WorkerAnimationStream {
                loop_count,
                buffered,
                eof: false,
                cmd_tx,
                resp_rx,
                worker: Some(handle),
            })))
        }
        Err(err) => {
            let _ = handle.join();
            Err(err)
        }
    }
}

enum StreamCmd {
    Next,
    Reset,
    Shutdown,
}

enum InitProbe {
    Static,
    Animated {
        loop_count: Option<u32>,
        first: AnimationFrame,
        second: AnimationFrame,
    },
}

enum WorkerResponse {
    Frame(Result<Option<AnimationFrame>, ImageError>),
    Reset(Result<(), ImageError>),
}

struct WorkerAnimationStream {
    loop_count: Option<u32>,
    buffered: VecDeque<Result<AnimationFrame, ImageError>>,
    eof: bool,
    cmd_tx: SyncSender<StreamCmd>,
    resp_rx: Receiver<WorkerResponse>,
    worker: Option<JoinHandle<()>>,
}

impl WorkerAnimationStream {
    fn pull_one_from_worker(&mut self) -> Result<Option<AnimationFrame>, ImageError> {
        if self.eof {
            return Ok(None);
        }
        if self.cmd_tx.send(StreamCmd::Next).is_err() {
            return Err(ImageError::Decode(
                "animation decoder worker is unavailable".into(),
            ));
        }
        match self.resp_rx.recv() {
            Ok(WorkerResponse::Frame(Ok(Some(frame)))) => Ok(Some(frame)),
            Ok(WorkerResponse::Frame(Ok(None))) => {
                self.eof = true;
                Ok(None)
            }
            Ok(WorkerResponse::Frame(Err(err))) => Err(err),
            Ok(WorkerResponse::Reset(_)) | Err(_) => Err(ImageError::Decode(
                "animation decoder worker returned unexpected response".into(),
            )),
        }
    }
}

impl AnimatedImageStream for WorkerAnimationStream {
    fn frame_count_hint(&self) -> Option<usize> {
        None
    }

    fn loop_count(&self) -> Option<u32> {
        self.loop_count
    }

    fn next_frame(&mut self) -> Result<Option<AnimationFrame>, ImageError> {
        if let Some(item) = self.buffered.pop_front() {
            let frame = item?;
            // Keep at most 1 lookahead frame resident alongside the frame returned to caller.
            if self.buffered.is_empty() && !self.eof {
                match self.pull_one_from_worker() {
                    Ok(Some(next)) => self.buffered.push_back(Ok(next)),
                    Ok(None) => {}
                    Err(err) => self.buffered.push_back(Err(err)),
                }
            }
            return Ok(Some(frame));
        }
        self.pull_one_from_worker()
    }

    fn reset(&mut self) -> Result<(), ImageError> {
        self.buffered.clear();
        self.eof = false;
        if self.cmd_tx.send(StreamCmd::Reset).is_err() {
            return Err(ImageError::Decode(
                "animation decoder worker is unavailable".into(),
            ));
        }
        match self.resp_rx.recv() {
            Ok(WorkerResponse::Reset(res)) => res,
            Ok(WorkerResponse::Frame(_)) | Err(_) => Err(ImageError::Decode(
                "animation decoder worker failed during reset".into(),
            )),
        }
    }
}

impl Drop for WorkerAnimationStream {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(StreamCmd::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

struct FrameSource {
    frames: image::Frames<'static>,
    loop_count: Option<u32>,
    next_index: usize,
}

fn open_frame_source(bytes: &Arc<[u8]>, kind: AnimKind) -> Result<FrameSource, ImageError> {
    catch_unwind(AssertUnwindSafe(|| match kind {
        AnimKind::Gif => {
            let mut limits = Limits::default();
            limits.max_image_width = Some(crate::MAX_DIMENSION);
            limits.max_image_height = Some(crate::MAX_DIMENSION);
            limits.max_alloc = Some(crate::MAX_DECODE_ALLOC);

            let mut decoder =
                GifDecoder::new(Cursor::new(Arc::clone(bytes))).map_err(crate::map_image_error)?;
            let (width, height) = decoder.dimensions();
            crate::check_dimensions(width, height)?;
            crate::check_memory(width, height, decoder.total_bytes())?;
            decoder.set_limits(limits).map_err(crate::map_image_error)?;
            let loop_count = map_loop_count(decoder.loop_count());
            let frames = decoder.into_frames();
            Ok(FrameSource {
                frames,
                loop_count,
                next_index: 0,
            })
        }
        AnimKind::Webp => {
            let decoder =
                WebPDecoder::new(Cursor::new(Arc::clone(bytes))).map_err(crate::map_image_error)?;
            let (width, height) = decoder.dimensions();
            crate::check_dimensions(width, height)?;
            crate::check_memory(width, height, decoder.total_bytes())?;
            let loop_count = map_loop_count(decoder.loop_count());
            let frames = decoder.into_frames();
            Ok(FrameSource {
                frames,
                loop_count,
                next_index: 0,
            })
        }
    }))
    .map_err(|_| ImageError::Decode("decoder panicked while opening animation".into()))?
}

fn map_loop_count(count: LoopCount) -> Option<u32> {
    match count {
        LoopCount::Infinite => None,
        LoopCount::Finite(n) => Some(n.get()),
    }
}

fn pull_next_frame(source: &mut FrameSource) -> Result<Option<AnimationFrame>, ImageError> {
    let next = catch_unwind(AssertUnwindSafe(|| source.frames.next())).map_err(|_| {
        ImageError::Decode("decoder panicked while decoding animation frame".into())
    })?;

    let Some(frame_res) = next else {
        return Ok(None);
    };
    let frame = frame_res.map_err(crate::map_image_error)?;
    let (numer, denom) = frame.delay().numer_denom_ms();
    let raw_delay_ms = numer
        .saturating_add(denom / 2)
        .checked_div(denom)
        .unwrap_or(0);
    let delay_ms = raw_delay_ms.max(MIN_FRAME_DELAY_MS);

    let rgba = frame.into_buffer();
    let (width, height) = rgba.dimensions();
    crate::check_dimensions(width, height)?;
    crate::check_memory(
        width,
        height,
        u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4),
    )?;

    let expected_len = usize::try_from(
        u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("animation frame does not fit in memory".into()))?;
    let raw = rgba.into_raw();
    if raw.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "animation frame RGBA length {} does not match expected {expected_len}",
            raw.len()
        )));
    }

    let index = source.next_index;
    source.next_index += 1;
    Ok(Some(AnimationFrame {
        index,
        width,
        height,
        rgba8: Arc::from(raw),
        delay_ms,
    }))
}

fn run_worker(
    bytes: Arc<[u8]>,
    kind: AnimKind,
    init_tx: SyncSender<Result<InitProbe, ImageError>>,
    cmd_rx: Receiver<StreamCmd>,
    resp_tx: SyncSender<WorkerResponse>,
) {
    let mut source = match open_frame_source(&bytes, kind) {
        Ok(src) => src,
        Err(err) => {
            let _ = init_tx.send(Err(err));
            return;
        }
    };

    let first = match pull_next_frame(&mut source) {
        Ok(Some(frame)) => frame,
        Ok(None) => {
            let _ = init_tx.send(Err(ImageError::Decode(
                "animated image contains no frames".into(),
            )));
            return;
        }
        Err(err) => {
            let _ = init_tx.send(Err(err));
            return;
        }
    };

    let second = match pull_next_frame(&mut source) {
        Ok(Some(frame)) => frame,
        Ok(None) => {
            let _ = init_tx.send(Ok(InitProbe::Static));
            return;
        }
        Err(err) => {
            let _ = init_tx.send(Err(err));
            return;
        }
    };

    let loop_count = source.loop_count;
    if init_tx
        .send(Ok(InitProbe::Animated {
            loop_count,
            first,
            second,
        }))
        .is_err()
    {
        return;
    }

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            StreamCmd::Next => {
                let res = pull_next_frame(&mut source);
                if resp_tx.send(WorkerResponse::Frame(res)).is_err() {
                    break;
                }
            }
            StreamCmd::Reset => {
                let res = match open_frame_source(&bytes, kind) {
                    Ok(fresh) => {
                        source = fresh;
                        Ok(())
                    }
                    Err(err) => Err(err),
                };
                if resp_tx.send(WorkerResponse::Reset(res)).is_err() {
                    break;
                }
            }
            StreamCmd::Shutdown => break,
        }
    }
}
