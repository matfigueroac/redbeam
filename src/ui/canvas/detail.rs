use super::PendingTile;
use crate::geometry::math::{PageTransform, Point2, Rect2};
use eframe::egui;

const MAX_TILE_SIDE: f64 = 2200.0;
const TARGET_DENSITY: f64 = 0.8;

#[derive(Clone, Copy)]
pub(super) struct TileArea {
    pub(super) visible: Rect2,
    density: f64,
    page_width: f64,
    page_height: f64,
}

impl TileArea {
    pub(super) fn new(
        xf: PageTransform,
        viewport: egui::Vec2,
        pixels_per_point: f64,
    ) -> Option<Self> {
        let density = xf.scale * pixels_per_point;
        if density <= 1.35 {
            return None;
        }
        let x0 = xf.pan_x.max(0.0);
        let y0 = xf.pan_y.max(0.0);
        let x1 = (xf.pan_x + f64::from(viewport.x) / xf.scale).min(xf.page_width_pt);
        let y1 = (xf.pan_y + f64::from(viewport.y) / xf.scale).min(xf.page_height_pt);
        if x1 - x0 <= 2.0 || y1 - y0 <= 2.0 {
            return None;
        }
        Some(Self {
            visible: Rect2::from_min_max(Point2::new(x0, y0), Point2::new(x1, y1)),
            density,
            page_width: xf.page_width_pt,
            page_height: xf.page_height_pt,
        })
    }

    pub(super) fn raster_bounds(self, movement: Point2) -> (Rect2, (u16, u16)) {
        let width = self.visible.width();
        let height = self.visible.height();
        let (left, right) = self.margins(width, movement.x);
        let (top, bottom) = self.margins(height, movement.y);
        let crop = Rect2::from_min_max(
            Point2::new(
                (self.visible.min_x - left).max(0.0),
                (self.visible.min_y - top).max(0.0),
            ),
            Point2::new(
                (self.visible.max_x + right).min(self.page_width),
                (self.visible.max_y + bottom).min(self.page_height),
            ),
        );
        let width = (crop.width() * self.density)
            .round()
            .clamp(64.0, MAX_TILE_SIDE) as u16;
        let height = (crop.height() * self.density)
            .round()
            .clamp(64.0, MAX_TILE_SIDE) as u16;
        (crop, (width, height))
    }

    fn margins(self, extent: f64, movement: f64) -> (f64, f64) {
        let spare = (MAX_TILE_SIDE / self.density - extent).max(0.0);
        if movement.abs() <= 1e-3 {
            let pad = (extent * 0.15).min(spare * 0.5);
            return (pad, pad);
        }
        let budget = spare.min(extent * 0.47);
        let trailing = budget * 0.1;
        let leading = budget - trailing;
        if movement > 0.0 {
            (trailing, leading)
        } else {
            (leading, trailing)
        }
    }

    pub(super) fn covered_by(self, crop: Rect2, density: f64) -> bool {
        let view = self.visible;
        let attainable_density = self
            .density
            .min(MAX_TILE_SIDE / view.width().max(view.height()));
        crop.min_x <= view.min_x + 1.0
            && crop.min_y <= view.min_y + 1.0
            && crop.max_x >= view.max_x - 1.0
            && crop.max_y >= view.max_y - 1.0
            && density >= attainable_density * TARGET_DENSITY
    }

    pub(super) fn covered_by_pending(self, pending: &PendingTile) -> bool {
        self.covered_by(
            pending.crop,
            (f64::from(pending.size.0) / pending.crop.width())
                .min(f64::from(pending.size.1) / pending.crop.height()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(zoom: f64, dpi: f64) -> TileArea {
        TileArea::new(
            PageTransform {
                page_width_pt: 2384.,
                page_height_pt: 1684.,
                viewport_origin_x: 0.,
                viewport_origin_y: 0.,
                scale: zoom,
                pan_x: 230.,
                pan_y: 110.,
            },
            egui::vec2(1280., 760.),
            dpi,
        )
        .unwrap()
    }

    #[test]
    fn reserves_more_detail_in_pan_direction() {
        let area = view(3.0, 1.0);
        let (forward, _) = area.raster_bounds(Point2::new(20., 0.));
        let (backward, _) = area.raster_bounds(Point2::new(-20., 0.));
        assert!(forward.max_x > backward.max_x);
        assert!(backward.min_x < forward.min_x);
        assert!(area.covered_by(forward, 3.0));
        assert!(area.covered_by(backward, 3.0));
    }

    #[test]
    fn accepts_sharper_tiles_and_caps_hidpi_requests() {
        let area = view(4.0, 2.5);
        let (crop, size) = area.raster_bounds(Point2::new(0., 0.));
        assert_eq!(size.0, 2200);
        assert!(size.1 <= 2200);
        assert!(area.covered_by_pending(&PendingTile {
            crop,
            size,
            generation: 1
        }));
        assert!(area.covered_by(crop, 14.0));
        assert!(!area.covered_by(crop, 1.0));
    }
}
