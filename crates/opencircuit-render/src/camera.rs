use glam::{Mat4, Vec3};
use opencircuit_core::CameraState;

/// Interactive Blender-style orbital CAD camera with raycast picking.
#[derive(Debug, Clone, Copy)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_deg: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self::from_state(CameraState::default())
    }
}

impl OrbitCamera {
    pub const MIN_DISTANCE: f32 = 8.5;
    pub const MAX_DISTANCE: f32 = 380.0;
    pub const REF_DISTANCE: f32 = 98.0;

    pub fn from_state(state: CameraState) -> Self {
        Self {
            target: Vec3::new(state.target.x as f32, state.target.y as f32, state.target.z as f32),
            yaw: state.yaw_rad,
            pitch: state.pitch_rad.clamp(0.08, 1.54),
            distance: state.distance.clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE),
            fov_deg: state.fov_deg.clamp(15.0, 75.0),
        }
    }

    pub fn to_state(&self) -> CameraState {
        CameraState {
            target: opencircuit_core::Vec3::new(
                self.target.x as f64,
                self.target.y as f64,
                self.target.z as f64,
            ),
            yaw_rad: self.yaw,
            pitch_rad: self.pitch,
            distance: self.distance,
            fov_deg: self.fov_deg,
        }
    }

    pub fn preset_iso() -> Self {
        Self {
            target: Vec3::new(0.0, 1.5, 0.0),
            yaw: 0.58,
            pitch: 0.66,
            distance: 98.0,
            fov_deg: 36.0,
        }
    }

    pub fn preset_top() -> Self {
        Self {
            target: Vec3::new(0.0, 0.0, 0.0),
            yaw: 0.0,
            pitch: 1.52,
            distance: 108.0,
            fov_deg: 35.0,
        }
    }

    pub fn preset_low_hero() -> Self {
        Self {
            target: Vec3::new(2.0, 2.5, 0.0),
            yaw: -0.68,
            pitch: 0.34,
            distance: 84.0,
            fov_deg: 34.0,
        }
    }

    pub fn eye_position(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye_position(), self.target, Vec3::Y)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov_deg.to_radians(), aspect.max(0.1), 0.5, 1200.0)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.0085;
        self.pitch = (self.pitch + dy * 0.0075).clamp(0.08, 1.54);
    }

    /// Smooth horizontal board-plane panning: keeps camera target anchored on the PCB plane
    /// instead of floating vertically off the desk.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let sy = self.yaw.sin();
        let cy = self.yaw.cos();
        // Horizontal screen-right and screen-up projected cleanly onto XZ board plane
        let right_xz = Vec3::new(cy, 0.0, -sy);
        let fwd_xz = Vec3::new(-sy, 0.0, -cy);
        let pitch_comp = self.pitch.sin().clamp(0.28, 1.0);
        let scale = self.distance * 0.00145;
        let shift = -right_xz * (dx * scale) + fwd_xz * (dy * scale / pitch_comp);
        self.target.x = (self.target.x + shift.x).clamp(-220.0, 220.0);
        self.target.z = (self.target.z + shift.z).clamp(-220.0, 220.0);
    }

    /// 1:1 Ray-plane anchored drag panning: drags the exact millimeter of PCB under `(uv0)`
    /// smoothly to `(uv1)` so the board stays glued under your cursor like Figma / Google Maps!
    pub fn pan_by_uv_drag(
        &mut self,
        uv0_x: f32,
        uv0_y: f32,
        uv1_x: f32,
        uv1_y: f32,
        aspect: f32,
        plane_y: f32,
    ) {
        if let (Some(p0), Some(p1)) = (
            self.intersect_plane(uv0_x, uv0_y, aspect, plane_y),
            self.intersect_plane(uv1_x, uv1_y, aspect, plane_y),
        ) {
            let mut shift = Vec3::new(p0.x - p1.x, 0.0, p0.z - p1.z);
            let len = shift.length();
            if len > 42.0 {
                shift *= 42.0 / len;
            }
            self.target.x = (self.target.x + shift.x).clamp(-220.0, 220.0);
            self.target.z = (self.target.z + shift.z).clamp(-220.0, 220.0);
        } else {
            self.pan((uv1_x - uv0_x) * 900.0, (uv1_y - uv0_y) * 900.0);
        }
    }

    pub fn fit_board(width_mm: f32, height_mm: f32, aspect: f32, surface_y: f32) -> Self {
        let mut cam = Self::preset_iso();
        cam.target = Vec3::new(0.0, (surface_y - 0.5).max(0.0), 0.0);
        let radius = (width_mm.hypot(height_mm) * 0.5).max(32.0);
        let half_v = (cam.fov_deg * 0.5).to_radians();
        let tan_v = half_v.tan().max(0.1);
        let tan_h = (tan_v * aspect.clamp(0.45, 3.0)).max(0.1);
        let dist_v = (radius * 0.78) / tan_v;
        let dist_h = (radius * 1.04) / tan_h;
        cam.distance = dist_v.max(dist_h).clamp(42.0, 280.0);
        cam
    }

    pub fn zoom_percent(&self) -> u32 {
        ((Self::REF_DISTANCE / self.distance.max(1.0)) * 100.0)
            .round()
            .clamp(10.0, 1600.0) as u32
    }

    pub fn zoom(&mut self, delta: f32) {
        // Symmetric multiplicative exponential zoom for crisp trackpad pinch & wheel speed
        let clamped = delta.clamp(-6.0, 6.0);
        self.distance =
            (self.distance * (-clamped * 0.28).exp()).clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE);
    }

    /// Intersects a viewport UV ray with horizontal plane `y = plane_y` within board neighborhood.
    pub fn intersect_plane(&self, uv_x: f32, uv_y: f32, aspect: f32, plane_y: f32) -> Option<Vec3> {
        let (orig, dir) = self.screen_ray(uv_x, uv_y, aspect);
        if dir.y >= -0.05 {
            return None;
        }
        let t = (plane_y - orig.y) / dir.y;
        if t <= 0.0 || t > 900.0 {
            return None;
        }
        let hit = orig + dir * t;
        let dx = hit.x - self.target.x;
        let dz = hit.z - self.target.z;
        if dx * dx + dz * dz > 220.0 * 220.0 {
            return None;
        }
        Some(hit)
    }

    /// Figma/Blender-style cursor-anchored exponential zoom toward the exact board point under `(uv_x, uv_y)`.
    pub fn zoom_at_uv(&mut self, delta: f32, uv_x: f32, uv_y: f32, aspect: f32, plane_y: f32) {
        let before = self.intersect_plane(uv_x, uv_y, aspect, plane_y);
        self.zoom(delta);
        if let Some(p_before) = before {
            if let Some(p_after) = self.intersect_plane(uv_x, uv_y, aspect, plane_y) {
                let mut shift = Vec3::new(p_before.x - p_after.x, 0.0, p_before.z - p_after.z);
                let len = shift.length();
                if len > 48.0 {
                    shift *= 48.0 / len;
                }
                self.target.x = (self.target.x + shift.x).clamp(-150.0, 150.0);
                self.target.z = (self.target.z + shift.z).clamp(-150.0, 150.0);
            }
        }
    }

    /// Generates a world-space ray (origin, dir) from normalized viewport UV in [0, 1].
    pub fn screen_ray(&self, uv_x: f32, uv_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let ndc_x = uv_x * 2.0 - 1.0;
        let ndc_y = 1.0 - uv_y * 2.0;
        let inv_vp = self.view_proj(aspect).inverse();
        let near = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 0.0));
        let far = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 1.0));
        (near, (far - near).normalize_or_zero())
    }

    /// Projects a world-space 3D point into normalized viewport UV [0..1] if in front of camera.
    pub fn project_to_uv(&self, world: Vec3, aspect: f32) -> Option<(f32, f32)> {
        let clip = self.view_proj(aspect) * world.extend(1.0);
        if clip.w <= 0.01 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < 0.0 || ndc.z > 1.0 {
            return None;
        }
        Some(((ndc.x + 1.0) * 0.5, (1.0 - ndc.y) * 0.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_zoom_is_symmetric_and_fast() {
        let mut cam = OrbitCamera::preset_iso();
        let d0 = cam.distance;
        cam.zoom(2.0);
        assert!(cam.distance < d0 * 0.65, "2.0 zoom-in delta should zoom fast");
        cam.zoom(-2.0);
        assert!((cam.distance - d0).abs() < 1e-3, "zoom in+out should be exact inverse");
    }

    #[test]
    fn cursor_anchored_zoom_keeps_board_point_under_cursor() {
        let mut cam = OrbitCamera::preset_iso();
        let aspect = 1.5;
        let uv_x = 0.72;
        let uv_y = 0.38;
        let plane_y = 1.6;
        let before = cam.intersect_plane(uv_x, uv_y, aspect, plane_y).expect("hit");
        cam.zoom_at_uv(1.5, uv_x, uv_y, aspect, plane_y);
        let after = cam.intersect_plane(uv_x, uv_y, aspect, plane_y).expect("hit after");
        assert!(
            before.distance(after) < 0.05,
            "board point under cursor should remain anchored (drift={})",
            before.distance(after)
        );
    }

    #[test]
    fn fit_board_scales_distance_with_board_size() {
        let small = OrbitCamera::fit_board(60.0, 40.0, 1.4, 1.6);
        let large = OrbitCamera::fit_board(180.0, 120.0, 1.4, 1.6);
        assert!(large.distance > small.distance * 2.0);
    }

    #[test]
    fn board_plane_pan_keeps_target_locked_on_pcb_plane() {
        let mut cam = OrbitCamera::preset_iso();
        let y0 = cam.target.y;
        let aspect = 1.6;
        let plane_y = 1.6;
        let anchor_before = cam.intersect_plane(0.5, 0.5, aspect, plane_y).expect("hit");
        cam.pan_by_uv_drag(0.5, 0.5, 0.62, 0.56, aspect, plane_y);
        assert!((cam.target.y - y0).abs() < 1e-5, "target.y must stay locked on board plane");
        let anchor_after = cam.intersect_plane(0.62, 0.56, aspect, plane_y).expect("hit after");
        assert!(
            anchor_before.distance(anchor_after) < 0.05,
            "dragged board point should stay glued under cursor (drift={})",
            anchor_before.distance(anchor_after)
        );
    }
}
