use egui::{Color32, CornerRadius, Stroke, Visuals};

use crate::config::ThemePreset;
use crate::core::engine::types::Color;

#[derive(Debug, Copy, Clone)]
pub struct ThemePalette {
    pub window_bg: Color,
    pub panel_bg: Color,
    pub popup_bg: Color,
    pub border: Color,
    pub text: Color,
    pub text_disabled: Color,
    pub widget_bg: Color,
    pub widget_hovered: Color,
    pub widget_active: Color,
    pub accent: Color,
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
                text_disabled: Color::rgba(0.50, 0.50, 0.50, 1.0),
                widget_bg: Color::rgba(0.25, 0.25, 0.25, 1.0),
                widget_hovered: Color::rgba(0.38, 0.38, 0.38, 1.0),
                widget_active: Color::rgba(0.48, 0.48, 0.48, 1.0),
                accent: Color::rgba(0.11, 0.64, 0.92, 1.0),
                header: Color::rgba(0.15, 0.15, 0.15, 1.0),
                dark_mode: true,
            },
            ThemePreset::Midnight => Self {
                window_bg: Color::rgba(0.04, 0.05, 0.09, 1.0),
                panel_bg: Color::rgba(0.06, 0.07, 0.12, 1.0),
                popup_bg: Color::rgba(0.06, 0.07, 0.12, 1.0),
                border: Color::rgba(0.16, 0.20, 0.34, 1.0),
                text: Color::rgba(0.86, 0.90, 1.0, 1.0),
                text_disabled: Color::rgba(0.45, 0.50, 0.64, 1.0),
                widget_bg: Color::rgba(0.12, 0.16, 0.28, 1.0),
                widget_hovered: Color::rgba(0.18, 0.24, 0.42, 1.0),
                widget_active: Color::rgba(0.24, 0.32, 0.56, 1.0),
                accent: Color::rgba(0.35, 0.70, 1.0, 1.0),
                header: Color::rgba(0.18, 0.24, 0.42, 1.0),
                dark_mode: true,
            },
            ThemePreset::Light => Self {
                window_bg: Color::rgba(0.94, 0.94, 0.94, 1.0),
                panel_bg: Color::rgba(0.90, 0.90, 0.90, 1.0),
                popup_bg: Color::rgba(0.94, 0.94, 0.94, 1.0),
                border: Color::rgba(0.72, 0.72, 0.72, 1.0),
                text: Color::rgba(0.10, 0.10, 0.10, 1.0),
                text_disabled: Color::rgba(0.45, 0.45, 0.45, 1.0),
                widget_bg: Color::rgba(0.82, 0.82, 0.82, 1.0),
                widget_hovered: Color::rgba(0.76, 0.76, 0.76, 1.0),
                widget_active: Color::rgba(0.68, 0.68, 0.68, 1.0),
                accent: Color::rgba(0.10, 0.45, 0.85, 1.0),
                header: Color::rgba(0.74, 0.74, 0.74, 1.0),
                dark_mode: false,
            },
            ThemePreset::Matrix => Self {
                window_bg: Color::rgba(0.01, 0.03, 0.01, 1.0),
                panel_bg: Color::rgba(0.02, 0.05, 0.02, 1.0),
                popup_bg: Color::rgba(0.02, 0.05, 0.02, 1.0),
                border: Color::rgba(0.05, 0.30, 0.10, 1.0),
                text: Color::rgba(0.35, 1.0, 0.45, 1.0),
                text_disabled: Color::rgba(0.16, 0.55, 0.24, 1.0),
                widget_bg: Color::rgba(0.03, 0.16, 0.06, 1.0),
                widget_hovered: Color::rgba(0.06, 0.26, 0.10, 1.0),
                widget_active: Color::rgba(0.10, 0.38, 0.15, 1.0),
                accent: Color::rgba(0.20, 1.0, 0.35, 1.0),
                header: Color::rgba(0.06, 0.24, 0.09, 1.0),
                dark_mode: true,
            },
        }
    }

    pub fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            window_bg: self.window_bg.lerp(target.window_bg, t),
            panel_bg: self.panel_bg.lerp(target.panel_bg, t),
            popup_bg: self.popup_bg.lerp(target.popup_bg, t),
            border: self.border.lerp(target.border, t),
            text: self.text.lerp(target.text, t),
            text_disabled: self.text_disabled.lerp(target.text_disabled, t),
            widget_bg: self.widget_bg.lerp(target.widget_bg, t),
            widget_hovered: self.widget_hovered.lerp(target.widget_hovered, t),
            widget_active: self.widget_active.lerp(target.widget_active, t),
            accent: self.accent.lerp(target.accent, t),
            header: self.header.lerp(target.header, t),
            dark_mode: target.dark_mode,
        }
    }
}

/// Manages smooth palette transitions and applies styling to `egui::Context`.
pub struct ThemeManager {
    current: ThemePalette,
    target_preset: ThemePreset,
    transitioning: bool,
}

impl ThemeManager {
    pub fn new(initial: ThemePreset) -> Self {
        Self {
            current: ThemePalette::for_preset(initial),
            target_preset: initial,
            transitioning: true,
        }
    }

    pub fn set_target(&mut self, preset: ThemePreset) {
        if self.target_preset != preset {
            self.target_preset = preset;
            self.transitioning = true;
        }
    }

    pub fn palette(&self) -> ThemePalette {
        self.current
    }

    pub fn apply(&mut self, ctx: &egui::Context, dt: f32) {
        let target = ThemePalette::for_preset(self.target_preset);
        if self.transitioning {
            let t = (dt * 10.0).clamp(0.05, 1.0);
            self.current = self.current.lerp(target, t);
            if (self.current.window_bg.r - target.window_bg.r).abs() < 0.002
                && (self.current.accent.g - target.accent.g).abs() < 0.002
            {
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

        visuals.window_fill = bg;
        visuals.panel_fill = panel;
        visuals.extreme_bg_color = panel;
        visuals.faint_bg_color = p.popup_bg.to_color32();
        visuals.window_stroke = Stroke::new(1.0_f32, border);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(6);
        visuals.override_text_color = Some(text);
        visuals.selection.bg_fill = accent;
        visuals.selection.stroke = Stroke::new(1.0_f32, text);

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
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.active.corner_radius = CornerRadius::same(5);

        ctx.set_visuals(visuals);
    }
}
