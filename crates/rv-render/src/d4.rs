// SPDX-License-Identifier: GPL-3.0-only

//! Internal D4 orientation UV mapping, shader parameter encoding, and lightweight `block_on` helper.

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread;

use rv_core::{ImageTransform, ResampleFilterKind};

pub(crate) const fn encode_filter(filter: ResampleFilterKind) -> u32 {
    match filter {
        ResampleFilterKind::Bilinear => 0,
        ResampleFilterKind::Bicubic => 1,
        ResampleFilterKind::Lanczos3 => 2,
    }
}

pub(crate) fn encode_d4(transform: ImageTransform) -> u32 {
    let rot_steps = u32::from(transform.rotation() / 90) & 3;
    let fh = u32::from(transform.is_flip_horizontal()) << 2;
    let fv = u32::from(transform.is_flip_vertical()) << 3;
    rot_steps | fh | fv
}

pub(crate) fn d4_disp_to_src(dx: f32, dy: f32, transform: ImageTransform) -> (f32, f32) {
    let (fx, fy) = match (transform.rotation() / 90) & 3 {
        1 => (dy, 1.0 - dx),
        2 => (1.0 - dx, 1.0 - dy),
        3 => (1.0 - dy, dx),
        _ => (dx, dy),
    };
    let sx = if transform.is_flip_horizontal() {
        1.0 - fx
    } else {
        fx
    };
    let sy = if transform.is_flip_vertical() {
        1.0 - fy
    } else {
        fy
    };
    (sx, sy)
}

pub(crate) fn d4_src_to_disp(sx: f32, sy: f32, transform: ImageTransform) -> (f32, f32) {
    let fx = if transform.is_flip_horizontal() {
        1.0 - sx
    } else {
        sx
    };
    let fy = if transform.is_flip_vertical() {
        1.0 - sy
    } else {
        sy
    };
    match (transform.rotation() / 90) & 3 {
        1 => (1.0 - fy, fx),
        2 => (1.0 - fx, 1.0 - fy),
        3 => (fy, 1.0 - fx),
        _ => (fx, fy),
    }
}

struct ThreadWaker(thread::Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => thread::park(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact normalized equivalent of `rv_image::transform_rgba8`:
    /// flip first in source coordinates, then apply clockwise rotation.
    fn reference_flip_then_rotate_cw(sx: f32, sy: f32, transform: ImageTransform) -> (f32, f32) {
        let fx = if transform.is_flip_horizontal() {
            1.0 - sx
        } else {
            sx
        };
        let fy = if transform.is_flip_vertical() {
            1.0 - sy
        } else {
            sy
        };
        match transform.rotation() {
            90 => (1.0 - fy, fx),
            180 => (1.0 - fx, 1.0 - fy),
            270 => (fy, 1.0 - fx),
            _ => (fx, fy),
        }
    }

    #[test]
    fn d4_forward_and_inverse_match_flip_then_rotate_cw_for_all_eight_states() {
        let sample_points = [(0.15_f32, 0.25_f32), (0.8, 0.1), (0.3, 0.9)];
        for rot in 0..4 {
            for fh in [false, true] {
                for fv in [false, true] {
                    let mut transform = ImageTransform::new();
                    for _ in 0..rot {
                        transform.rotate_cw();
                    }
                    if fh {
                        transform.flip_horizontal();
                    }
                    if fv {
                        transform.flip_vertical();
                    }
                    for &(sx, sy) in &sample_points {
                        let (exp_dx, exp_dy) = reference_flip_then_rotate_cw(sx, sy, transform);
                        let (dx, dy) = d4_src_to_disp(sx, sy, transform);
                        assert!(
                            (dx - exp_dx).abs() < 1e-5 && (dy - exp_dy).abs() < 1e-5,
                            "forward mismatch for rot={} fh={fh} fv={fv} at ({sx},{sy}): got ({dx},{dy}), expected ({exp_dx},{exp_dy})",
                            transform.rotation()
                        );
                        let (inv_sx, inv_sy) = d4_disp_to_src(dx, dy, transform);
                        assert!(
                            (inv_sx - sx).abs() < 1e-5 && (inv_sy - sy).abs() < 1e-5,
                            "inverse mismatch for rot={} fh={fh} fv={fv}: got ({inv_sx},{inv_sy}), expected ({sx},{sy})",
                            transform.rotation()
                        );
                    }
                }
            }
        }
    }
}
