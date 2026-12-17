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
    pub fn from_state(state: CameraState) -> Self {
        Self {
            target: Vec3::new(state.target.x as f32, state.target.y as f32, state.target.z as f32),
            yaw: state.yaw_rad,
            pitch: state.pitch_rad.clamp(0.08, 1.54),
            distance: state.distance.clamp(12.0, 340.0),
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

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let eye = self.eye_position();
        let forward = (self.target - eye).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let scale = self.distance * 0.0014;
        self.target += (-right * dx + up * dy) * scale;
    }

    pub fn zoom(&mut self, delta: f32) {
        self.distance = (self.distance * (1.0 - delta * 0.12)).clamp(14.0, 320.0);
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
