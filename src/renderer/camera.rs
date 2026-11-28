use eframe::egui;
use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone, Copy)]
pub struct CameraGoal {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

#[derive(Debug, Clone)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,      // radians around Z
    pub pitch: f32,    // elevation angle radians [-PI/2 + eps, PI/2 - eps]
    pub distance: f32, // mm
    pub is_ortho: bool,
    pub fov_y_deg: f32,
    pub tween: Option<CameraGoal>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: -45.0_f32.to_radians(),
            pitch: 32.0_f32.to_radians(),
            distance: 210.0,
            is_ortho: false,
            fov_y_deg: 38.0,
            tween: None,
        }
    }
}

impl Camera {
    pub fn reset_home(&mut self) {
        self.tween = Some(CameraGoal {
            target: Vec3::ZERO,
            yaw: -45.0_f32.to_radians(),
            pitch: 32.0_f32.to_radians(),
            distance: 210.0,
        });
    }

    pub fn snap_to_angles(&mut self, yaw_deg: f32, pitch_deg: f32) {
        let mut goal_yaw = yaw_deg.to_radians();
        // Choose nearest angular wrap for smooth shortest rotation
        let diff = (goal_yaw - self.yaw).rem_euclid(std::f32::consts::TAU);
        let wrapped = if diff > std::f32::consts::PI {
            diff - std::f32::consts::TAU
        } else {
            diff
        };
        goal_yaw = self.yaw + wrapped;
        self.tween = Some(CameraGoal {
            target: self.target,
            yaw: goal_yaw,
            pitch: pitch_deg.to_radians().clamp(-1.55, 1.55),
            distance: self.distance,
        });
    }

    pub fn fit_aabb(&mut self, min: Vec3, max: Vec3) {
        let center = (min + max) * 0.5;
        let radius = ((max - min) * 0.5).length().max(15.0);
        let half_fov = (self.fov_y_deg.to_radians() * 0.5).tan();
        let dist = (radius * 2.2 / half_fov).clamp(40.0, 900.0);
        self.tween = Some(CameraGoal {
            target: center,
            yaw: self.yaw,
            pitch: self.pitch,
            distance: dist,
        });
    }

    pub fn tick_tween(&mut self, dt: f32) -> bool {
        let Some(goal) = self.tween else {
            return false;
        };
        let t = (1.0 - (-14.0 * dt).exp()).clamp(0.05, 1.0);
        self.target = self.target.lerp(goal.target, t);
        self.yaw += (goal.yaw - self.yaw) * t;
        self.pitch += (goal.pitch - self.pitch) * t;
        self.distance += (goal.distance - self.distance) * t;

        if (self.target - goal.target).length() < 0.05
            && (self.yaw - goal.yaw).abs() < 1e-3
            && (self.pitch - goal.pitch).abs() < 1e-3
            && (self.distance - goal.distance).abs() < 0.05
        {
            self.target = goal.target;
            self.yaw = goal.yaw;
            self.pitch = goal.pitch;
            self.distance = goal.distance;
            self.tween = None;
            return false;
        }
        true
    }

    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        // Forward from eye to target is (cy*cp, sy*cp, -sp) or eye = target + offset
        let offset = Vec3::new(cp * sy, -cp * cy, sp) * self.distance;
        self.target + offset
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye();
        let up = if self.pitch.abs() > 1.54 {
            Vec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0)
        } else {
            Vec3::Z
        };
        Mat4::look_at_rh(eye, self.target, up)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(0.01);
        if self.is_ortho {
            let half_h = self.distance * (self.fov_y_deg.to_radians() * 0.5).tan();
            let half_w = half_h * aspect;
            Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, -2000.0, 4000.0)
        } else {
            Mat4::perspective_rh(self.fov_y_deg.to_radians(), aspect, 0.5, 4000.0)
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    pub fn screen_to_ray(&self, pos: egui::Pos2, rect: egui::Rect) -> (Vec3, Vec3) {
        let nx = ((pos.x - rect.left()) / rect.width().max(1.0)) * 2.0 - 1.0;
        let ny = 1.0 - ((pos.y - rect.top()) / rect.height().max(1.0)) * 2.0;
        let inv_vp = self.view_proj(rect.width() / rect.height().max(1.0)).inverse();
        let near_ndc = Vec4::new(nx, ny, 0.0, 1.0);
        let far_ndc = Vec4::new(nx, ny, 1.0, 1.0);
        let mut near_w = inv_vp * near_ndc;
        let mut far_w = inv_vp * far_ndc;
        near_w /= near_w.w;
        far_w /= far_w.w;
        let origin = near_w.truncate();
        let dir = (far_w.truncate() - origin).normalize();
        (origin, dir)
    }

    pub fn world_to_screen(&self, world: Vec3, rect: egui::Rect) -> Option<egui::Pos2> {
        let vp = self.view_proj(rect.width() / rect.height().max(1.0));
        let clip = vp * world.extend(1.0);
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < 0.0 || ndc.z > 1.2 {
            return None;
        }
        let sx = rect.left() + (ndc.x * 0.5 + 0.5) * rect.width();
        let sy = rect.top() + (0.5 - ndc.y * 0.5) * rect.height();
        Some(egui::pos2(sx, sy))
    }

    pub fn right_up_vectors(&self) -> (Vec3, Vec3) {
        let view = self.view_matrix();
        let right = Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x).normalize();
        let up = Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y).normalize();
        (right, up)
    }
}
