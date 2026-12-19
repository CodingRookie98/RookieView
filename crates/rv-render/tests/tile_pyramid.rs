// SPDX-License-Identifier: GPL-3.0-only

//! Headless L1/L2 tests for tile pyramid planning, dual-page layout splitting,
//! byte-budgeted LRU cache eviction, 4K adaptive filter selection, and optional GPU smoke checks.

use std::sync::Arc;

use rv_core::{ImageTransform, ReadingMode, ResampleFilterKind};
use rv_render::{
    DEFAULT_TILE_BUDGET_BYTES, FlatRgbaTileSource, LruTileCache, OffscreenViewportPresenter,
    PageLayer, RenderBudget, RenderScene, TILE_SIZE, TileKey, TileRect, ViewportPresenter,
    ViewportRect, ViewportRenderSession, WgpuGpuContext, effective_filter, max_mip_level,
    select_mip_level, split_dual_page_rects, visible_tiles,
};

#[test]
fn select_mip_level_tracks_zoom_and_clamps_to_max_level() {
    assert_eq!(select_mip_level(1.0, 5), 0);
    assert_eq!(select_mip_level(2.5, 5), 0);
    assert_eq!(select_mip_level(0.5, 5), 1);
    assert_eq!(select_mip_level(0.25, 5), 2);
    assert_eq!(select_mip_level(0.125, 5), 3);
    assert_eq!(select_mip_level(0.01, 4), 4);
    assert_eq!(select_mip_level(0.0, 4), 0);
    assert_eq!(select_mip_level(-0.5, 4), 0);
    assert_eq!(select_mip_level(f32::NAN, 4), 0);
}

#[test]
fn visible_tiles_culls_536mp_image_to_viewport_under_8192_limit() {
    // 23,170 x 23,170 (~536 MP, > 2 GiB uncompressed) viewed at 1:1 inside a 1920x1080 window.
    let tiles = visible_tiles(
        1,
        23_170,
        23_170,
        0,
        TILE_SIZE,
        (5000.0, 5000.0, 6920.0, 6080.0),
    );
    assert!(!tiles.is_empty());
    assert!(
        tiles.len() <= 20,
        "expected <= 20 visible tiles for 1080p viewport, got {}",
        tiles.len()
    );
    for tile in &tiles {
        assert!(tile.width <= 512 && tile.height <= 512);
        assert!(tile.width <= 8192 && tile.height <= 8192);
    }
    let working_set_bytes: usize = tiles.iter().map(TileRect::byte_len).sum();
    assert!(
        working_set_bytes <= 20 * 1024 * 1024,
        "visible tile working set should be <= 20 MiB, got {working_set_bytes}"
    );

    // Max mip level should shrink 23,170px down within a single 512px tile.
    let max_lvl = max_mip_level(23_170, 23_170, TILE_SIZE);
    assert!(max_lvl >= 5);

    // Empty / out-of-bounds visible rect produces zero tiles.
    assert!(visible_tiles(1, 23_170, 23_170, 0, TILE_SIZE, (0.0, 0.0, 0.0, 0.0)).is_empty());
    assert!(visible_tiles(1, 0, 23_170, 0, TILE_SIZE, (0.0, 0.0, 100.0, 100.0)).is_empty());
}

#[test]
fn split_dual_page_rects_handles_single_ltr_rtl_and_gap() {
    let single = split_dual_page_rects(1920, 1080, 16, ReadingMode::Single);
    assert_eq!(
        single.primary,
        ViewportRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0
        }
    );
    assert_eq!(single.secondary, None);

    let ltr = split_dual_page_rects(
        1920,
        1080,
        16,
        ReadingMode::DualLtr {
            cover_separate: false,
        },
    );
    let ltr_right = ltr.secondary.expect("LTR dual mode must produce two rects");
    assert_eq!(ltr.primary.x, 0.0);
    assert_eq!(ltr.primary.width, 952.0);
    assert_eq!(ltr.primary.height, 1080.0);
    assert_eq!(ltr_right.x, 968.0);
    assert_eq!(ltr_right.width, 952.0);
    assert_eq!(ltr_right.height, 1080.0);
    assert_eq!(ltr_right.x - (ltr.primary.x + ltr.primary.width), 16.0);

    let rtl = split_dual_page_rects(
        1920,
        1080,
        16,
        ReadingMode::DualRtl {
            cover_separate: true,
        },
    );
    let rtl_left = rtl.secondary.expect("RTL dual mode must produce two rects");
    assert_eq!(rtl_left.x, 0.0);
    assert_eq!(rtl_left.width, 952.0);
    assert_eq!(rtl.primary.x, 968.0);
    assert_eq!(rtl.primary.width, 952.0);
    assert_eq!(rtl.primary.x - (rtl_left.x + rtl_left.width), 16.0);

    // Oversized gap clamps gracefully to zero-width slots instead of negative widths.
    let degenerate = split_dual_page_rects(
        100,
        100,
        200,
        ReadingMode::DualLtr {
            cover_separate: false,
        },
    );
    assert_eq!(degenerate.primary.width, 0.0);
    assert_eq!(degenerate.secondary.expect("right slot").width, 0.0);
}

#[test]
fn split_dual_page_rects_centers_single_cover_page_when_no_secondary() {
    use rv_render::tile_cache::split_dual_page_rects_for_pages;

    for mode in [
        ReadingMode::DualLtr {
            cover_separate: true,
        },
        ReadingMode::DualRtl {
            cover_separate: true,
        },
    ] {
        let cover = split_dual_page_rects_for_pages(1920, 1080, 16, mode, false);
        assert_eq!(
            cover.primary,
            ViewportRect {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            }
        );
        assert_eq!(cover.secondary, None);

        let pair = split_dual_page_rects_for_pages(1920, 1080, 16, mode, true);
        assert!(pair.secondary.is_some());
        assert_eq!(pair.primary.width, 952.0);
    }
}

#[test]
fn lru_tile_cache_enforces_hard_byte_budget_and_evicts_by_image_id() {
    assert_eq!(DEFAULT_TILE_BUDGET_BYTES, 256 * 1024 * 1024);

    let budget = 3 * 1024 * 1024; // 3 MiB
    let mut cache = LruTileCache::new(budget);
    for col in 0..10u32 {
        let key = TileKey {
            image_id: 7,
            level: 0,
            col,
            row: 0,
        };
        let _ = cache.insert(key, col, 1024 * 1024);
        assert!(cache.stats().resident_bytes <= budget);
    }
    let stats = cache.stats();
    assert_eq!(stats.resident_tiles, 3);
    assert_eq!(stats.resident_bytes, 3 * 1024 * 1024);
    assert_eq!(stats.evictions, 7);
    assert!(
        cache
            .get(TileKey {
                image_id: 7,
                level: 0,
                col: 0,
                row: 0
            })
            .is_none()
    );

    // Touch col=7 so it becomes most recently used; col=8 should be evicted next instead of col=7.
    assert_eq!(
        cache.get(TileKey {
            image_id: 7,
            level: 0,
            col: 7,
            row: 0
        }),
        Some(&7)
    );
    let _ = cache.insert(
        TileKey {
            image_id: 99,
            level: 0,
            col: 0,
            row: 0,
        },
        990,
        1024 * 1024,
    );
    assert!(
        cache
            .get(TileKey {
                image_id: 7,
                level: 0,
                col: 8,
                row: 0
            })
            .is_none()
    );
    assert_eq!(
        cache.get(TileKey {
            image_id: 7,
            level: 0,
            col: 7,
            row: 0
        }),
        Some(&7)
    );

    // Evicting image_id=7 removes only its tiles and retains image_id=99.
    let evicted_count = cache.evict_image(7);
    assert_eq!(evicted_count, 2);
    assert_eq!(cache.stats().resident_tiles, 1);
    assert_eq!(cache.stats().resident_bytes, 1024 * 1024);
    assert_eq!(
        cache.get(TileKey {
            image_id: 99,
            level: 0,
            col: 0,
            row: 0
        }),
        Some(&990)
    );
}

#[test]
fn effective_filter_degrades_4k_when_interacting_and_keeps_1440p_lanczos3() {
    // 4K (3840x2160 = 8,294,400 px > 4,000,000) degrades to Bilinear during interaction...
    assert_eq!(
        effective_filter(ResampleFilterKind::Lanczos3, 3840, 2160, true),
        ResampleFilterKind::Bilinear
    );
    assert_eq!(
        effective_filter(ResampleFilterKind::Bicubic, 3840, 2160, true),
        ResampleFilterKind::Bilinear
    );
    // ...and refines back to the target filter once settled.
    assert_eq!(
        effective_filter(ResampleFilterKind::Lanczos3, 3840, 2160, false),
        ResampleFilterKind::Lanczos3
    );

    // 1440p (2560x1440 = 3,686,400 px <= 4,000,000) and 1080p keep Lanczos3 even while interacting.
    assert_eq!(
        effective_filter(ResampleFilterKind::Lanczos3, 2560, 1440, true),
        ResampleFilterKind::Lanczos3
    );
    assert_eq!(
        effective_filter(ResampleFilterKind::Lanczos3, 1920, 1080, true),
        ResampleFilterKind::Lanczos3
    );

    // Overflow-safe multiplication for extreme dimensions.
    assert_eq!(
        effective_filter(ResampleFilterKind::Lanczos3, u32::MAX, 2, true),
        ResampleFilterKind::Bilinear
    );
}

const fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn wgpu_gpu_context_is_send_and_sync_at_compile_time() {
    assert_send_sync::<WgpuGpuContext>();
}

#[test]
#[ignore = "requires local GPU"]
fn gpu_smoke_bgra8_channel_ordering_and_dual_page_d4_render() {
    let gpu = Arc::new(WgpuGpuContext::new().expect("initialize local wgpu context"));
    let mut session = ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: TILE_SIZE,
            gpu_cache_bytes: 64 * 1024 * 1024,
        },
    );

    // 1) Pure red RGBA8 [255, 0, 0, 255] must read back as BGRA8 [0, 0, 255, 255] (no R/B swap).
    let red_w = 16u32;
    let red_h = 16u32;
    let red_rgba = [255u8, 0, 0, 255].repeat((red_w * red_h) as usize);
    let red_source = FlatRgbaTileSource {
        width: red_w,
        height: red_h,
        rgba8: red_rgba,
    };
    let red_frame = session
        .render_frame(&RenderScene {
            viewport_width: red_w,
            viewport_height: red_h,
            filter: ResampleFilterKind::Lanczos3,
            is_interacting: false,
            checkerboard: false,
            checkerboard_size_px: 8.0,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            pages: &[PageLayer {
                image_id: 1,
                image_width: red_w,
                image_height: red_h,
                target_rect: ViewportRect {
                    x: 0.0,
                    y: 0.0,
                    width: red_w as f32,
                    height: red_h as f32,
                },
                zoom: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
                transform: ImageTransform::new(),
                source: &red_source,
            }],
        })
        .expect("render red frame");

    assert_eq!(red_frame.width, red_w);
    assert_eq!(red_frame.height, red_h);
    assert_eq!(red_frame.filter_used, ResampleFilterKind::Lanczos3);
    assert_eq!(red_frame.bgra8.len(), (red_w * red_h * 4) as usize);
    let center_idx = ((8 * red_w + 8) * 4) as usize;
    assert_eq!(
        &red_frame.bgra8[center_idx..center_idx + 4],
        &[0, 0, 255, 255],
        "expected BGRA8 red pixel [0, 0, 255, 255]"
    );

    // 2) Dual-page + D4 rotation + transparent checkerboard smoke check.
    let blue_source = FlatRgbaTileSource {
        width: 16,
        height: 16,
        rgba8: [0u8, 0, 255, 255].repeat(16 * 16),
    };
    let dual = split_dual_page_rects(
        64,
        32,
        4,
        ReadingMode::DualLtr {
            cover_separate: false,
        },
    );
    let mut rot = ImageTransform::new();
    rot.rotate_cw();
    let dual_frame = session
        .render_frame(&RenderScene {
            viewport_width: 64,
            viewport_height: 32,
            filter: ResampleFilterKind::Bicubic,
            is_interacting: false,
            checkerboard: true,
            checkerboard_size_px: 4.0,
            clear_color: [0.1, 0.1, 0.1, 1.0],
            pages: &[
                PageLayer {
                    image_id: 1,
                    image_width: 16,
                    image_height: 16,
                    target_rect: dual.primary,
                    zoom: 1.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    transform: rot,
                    source: &red_source,
                },
                PageLayer {
                    image_id: 2,
                    image_width: 16,
                    image_height: 16,
                    target_rect: dual.secondary.expect("right slot"),
                    zoom: 1.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    transform: ImageTransform::new(),
                    source: &blue_source,
                },
            ],
        })
        .expect("render dual-page frame");

    assert_eq!(dual_frame.width, 64);
    assert_eq!(dual_frame.height, 32);
    // Left page center (x=8, y=8) should be red [0, 0, 255, 255].
    let left_idx = ((8 * 64 + 8) * 4) as usize;
    assert_eq!(&dual_frame.bgra8[left_idx..left_idx + 4], &[0, 0, 255, 255]);
    // Right page center (x=42, y=8) should be blue [255, 0, 0, 255].
    let right_idx = ((8 * 64 + 42) * 4) as usize;
    assert_eq!(
        &dual_frame.bgra8[right_idx..right_idx + 4],
        &[255, 0, 0, 255]
    );

    // 3) Transparent checkerboard + multi-tile D4 90° CW rotation + ViewportPresenter seam.
    let mut split_rgba = Vec::with_capacity(16 * 8 * 4);
    for _y in 0..8 {
        for x in 0..16 {
            if x < 8 {
                split_rgba.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                split_rgba.extend_from_slice(&[0, 255, 0, 255]);
            }
        }
    }
    let split_source = FlatRgbaTileSource {
        width: 16,
        height: 8,
        rgba8: split_rgba,
    };
    let transparent_source = FlatRgbaTileSource {
        width: 8,
        height: 8,
        rgba8: vec![0u8; 8 * 8 * 4],
    };

    let tile8_session = ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 8,
            gpu_cache_bytes: 16 * 1024 * 1024,
        },
    );
    let mut presenter = OffscreenViewportPresenter::new(tile8_session);

    let rot_scene = RenderScene {
        viewport_width: 8,
        viewport_height: 16,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: false,
        checkerboard_size_px: 4.0,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        pages: &[PageLayer {
            image_id: 10,
            image_width: 16,
            image_height: 8,
            target_rect: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: 8.0,
                height: 16.0,
            },
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            transform: rot,
            source: &split_source,
        }],
    };
    let rot_frame = presenter
        .render_frame(&rot_scene)
        .expect("render 2-tile rotated");
    presenter
        .present(&rot_frame)
        .expect("present rotated frame");
    assert_eq!(rot_frame.tiles_drawn, 2);
    // Top half (y=2, x=4) was left tile -> red [0, 0, 255, 255].
    let top_idx = ((2 * 8 + 4) * 4) as usize;
    assert_eq!(&rot_frame.bgra8[top_idx..top_idx + 4], &[0, 0, 255, 255]);
    // Bottom half (y=13, x=4) was right tile -> green [0, 255, 0, 255].
    let bot_idx = ((13 * 8 + 4) * 4) as usize;
    assert_eq!(&rot_frame.bgra8[bot_idx..bot_idx + 4], &[0, 255, 0, 255]);

    // Transparent image with checkerboard enabled produces two distinct gray shades at (1,1) vs (5,1).
    let checker_frame = presenter
        .render_frame(&RenderScene {
            viewport_width: 8,
            viewport_height: 8,
            filter: ResampleFilterKind::Bilinear,
            is_interacting: false,
            checkerboard: true,
            checkerboard_size_px: 4.0,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            pages: &[PageLayer {
                image_id: 11,
                image_width: 8,
                image_height: 8,
                target_rect: ViewportRect {
                    x: 0.0,
                    y: 0.0,
                    width: 8.0,
                    height: 8.0,
                },
                zoom: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
                transform: ImageTransform::new(),
                source: &transparent_source,
            }],
        })
        .expect("render checkerboard");
    let cell0_idx = (8 + 1) * 4;
    let cell1_idx = (8 + 5) * 4;
    let cell0 = &checker_frame.bgra8[cell0_idx..cell0_idx + 4];
    let cell1 = &checker_frame.bgra8[cell1_idx..cell1_idx + 4];
    assert_ne!(cell0, cell1, "checkerboard cells must alternate shades");

    // 4) Flip-first + rotate-CW composition across all 8 D4 states on a 2-tile 16x8 image.
    // Source quadrants (16x8, two 8x8 tiles):
    //   top-left (x<8, y<4) = Red     [255, 0, 0, 255] -> BGRA [0, 0, 255, 255]
    //   top-right(x>=8,y<4) = Green   [0, 255, 0, 255] -> BGRA [0, 255, 0, 255]
    //   bot-left (x<8, y>=4)= Blue    [0, 0, 255, 255] -> BGRA [255, 0, 0, 255]
    //   bot-right(x>=8,y>=4)= Yellow  [255,255,0, 255] -> BGRA [0, 255, 255, 255]
    let mut quad_rgba = Vec::with_capacity(16 * 8 * 4);
    for y in 0..8 {
        for x in 0..16 {
            let px = match (x < 8, y < 4) {
                (true, true) => [255, 0, 0, 255],
                (false, true) => [0, 255, 0, 255],
                (true, false) => [0, 0, 255, 255],
                (false, false) => [255, 255, 0, 255],
            };
            quad_rgba.extend_from_slice(&px);
        }
    }
    let quad_source = FlatRgbaTileSource {
        width: 16,
        height: 8,
        rgba8: quad_rgba,
    };

    let expected_quad_bgra = |sx_gt_half: bool, sy_gt_half: bool| -> [u8; 4] {
        match (sx_gt_half, sy_gt_half) {
            (false, false) => [0, 0, 255, 255], // Red
            (true, false) => [0, 255, 0, 255],  // Green
            (false, true) => [255, 0, 0, 255],  // Blue
            (true, true) => [0, 255, 255, 255], // Yellow
        }
    };

    for rot_steps in 0..4 {
        for fh in [false, true] {
            for fv in [false, true] {
                let mut transform = ImageTransform::new();
                if fh {
                    transform.flip_horizontal();
                }
                if fv {
                    transform.flip_vertical();
                }
                for _ in 0..rot_steps {
                    transform.rotate_cw();
                }
                let (vw, vh) = transform.size_after(16, 8);
                let frame = presenter
                    .render_frame(&RenderScene {
                        viewport_width: vw,
                        viewport_height: vh,
                        filter: ResampleFilterKind::Bilinear,
                        is_interacting: false,
                        checkerboard: false,
                        checkerboard_size_px: 4.0,
                        clear_color: [0.0, 0.0, 0.0, 1.0],
                        pages: &[PageLayer {
                            image_id: 12,
                            image_width: 16,
                            image_height: 8,
                            target_rect: ViewportRect {
                                x: 0.0,
                                y: 0.0,
                                width: vw as f32,
                                height: vh as f32,
                            },
                            zoom: 1.0,
                            offset_x: 0.0,
                            offset_y: 0.0,
                            transform,
                            source: &quad_source,
                        }],
                    })
                    .expect("render D4 multi-tile frame");

                for (sx_hi, sy_hi) in [(false, false), (true, false), (false, true), (true, true)] {
                    let sx = if sx_hi { 0.75_f32 } else { 0.25_f32 };
                    let sy = if sy_hi { 0.75_f32 } else { 0.25_f32 };
                    let fx = if fh { 1.0 - sx } else { sx };
                    let fy = if fv { 1.0 - sy } else { sy };
                    let (dx, dy) = match rot_steps {
                        1 => (1.0 - fy, fx),
                        2 => (1.0 - fx, 1.0 - fy),
                        3 => (fy, 1.0 - fx),
                        _ => (fx, fy),
                    };
                    let px_x = ((dx * vw as f32).floor() as usize).min(vw as usize - 1);
                    let px_y = ((dy * vh as f32).floor() as usize).min(vh as usize - 1);
                    let idx = (px_y * vw as usize + px_x) * 4;
                    assert_eq!(
                        &frame.bgra8[idx..idx + 4],
                        &expected_quad_bgra(sx_hi, sy_hi),
                        "GPU D4 mismatch for rot={} fh={fh} fv={fv} src=({sx},{sy}) dst=({px_x},{px_y})",
                        transform.rotation()
                    );
                }
            }
        }
    }

    // 5) Two concurrent ViewportRenderSessions sharing one Arc<WgpuGpuContext> render independently.
    let gpu_a = Arc::clone(&gpu);
    let gpu_b = Arc::clone(&gpu);
    let h1 = std::thread::spawn(move || {
        let mut s = ViewportRenderSession::with_default_budget(gpu_a);
        let src = FlatRgbaTileSource {
            width: 16,
            height: 16,
            rgba8: [255u8, 0, 0, 255].repeat(16 * 16),
        };
        let f = s
            .render_frame(&RenderScene {
                viewport_width: 16,
                viewport_height: 16,
                filter: ResampleFilterKind::Bilinear,
                is_interacting: false,
                checkerboard: false,
                checkerboard_size_px: 8.0,
                clear_color: [0.0, 0.0, 0.0, 1.0],
                pages: &[PageLayer {
                    image_id: 1,
                    image_width: 16,
                    image_height: 16,
                    target_rect: ViewportRect {
                        x: 0.0,
                        y: 0.0,
                        width: 16.0,
                        height: 16.0,
                    },
                    zoom: 1.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    transform: ImageTransform::new(),
                    source: &src,
                }],
            })
            .expect("session A");
        (f, s.cache_stats())
    });
    let h2 = std::thread::spawn(move || {
        let mut s = ViewportRenderSession::with_default_budget(gpu_b);
        let src = FlatRgbaTileSource {
            width: 32,
            height: 16,
            rgba8: [0u8, 0, 255, 255].repeat(32 * 16),
        };
        let f = s
            .render_frame(&RenderScene {
                viewport_width: 32,
                viewport_height: 16,
                filter: ResampleFilterKind::Lanczos3,
                is_interacting: false,
                checkerboard: false,
                checkerboard_size_px: 8.0,
                clear_color: [0.0, 0.0, 0.0, 1.0],
                pages: &[PageLayer {
                    image_id: 2,
                    image_width: 32,
                    image_height: 16,
                    target_rect: ViewportRect {
                        x: 0.0,
                        y: 0.0,
                        width: 32.0,
                        height: 16.0,
                    },
                    zoom: 1.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    transform: ImageTransform::new(),
                    source: &src,
                }],
            })
            .expect("session B");
        (f, s.cache_stats())
    });

    let (fa, sa) = h1.join().expect("thread A join");
    let (fb, sb) = h2.join().expect("thread B join");
    assert_eq!((fa.width, fa.height), (16, 16));
    assert_eq!((fb.width, fb.height), (32, 16));
    assert_eq!(&fa.bgra8[0..4], &[0, 0, 255, 255]);
    assert_eq!(&fb.bgra8[0..4], &[255, 0, 0, 255]);
    // Single cache lookup per visible tile => 1 miss, 0 hits on first frame.
    assert_eq!((sa.misses, sa.hits, sa.resident_tiles), (1, 0, 1));
    assert_eq!((sb.misses, sb.hits, sb.resident_tiles), (1, 0, 1));
}
