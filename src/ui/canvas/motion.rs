use super::{CameraState, CanvasState, Point2, egui};

// Use one easing curve for the canvas. egui already smooths scroll deltas
// for lists, so feeding those into a second animation adds a long tail.
pub(super) fn wheel_points(ui: &egui::Ui) -> f64 {
    let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
    ui.input(|i| {
        i.events
            .iter()
            .filter_map(|event| {
                let egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    phase: egui::TouchPhase::Move,
                    ..
                } = event
                else {
                    return None;
                };
                if modifiers.shift || modifiers.command || modifiers.ctrl {
                    return None;
                }
                let points = match unit {
                    egui::MouseWheelUnit::Point => delta.y,
                    egui::MouseWheelUnit::Line => delta.y * line,
                    egui::MouseWheelUnit::Page => delta.y * i.viewport_rect().height(),
                };
                Some(f64::from(points))
            })
            .sum()
    })
}

#[derive(Debug, Clone, Copy)]
pub struct CameraAnim {
    pub(super) is_secondary: bool,
    page: usize,
    pub(super) target_zoom: f64,
    pub(super) target_pan: Point2,
    remaining: f64,
    wheel: bool,
}

impl CameraAnim {
    pub(super) fn ready_for_detail(self) -> bool {
        !self.wheel || self.remaining <= 0.105
    }

    // Interpolate translation in screen coordinates together with scale.
    // A point shared by the start and end views stays fixed at every frame.
    fn advance(&mut self, cam: &mut CameraState, dt: f64) -> bool {
        if cam.fit_page || cam.page_index != self.page {
            return true;
        }
        if dt >= self.remaining {
            cam.zoom = self.target_zoom;
            cam.pan = self.target_pan;
            return true;
        }
        let t = 1.0 - (1.0 - dt / self.remaining).powi(3);
        self.remaining -= dt;
        let zoom = cam.zoom + (self.target_zoom - cam.zoom) * t;
        cam.pan = cam.pan.lerp(self.target_pan, t * self.target_zoom / zoom);
        cam.zoom = zoom;
        false
    }
}

impl CanvasState {
    pub(crate) fn glide_to(
        &mut self,
        is_secondary: bool,
        cam: &mut CameraState,
        target_zoom: f64,
        target_pan: Point2,
    ) {
        cam.fit_page = false;
        self.smooth_zoom = Some(CameraAnim {
            is_secondary,
            page: cam.page_index,
            target_zoom,
            target_pan,
            remaining: 0.20,
            wheel: false,
        });
    }

    pub(crate) fn zoom_at(
        &mut self,
        is_secondary: bool,
        cam: &mut CameraState,
        offset: Point2,
        factor: f64,
        wheel: bool,
    ) {
        let base = self
            .smooth_zoom
            .filter(|a| a.is_secondary == is_secondary && a.page == cam.page_index && !cam.fit_page)
            .map_or(cam.zoom, |a| a.target_zoom);
        let zoom = (base * factor).clamp(0.05, 16.0);
        let pan = cam.pan + offset * (cam.zoom.recip() - zoom.recip());
        self.glide_to(is_secondary, cam, zoom, pan);
        if let Some(anim) = &mut self.smooth_zoom {
            anim.wheel = wheel;
            anim.remaining = 0.15;
        }
    }

    pub(super) fn advance_zoom(
        &mut self,
        is_secondary: bool,
        cam: &mut CameraState,
        ctx: &egui::Context,
    ) {
        if let Some(anim) = &mut self.smooth_zoom
            && anim.is_secondary == is_secondary
        {
            let dt = f64::from(ctx.input(|i| i.stable_dt).clamp(0.001, 0.05));
            if anim.advance(cam, dt) {
                self.smooth_zoom = None;
            }
            // The status bar is drawn before the canvas, including the last step.
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_keeps_anchor_and_finishes_at_different_refresh_rates() {
        for hz in [30, 60, 144] {
            let mut canvas = CanvasState::default();
            let mut cam = CameraState::default();
            let offset = Point2::new(670., 215.);
            let anchor = cam.pan + offset * cam.zoom.recip();
            canvas.zoom_at(false, &mut cam, offset, 2., true);
            let mut anim = canvas.smooth_zoom.unwrap();
            assert!(!anim.ready_for_detail());
            for frame in 1..=hz {
                let done = anim.advance(&mut cam, 1. / f64::from(hz));
                assert!((cam.pan + offset * cam.zoom.recip()).dist(anchor) < 1e-8);
                assert!(cam.zoom <= 1.5);
                if done {
                    assert!(f64::from(frame) / f64::from(hz) <= 0.15 + 1. / f64::from(hz));
                    break;
                }
            }
            assert_eq!(cam.zoom, 1.5);
        }
    }

    #[test]
    fn rapid_steps_accumulate_and_page_changes_cancel_motion() {
        let mut canvas = CanvasState::default();
        let mut cam = CameraState::default();
        let center = Point2::new(400., 300.);
        canvas.zoom_at(false, &mut cam, center, 1.25, false);
        canvas
            .smooth_zoom
            .as_mut()
            .unwrap()
            .advance(&mut cam, 0.016);
        canvas.zoom_at(false, &mut cam, center, 1.25, false);
        let mut anim = canvas.smooth_zoom.unwrap();
        assert_eq!(anim.target_zoom, 0.75 * 1.25 * 1.25);
        cam.page_index += 1;
        let before = (cam.zoom, cam.pan);
        assert!(anim.advance(&mut cam, 0.3));
        assert_eq!(before, (cam.zoom, cam.pan));
    }
}
