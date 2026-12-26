// SPDX-License-Identifier: GPL-3.0-only
//! Unit tests for `shell_effects`, moved out to keep the production file concise.

use super::*;
use crate::presenter::SurfaceRenderEffects;
use rv_core::ports::AnimatedImageStream;
use rv_core::{AnimationFrame, DocumentList, ImageTransform, ReadingMode, ResampleFilterKind};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "rookieview-rv-ui-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct MockAnimStream {
    cursor: usize,
    frames: Vec<AnimationFrame>,
}

impl AnimatedImageStream for MockAnimStream {
    fn frame_count_hint(&self) -> Option<usize> {
        None
    }

    fn loop_count(&self) -> Option<u32> {
        Some(0)
    }

    fn next_frame(&mut self) -> Result<Option<AnimationFrame>, ImageError> {
        if self.cursor >= self.frames.len() {
            return Ok(None);
        }
        let frame = self.frames[self.cursor].clone();
        self.cursor += 1;
        Ok(Some(frame))
    }

    fn reset(&mut self) -> Result<(), ImageError> {
        self.cursor = 0;
        Ok(())
    }
}

#[test]
fn active_animation_streams_and_loops_even_when_frame_count_hint_is_none() {
    let f0 = AnimationFrame {
        index: 0,
        width: 1,
        height: 1,
        rgba8: Arc::from([10, 0, 0, 255]),
        delay_ms: 40,
    };
    let f1 = AnimationFrame {
        index: 1,
        width: 1,
        height: 1,
        rgba8: Arc::from([20, 0, 0, 255]),
        delay_ms: 80,
    };
    let mut stream = Box::new(MockAnimStream {
        cursor: 0,
        frames: vec![f0, f1],
    });
    assert_eq!(stream.frame_count_hint(), None);
    let first = stream
        .next_frame()
        .expect("first frame")
        .expect("frame 0 present");
    let mut anim = ActiveAnimation::new(LoadId::new(1), stream, FormatKind::Gif, first);
    assert_eq!(anim.frame_seq, 1);
    assert_eq!(
        anim.current_frame
            .as_ref()
            .and_then(|frame| frame.as_rgba8())
            .map(|pixels| pixels[0]),
        Some(10)
    );

    assert_eq!(anim.advance_next(), Some(80));
    assert_eq!(anim.frame_seq, 2);
    assert_eq!(
        anim.current_frame
            .as_ref()
            .and_then(|frame| frame.as_rgba8())
            .map(|pixels| pixels[0]),
        Some(20)
    );

    // EOF loops back via reset() to frame 0
    assert_eq!(anim.advance_next(), Some(40));
    assert_eq!(anim.frame_seq, 3);
    assert_eq!(
        anim.current_frame
            .as_ref()
            .and_then(|frame| frame.as_rgba8())
            .map(|pixels| pixels[0]),
        Some(10)
    );

    // Reset restores frame 0
    assert_eq!(anim.reset_to_first(), Some(40));
    assert_eq!(anim.frame_seq, 4);
    assert_eq!(
        anim.current_frame
            .as_ref()
            .and_then(|frame| frame.as_rgba8())
            .map(|pixels| pixels[0]),
        Some(10)
    );

    // Seek directly to frame 1 (e.g. AnimPrevFrame / AnimLastFrame)
    assert_eq!(anim.seek_to_frame(1), Some(80));
    assert_eq!(anim.frame_seq, 5);
    assert_eq!(
        anim.current_frame
            .as_ref()
            .and_then(|frame| frame.as_rgba8())
            .map(|pixels| pixels[0]),
        Some(20)
    );
}

#[test]
fn decode_slot_for_id_distinguishes_primary_and_secondary_in_dual_page_mode() {
    let dir = TempDir::new("dual-slot");
    let p1 = dir.path().join("1.png");
    let p2 = dir.path().join("2.png");
    fs::write(&p1, b"1").expect("write p1");
    fs::write(&p2, b"2").expect("write p2");

    let list = DocumentList::from_paths(vec![p1, p2], Some(0));
    let (mut session, _) = ViewerSession::from_document_list(list);
    let effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualLtr {
        cover_separate: false,
    }));
    let decode_ids: Vec<LoadId> = effects
        .into_iter()
        .filter_map(|e| match e {
            Effect::Decode { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(decode_ids.len(), 2);
    assert_eq!(
        decode_slot_for_id(&session, decode_ids[0]),
        DecodeTargetSlot::Primary
    );
    assert_eq!(
        decode_slot_for_id(&session, decode_ids[1]),
        DecodeTargetSlot::Secondary
    );
}

#[test]
fn surface_render_key_invalidates_on_anim_frame_seq_and_preserves_static_equality() {
    let base = SurfaceRenderKey::new(
        LoadId::new(1),
        None,
        1,
        ImageTransform::new(),
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        1200,
        800,
        ResampleFilterKind::Lanczos3,
        false,
        false,
        0x202020,
        true,
        SurfaceRenderEffects::default(),
    );
    let same = SurfaceRenderKey::new(
        LoadId::new(1),
        None,
        1,
        ImageTransform::new(),
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        1200,
        800,
        ResampleFilterKind::Lanczos3,
        false,
        false,
        0x202020,
        true,
        SurfaceRenderEffects::default(),
    );
    let next_anim = SurfaceRenderKey::new(
        LoadId::new(1),
        None,
        2,
        ImageTransform::new(),
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        1200,
        800,
        ResampleFilterKind::Lanczos3,
        false,
        false,
        0x202020,
        true,
        SurfaceRenderEffects::default(),
    );
    let light_theme = SurfaceRenderKey::new(
        LoadId::new(1),
        None,
        1,
        ImageTransform::new(),
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        1200,
        800,
        ResampleFilterKind::Lanczos3,
        false,
        false,
        0xf3f4f6,
        true,
        SurfaceRenderEffects::default(),
    );
    assert_eq!(base, same);
    assert_ne!(base, next_anim);
    assert_ne!(base, light_theme);
}

#[test]
fn surface_render_key_tracks_theme_palette_canvas_and_ignores_unrelated_os_flip() {
    use crate::theme::{ThemePalette, rgb_u32_to_rgba_f32};
    use rv_core::ThemePreference;

    let key_for = |palette: &ThemePalette| {
        SurfaceRenderKey::new(
            LoadId::new(1),
            None,
            1,
            ImageTransform::new(),
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            1200,
            800,
            ResampleFilterKind::Lanczos3,
            false,
            false,
            palette.canvas_bg,
            true,
            SurfaceRenderEffects::default(),
        )
    };

    let dark = ThemePalette::from_preference(ThemePreference::Dark, false);
    let light = ThemePalette::from_preference(ThemePreference::Light, false);
    assert_ne!(dark.canvas_bg, light.canvas_bg);
    assert_ne!(key_for(&dark), key_for(&light));
    assert_ne!(
        rgb_u32_to_rgba_f32(dark.canvas_bg),
        rgb_u32_to_rgba_f32(light.canvas_bg)
    );

    let system_dark = ThemePalette::from_preference(ThemePreference::System, true);
    let system_light = ThemePalette::from_preference(ThemePreference::System, false);
    assert_ne!(system_dark.canvas_bg, system_light.canvas_bg);
    assert_ne!(key_for(&system_dark), key_for(&system_light));
    assert_ne!(
        rgb_u32_to_rgba_f32(system_dark.canvas_bg),
        rgb_u32_to_rgba_f32(system_light.canvas_bg)
    );

    let dark_os_light = ThemePalette::from_preference(ThemePreference::Dark, false);
    let dark_os_dark = ThemePalette::from_preference(ThemePreference::Dark, true);
    assert_eq!(dark_os_light.canvas_bg, dark_os_dark.canvas_bg);
    assert_eq!(key_for(&dark_os_light), key_for(&dark_os_dark));
    assert_eq!(
        rgb_u32_to_rgba_f32(dark_os_light.canvas_bg),
        rgb_u32_to_rgba_f32(dark_os_dark.canvas_bg)
    );
}

#[test]
fn surface_render_key_invalidates_on_effects_and_preserves_identical_effects() {
    use rv_core::{ColorEffect, ImageAdjustments, ImageFilterKind, ToneMapOperator};

    let key = |effects: SurfaceRenderEffects| {
        SurfaceRenderKey::new(
            LoadId::new(1),
            None,
            1,
            ImageTransform::new(),
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            1200,
            800,
            ResampleFilterKind::Lanczos3,
            false,
            false,
            0x202020,
            true,
            effects,
        )
    };
    let base = key(SurfaceRenderEffects::default());
    assert_eq!(base, key(SurfaceRenderEffects::default()));
    assert_ne!(
        base,
        key(SurfaceRenderEffects {
            image_filter: ImageFilterKind::Soften,
            ..SurfaceRenderEffects::default()
        })
    );
    assert_ne!(
        base,
        key(SurfaceRenderEffects {
            tone_map_operator: ToneMapOperator::Reinhard,
            ..SurfaceRenderEffects::default()
        })
    );
    assert_ne!(
        base,
        key(SurfaceRenderEffects {
            adjustments: ImageAdjustments {
                invert: true,
                ..ImageAdjustments::default()
            },
            ..SurfaceRenderEffects::default()
        })
    );
    assert_ne!(
        base,
        key(SurfaceRenderEffects {
            adjustments: ImageAdjustments {
                color_effect: ColorEffect::Sepia,
                brightness: 12.0,
                contrast: -8.0,
                saturation: 4.0,
                gamma: 1.2,
                exposure_ev: 0.5,
                ..ImageAdjustments::default()
            },
            ..SurfaceRenderEffects::default()
        })
    );
}
