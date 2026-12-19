// SPDX-License-Identifier: GPL-3.0-only
//! 轻量计时埋点：只在 `RV_TIMING` 非空且不为 `0` 时向 stderr 打印，
//! 默认完全静默，不影响正常输出。

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::Window;
use rv_ui::ShellTelemetry;

#[derive(Clone)]
pub struct TimingTrace {
    start: Instant,
    enabled: bool,
    first_frame_scheduled: Rc<Cell<bool>>,
}

impl TimingTrace {
    /// 在 `main` 第一行调用：`t=0` 是进程进入 `main` 的时刻（不含 CRT 初始化）。
    pub fn start() -> Self {
        let trace = Self {
            start: Instant::now(),
            enabled: timing_enabled(),
            first_frame_scheduled: Rc::new(Cell::new(false)),
        };
        trace.mark("main_entry");
        trace
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    pub fn mark(&self, label: &str) {
        if self.enabled {
            eprintln!("[rv-timing] {label} t={:.1}ms", self.elapsed_ms());
        }
    }

    /// 在第一帧包含图片之后登记一次回调：`on_next_frame` 在下一帧请求开始时运行，
    /// 那时上一帧已经 draw + present，所以这是一个“已上屏”的下界标记（略有上偏）。
    pub fn schedule_first_frame(&self, window: &mut Window) {
        if !self.enabled || self.first_frame_scheduled.replace(true) {
            return;
        }
        let start = self.start;
        window.on_next_frame(move |_, _| {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            eprintln!("[rv-timing] first_frame_with_image t={ms:.1}ms");
        });
    }

    pub fn mark_pan(&self, x: f32, y: f32) {
        if self.enabled {
            eprintln!("[rv-pan] offset_x={x:.1} offset_y={y:.1}");
        }
    }

    pub fn mark_zoom(&self, zoom: f32) {
        if self.enabled {
            eprintln!("[rv-zoom] zoom={zoom:.3}");
        }
    }
}

impl ShellTelemetry for TimingTrace {
    fn mark(&self, label: &str) {
        Self::mark(self, label);
    }

    fn mark_decoded(&self, decode_ms: f64, width: u32, height: u32) {
        Self::mark(
            self,
            &format!("image_decoded decode_ms={decode_ms:.1} size={width}x{height}"),
        );
    }

    fn mark_zoom(&self, zoom: f32) {
        Self::mark_zoom(self, zoom);
    }

    fn mark_pan(&self, offset_x: f32, offset_y: f32) {
        Self::mark_pan(self, offset_x, offset_y);
    }

    fn schedule_first_frame(&self, window: &mut Window) {
        Self::schedule_first_frame(self, window);
    }
}

fn timing_enabled() -> bool {
    match std::env::var_os("RV_TIMING") {
        Some(value) => !value.is_empty() && value != "0",
        None => false,
    }
}
