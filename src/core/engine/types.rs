use std::ops::{Add, AddAssign, Mul, Sub, SubAssign};

use bytemuck::{Pod, Zeroable};
use egui::Color32;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 2D floating-point vector compatible with JSON `[x, y]` serialization.
#[repr(C)]
#[derive(Debug, Default, Copy, Clone, PartialEq, Pod, Zeroable)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn len_sqr(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn len(self) -> f32 {
        self.len_sqr().sqrt()
    }

    #[inline]
    pub fn distance(self, other: Self) -> f32 {
        (self - other).len()
    }

    #[inline]
    pub fn is_zero(self) -> bool {
        self.x == 0.0 && self.y == 0.0
    }

    #[inline]
    pub fn to_pos2(self) -> egui::Pos2 {
        egui::pos2(self.x, self.y)
    }

    #[inline]
    pub fn to_egui_vec2(self) -> egui::Vec2 {
        egui::vec2(self.x, self.y)
    }
}

impl From<egui::Pos2> for Vec2 {
    fn from(p: egui::Pos2) -> Self {
        Self::new(p.x, p.y)
    }
}

impl From<egui::Vec2> for Vec2 {
    fn from(v: egui::Vec2) -> Self {
        Self::new(v.x, v.y)
    }
}

impl Add for Vec2 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Serialize for Vec2 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        [self.x, self.y].serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Vec2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let [x, y] = <[f32; 2]>::deserialize(deserializer)?;
        Ok(Self::new(x, y))
    }
}

/// 3D floating-point vector matching Source 2 memory layout.
#[repr(C)]
#[derive(Debug, Default, Copy, Clone, PartialEq, Pod, Zeroable)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn is_zero(self) -> bool {
        self.x == 0.0 && self.y == 0.0 && self.z == 0.0
    }

    #[inline]
    pub fn length_sqr(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    #[inline]
    pub fn length_2d_sqr(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn length(self) -> f32 {
        self.length_sqr().sqrt()
    }

    #[inline]
    pub fn length_2d(self) -> f32 {
        self.length_2d_sqr().sqrt()
    }

    #[inline]
    pub fn distance_2d(self, other: Self) -> f32 {
        (self - other).length_2d()
    }

    #[inline]
    pub fn distance_3d(self, other: Self) -> f32 {
        (self - other).length()
    }

    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
        self.z -= rhs.z;
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

/// 4x4 row-major view-projection matrix from `client.dll`.
#[repr(C)]
#[derive(Debug, Default, Copy, Clone, PartialEq, Pod, Zeroable)]
pub struct ViewMatrix {
    pub matrix: [[f32; 4]; 4],
}

impl ViewMatrix {
    /// Projects a 3D world position onto 2D screen coordinates.
    pub fn world_to_screen(&self, pos: Vec3, screen: Vec2, check_bounds: bool) -> Option<Vec2> {
        let half_w = screen.x * 0.5;
        let half_h = screen.y * 0.5;

        let w = self.matrix[3][0] * pos.x
            + self.matrix[3][1] * pos.y
            + self.matrix[3][2] * pos.z
            + self.matrix[3][3];

        if w <= 0.01 {
            return None;
        }

        let inv_w = 1.0 / w;
        let x = half_w
            + (self.matrix[0][0] * pos.x
                + self.matrix[0][1] * pos.y
                + self.matrix[0][2] * pos.z
                + self.matrix[0][3])
                * inv_w
                * half_w;
        let y = half_h
            - (self.matrix[1][0] * pos.x
                + self.matrix[1][1] * pos.y
                + self.matrix[1][2] * pos.z
                + self.matrix[1][3])
                * inv_w
                * half_h;

        if check_bounds && (x < 0.0 || x > screen.x || y < 0.0 || y > screen.y) {
            return None;
        }

        Some(Vec2::new(x, y))
    }
}

/// RGBA color stored as normalized `f32` channels (`0.0..=1.0`) and serialized as `[r, g, b, a]`.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Pod, Zeroable)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Default for Color {
    fn default() -> Self {
        Self::WHITE
    }
}

impl Color {
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);

    #[inline]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub fn to_color32(self) -> Color32 {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u8;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    #[inline]
    pub fn to_color32_with_alpha(self, alpha: f32) -> Color32 {
        Self::rgba(self.r, self.g, self.b, alpha).to_color32()
    }

    #[inline]
    pub fn from_color32(c: Color32) -> Self {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        Self::rgba(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            f32::from(a) / 255.0,
        )
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self::rgba(
            self.r + (other.r - self.r) * t,
            self.g + (other.g - self.g) * t,
            self.b + (other.b - self.b) * t,
            self.a + (other.a - self.a) * t,
        )
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        [self.r, self.g, self.b, self.a].serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let [r, g, b, a] = <[f32; 4]>::deserialize(deserializer)?;
        Ok(Self::rgba(r, g, b, a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_to_screen_projects_center_point() {
        // Identity-like projection where W = 1, X = 0, Y = 0
        let mut matrix = ViewMatrix::default();
        matrix.matrix[0][0] = 1.0;
        matrix.matrix[1][1] = 1.0;
        matrix.matrix[3][3] = 1.0;

        let out = matrix
            .world_to_screen(Vec3::new(0.0, 0.0, 0.0), Vec2::new(1920.0, 1080.0), true)
            .expect("center should project");
        assert!((out.x - 960.0).abs() < 1e-4);
        assert!((out.y - 540.0).abs() < 1e-4);
    }

    #[test]
    fn world_to_screen_rejects_behind_camera() {
        let matrix = ViewMatrix::default();
        assert!(matrix
            .world_to_screen(Vec3::ZERO, Vec2::new(1920.0, 1080.0), true)
            .is_none());
    }

    #[test]
    fn color_lerp_and_serde_roundtrip() {
        let c = Color::rgba(0.0, 0.5, 1.0, 0.25);
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(json, "[0.0,0.5,1.0,0.25]");
        let decoded: Color = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, c);

        let mid = Color::rgba(0.0, 0.0, 0.0, 0.0).lerp(Color::WHITE, 0.5);
        assert!((mid.r - 0.5).abs() < 1e-6);
    }
}
