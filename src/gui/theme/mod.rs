use egui::{CornerRadius, Stroke, Visuals};

use crate::config::ThemePreset;
use crate::core::engine::types::Color;

#[derive(Debug, Copy, Clone)]
pub struct ThemePalette {
    pub window_bg: Color,
    pub panel_bg: Color,
    pub popup_bg: Color,
    pub border: Color,
    pub text: Color,
    pub widget_bg: Color,
    pub widget_hovered: Color,
    pub widget_active: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub header: Color,
    pub dark_mode: bool,
}

impl ThemePalette {
    pub fn for_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::Default => Self {
                window_bg: Color::rgba(10.0 / 255.0, 10.0 / 255.0, 10.0 / 255.0, 1.0),
                panel_bg: Color::rgba(14.0 / 255.0, 14.0 / 255.0, 16.0 / 255.0, 1.0),
                popup_bg: Color::rgba(0.13, 0.14, 0.15, 1.0),
                border: Color::rgba(50.0 / 255.0, 50.0 / 255.0, 50.0 / 255.0, 1.0),
                text: Color::rgba(1.0, 1.0, 1.0, 1.0),
                widget_bg: Color::rgba(0.22, 0.22, 0.24, 1.0),
                widget_hovered: Color::rgba(0.32, 0.33, 0.36, 1.0),
                widget_active: Color::rgba(0.40, 0.42, 0.46, 1.0),
                accent: Color::rgba(0.11, 0.64, 0.92, 1.0),
                accent_text: Color::rgba(0.04, 0.06, 0.10, 1.0),
                header: Color::rgba(0.30, 0.32, 0.36, 1.0),
                dark_mode: true,
            },
            ThemePreset::Midnight => Self {
                window_bg: Color::rgba(0.04, 0.05, 0.09, 1.0),
                panel_bg: Color::rgba(0.06, 0.07, 0.12, 1.0),
                popup_bg: Color::rgba(0.06, 0.07, 0.12, 1.0),
                border: Color::rgba(0.16, 0.20, 0.34, 1.0),
                text: Color::rgba(0.86, 0.90, 1.0, 1.0),
                widget_bg: Color::rgba(0.12, 0.16, 0.28, 1.0),
                widget_hovered: Color::rgba(0.18, 0.24, 0.42, 1.0),
                widget_active: Color::rgba(0.24, 0.32, 0.56, 1.0),
                accent: Color::rgba(0.35, 0.70, 1.0, 1.0),
                accent_text: Color::rgba(0.04, 0.06, 0.12, 1.0),
                header: Color::rgba(0.20, 0.27, 0.46, 1.0),
                dark_mode: true,
            },
            ThemePreset::Light => Self {
                window_bg: Color::rgba(0.95, 0.95, 0.96, 1.0),
                panel_bg: Color::rgba(0.91, 0.91, 0.93, 1.0),
                popup_bg: Color::rgba(0.96, 0.96, 0.97, 1.0),
                border: Color::rgba(0.70, 0.72, 0.75, 1.0),
                text: Color::rgba(0.10, 0.10, 0.12, 1.0),
                widget_bg: Color::rgba(0.84, 0.85, 0.87, 1.0),
                widget_hovered: Color::rgba(0.77, 0.79, 0.82, 1.0),
                widget_active: Color::rgba(0.69, 0.72, 0.76, 1.0),
                accent: Color::rgba(0.10, 0.45, 0.85, 1.0),
                accent_text: Color::rgba(1.0, 1.0, 1.0, 1.0),
                header: Color::rgba(0.75, 0.79, 0.86, 1.0),
                dark_mode: false,
            },
            ThemePreset::Matrix => Self {
                window_bg: Color::rgba(0.01, 0.03, 0.01, 1.0),
                panel_bg: Color::rgba(0.02, 0.05, 0.02, 1.0),
                popup_bg: Color::rgba(0.02, 0.05, 0.02, 1.0),
                border: Color::rgba(0.05, 0.30, 0.10, 1.0),
                text: Color::rgba(0.35, 1.0, 0.45, 1.0),
                widget_bg: Color::rgba(0.03, 0.16, 0.06, 1.0),
                widget_hovered: Color::rgba(0.06, 0.26, 0.10, 1.0),
                widget_active: Color::rgba(0.10, 0.38, 0.15, 1.0),
                accent: Color::rgba(0.20, 1.0, 0.35, 1.0),
                accent_text: Color::rgba(0.02, 0.08, 0.03, 1.0),
                header: Color::rgba(0.08, 0.28, 0.11, 1.0),
                dark_mode: true,
            },
        }
    }

    pub fn lerp(self, target: Self, t: f32) -> Self {
        let window_bg = self.window_bg.lerp(target.window_bg, t);
        let bg_lum = 0.2126 * window_bg.r + 0.7152 * window_bg.g + 0.0722 * window_bg.b;
        let dark_mode = if t >= 0.5 {
            target.dark_mode
        } else {
            bg_lum < 0.5
        };
        Self {
            window_bg,
            panel_bg: self.panel_bg.lerp(target.panel_bg, t),
            popup_bg: self.popup_bg.lerp(target.popup_bg, t),
            border: self.border.lerp(target.border, t),
            text: self.text.lerp(target.text, t),
            widget_bg: self.widget_bg.lerp(target.widget_bg, t),
            widget_hovered: self.widget_hovered.lerp(target.widget_hovered, t),
            widget_active: self.widget_active.lerp(target.widget_active, t),
            accent: self.accent.lerp(target.accent, t),
            accent_text: self.accent_text.lerp(target.accent_text, t),
            header: self.header.lerp(target.header, t),
            dark_mode,
        }
    }

    fn max_color_delta(self, other: Self) -> f32 {
        let pairs = [
            (self.window_bg, other.window_bg),
            (self.panel_bg, other.panel_bg),
            (self.popup_bg, other.popup_bg),
            (self.border, other.border),
            (self.text, other.text),
            (self.widget_bg, other.widget_bg),
            (self.widget_hovered, other.widget_hovered),
            (self.widget_active, other.widget_active),
            (self.accent, other.accent),
            (self.accent_text, other.accent_text),
            (self.header, other.header),
        ];
        pairs.into_iter().fold(0.0_f32, |acc, (a, b)| {
            acc.max((a.r - b.r).abs())
                .max((a.g - b.g).abs())
                .max((a.b - b.b).abs())
                .max((a.a - b.a).abs())
        })
    }
}

/// Manages smooth palette transitions and applies styling to `egui::Context`.
pub struct ThemeManager {
    current: ThemePalette,
    target_preset: ThemePreset,
    transitioning: bool,
    dirty: bool,
}

impl ThemeManager {
    pub fn new(initial: ThemePreset) -> Self {
        Self {
            current: ThemePalette::for_preset(initial),
            target_preset: initial,
            transitioning: false,
            dirty: true,
        }
    }

    pub fn set_target(&mut self, preset: ThemePreset) {
        if self.target_preset != preset {
            self.target_preset = preset;
            self.transitioning = true;
            self.dirty = true;
        }
    }

    pub fn palette(&self) -> ThemePalette {
        self.current
    }

    pub fn apply(&mut self, ctx: &egui::Context, dt: f32) {
        if !self.dirty && !self.transitioning {
            return;
        }

        let target = ThemePalette::for_preset(self.target_preset);
        if self.transitioning {
            let t = (1.0 - (-dt.max(0.0) * 12.0).exp()).clamp(0.0, 1.0);
            self.current = self.current.lerp(target, t);
            if self.current.max_color_delta(target) < 0.002 {
                self.current = target;
                self.transitioning = false;
            } else {
                ctx.request_repaint();
            }
        }

        let p = self.current;
        let mut visuals = if p.dark_mode {
            Visuals::dark()
        } else {
            Visuals::light()
        };

        let bg = p.window_bg.to_color32();
        let panel = p.panel_bg.to_color32();
        let border = p.border.to_color32();
        let text = p.text.to_color32();
        let accent = p.accent.to_color32();
        let accent_text = p.accent_text.to_color32();

        visuals.window_fill = bg;
        visuals.panel_fill = panel;
        visuals.extreme_bg_color = panel;
        visuals.faint_bg_color = p.popup_bg.to_color32();
        visuals.window_stroke = Stroke::new(1.0_f32, border);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(6);
        visuals.override_text_color = None;
        visuals.selection.bg_fill = accent;
        visuals.selection.stroke = Stroke::new(1.0_f32, accent_text);

        visuals.widgets.noninteractive.bg_fill = panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

        visuals.widgets.inactive.bg_fill = p.widget_bg.to_color32();
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(5);

        visuals.widgets.hovered.bg_fill = p.widget_hovered.to_color32();
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(5);

        visuals.widgets.active.bg_fill = p.widget_active.to_color32();
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.active.corner_radius = CornerRadius::same(5);

        visuals.widgets.open.bg_fill = p.widget_active.to_color32();
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, accent);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, text);
        visuals.widgets.open.corner_radius = CornerRadius::same(5);

        ctx.set_visuals(visuals);
        self.dirty = false;
    }
}
