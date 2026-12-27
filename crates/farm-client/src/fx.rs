//! Nachbearbeitung des Gartenbildes: Bloom, Farbstimmung, Vignette, Korn (keine Unschärfe, das Bild bleibt scharf).
//! Der Garten wird in ein Render-Ziel gezeichnet und über einen Shader auf den Bildschirm gebracht; die
//! Oberfläche (HUD, Leisten) kommt danach unbearbeitet darüber. Alles lässt sich abschalten (`FARM_FX=off`, F2).

use macroquad::miniquad::UniformType;
use macroquad::prelude::*;

use crate::scene::light::Glow;

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform sampler2D Texture;
uniform sampler2D LightTex;   // Lichtebene: Lichter in ihrer eigenen Farbe, nicht vom Farbfilter getönt
uniform vec2 u_texel;
uniform vec4 u_bloom;   // x: Stärke, y: Schwelle, z: Radius in Pixeln, w: Vignette
uniform vec4 u_grade;   // x: Sättigung, y: Kontrast, z: Korn, w: Zeit
uniform vec4 u_tint;    // rgb: Farbstimmung, a: Belichtung

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453);
}

float luma(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Szene mit Farbstimmung und Belichtung, dazu die Lichter unverändert
vec3 lit(vec2 p) {
    return texture2D(Texture, p).rgb * u_tint.rgb * u_tint.a + texture2D(LightTex, p).rgb;
}

void main() {
    float jitter = hash(gl_FragCoord.xy) * 6.2831;
    vec3 col = lit(uv);

    vec3 glow = vec3(0.0);
    for (int i = 0; i < 16; i++) {
        float fi = float(i);
        float ring = i < 8 ? 0.45 : 1.0;
        float a = fi * 2.39996 + jitter;
        vec3 s = lit(uv + vec2(cos(a), sin(a)) * ring * u_bloom.z * u_texel);
        glow += s * max(luma(s) - u_bloom.y, 0.0);
    }
    glow /= 16.0;

    col += glow * u_bloom.x;
    float l = luma(col);
    col = mix(vec3(l), col, u_grade.x);
    col = (col - 0.5) * u_grade.y + 0.5;
    vec2 q = uv - 0.5;
    col *= 1.0 - u_bloom.w * smoothstep(0.25, 0.85, dot(q, q) * 2.2);
    col += (hash(gl_FragCoord.xy + u_grade.w) - 0.5) * u_grade.z;
    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}"#;

/// Ein Licht als weiche Ellipse (mehrere Lagen mit abnehmender Größe). `weight` skaliert die Deckkraft:
/// in der Lichtebene 1, beim direkten Zeichnen ohne Nachbearbeitung weniger.
pub fn draw_glow(glow: &Glow, weight: f32) {
    const LAYERS: usize = 8;
    for k in 0..LAYERS {
        let t = 1.0 - k as f32 / LAYERS as f32 * 0.92;
        let alpha = (glow.strength * 0.11 * weight).clamp(0.0, 1.0);
        draw_ellipse(glow.x, glow.y, glow.rx * t, glow.ry * t, 0.0, Color::new(glow.color.0, glow.color.1, glow.color.2, alpha));
    }
}

/// Alle Reglerwerte der Nachbearbeitung (reine Daten, ohne Grafikzugriff).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxParams {
    pub bloom_strength: f32,
    pub bloom_threshold: f32,
    pub bloom_radius_px: f32,
    pub vignette: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub grain: f32,
    pub tint: (f32, f32, f32),
    pub exposure: f32,
}

impl FxParams {
    /// Übernimmt Stimmung und Belichtung des Tageslichts; nachts blüht das Licht stärker.
    pub fn with_light(mut self, tint: (f32, f32, f32), exposure: f32, night: f32) -> Self {
        self.tint = tint;
        self.exposure = exposure;
        self.bloom_strength += 0.8 * night;
        self.bloom_threshold -= 0.17 * night;
        self.vignette += 0.14 * night;
        self.saturation -= 0.18 * night;
        self.contrast += 0.06 * night;
        self
    }

    /// Schneegärten sind schon fast weiß: am Tag weniger Belichtung und Überstrahlen, sonst verschwinden Figuren und Spuren.
    pub fn for_snow(mut self, night: f32) -> Self {
        let day = (1.0 - night).clamp(0.0, 1.0);
        self.exposure *= 1.0 - 0.10 * day;
        self.bloom_strength *= 1.0 - 0.65 * day;
        self.bloom_threshold += 0.24 * day;
        self
    }

    /// Standardstimmung des Gartenbildes.
    pub fn standard(dpi: f32, reduced_motion: bool) -> Self {
        Self {
            bloom_strength: 0.9,
            bloom_threshold: 0.62,
            bloom_radius_px: 10.0 * dpi,
            vignette: 0.28,
            saturation: 1.12,
            contrast: 1.07,
            grain: if reduced_motion { 0.0 } else { 0.022 },
            tint: (1.0, 1.0, 1.0),
            exposure: 1.0,
        }
    }
}

pub struct PostFx {
    target: Option<RenderTarget>,
    /// Lichtebene in halber Auflösung (die Lichter sind weich)
    lights: Option<RenderTarget>,
    size: (u32, u32),
    material: Material,
    pub enabled: bool,
}

impl PostFx {
    pub fn new() -> Result<Self, String> {
        let uniform = |name: &str, ty| macroquad::miniquad::UniformDesc::new(name, ty);
        let material = load_material(
            ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
            MaterialParams {
                uniforms: vec![
                    uniform("u_texel", UniformType::Float2),
                    uniform("u_bloom", UniformType::Float4),
                    uniform("u_grade", UniformType::Float4),
                    uniform("u_tint", UniformType::Float4),
                ],
                textures: vec!["LightTex".to_string()],
                ..Default::default()
            },
        )
        .map_err(|e| format!("Shader: {e}"))?;
        let enabled = std::env::var("FARM_FX").map(|v| v != "off").unwrap_or(true);
        Ok(Self { target: None, lights: None, size: (0, 0), material, enabled })
    }

    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
    }

    /// Ab jetzt landet alles im Render-Ziel (bei ausgeschaltetem Effekt direkt auf dem Bildschirm).
    pub fn begin(&mut self) {
        if !self.enabled {
            return;
        }
        let dpi = screen_dpi_scale();
        let size = ((screen_width() * dpi).round().max(1.0) as u32, (screen_height() * dpi).round().max(1.0) as u32);
        if self.target.is_none() || self.size != size {
            let target = render_target(size.0, size.1);
            target.texture.set_filter(FilterMode::Linear);
            self.target = Some(target);
            let light = render_target((size.0 / 2).max(1), (size.1 / 2).max(1));
            light.texture.set_filter(FilterMode::Linear);
            self.lights = Some(light);
            self.size = size;
        }
        let mut camera = Camera2D::from_display_rect(Rect::new(0.0, 0.0, screen_width(), screen_height()));
        camera.render_target = self.target.clone();
        set_camera(&camera);
    }

    /// Beendet das Zeichnen ins Render-Ziel und bringt es mit Shader auf den Bildschirm.
    pub fn end(&mut self, params: &FxParams, time: f32, glows: &[Glow]) {
        let (Some(target), Some(lights)) = (self.target.as_ref().filter(|_| self.enabled), self.lights.as_ref()) else { return };
        // Lichtebene: schwarzer Grund, die Lichter darauf
        let mut light_camera = Camera2D::from_display_rect(Rect::new(0.0, 0.0, screen_width(), screen_height()));
        light_camera.render_target = Some(lights.clone());
        set_camera(&light_camera);
        clear_background(BLACK);
        for glow in glows {
            draw_glow(glow, 1.0);
        }
        set_default_camera();
        self.material.set_texture("LightTex", lights.texture.clone());
        let m = &self.material;
        m.set_uniform("u_texel", (1.0 / self.size.0 as f32, 1.0 / self.size.1 as f32));
        m.set_uniform("u_bloom", [params.bloom_strength, params.bloom_threshold, params.bloom_radius_px, params.vignette]);
        m.set_uniform("u_grade", [params.saturation, params.contrast, params.grain, time.fract() * 17.0]);
        m.set_uniform("u_tint", [params.tint.0, params.tint.1, params.tint.2, params.exposure]);
        gl_use_material(m);
        draw_texture_ex(&target.texture, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(screen_width(), screen_height())), flip_y: true, ..Default::default() });
        gl_use_default_material();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_switches_the_grain_off() {
        assert_eq!(FxParams::standard(1.0, true).grain, 0.0);
        assert!(FxParams::standard(1.0, false).grain > 0.0);
    }

    #[test]
    fn snow_is_toned_down_by_day_only() {
        let base = FxParams::standard(1.0, false);
        let (day, night) = (base.for_snow(0.0), base.for_snow(1.0));
        assert!(day.exposure < base.exposure && day.bloom_strength < base.bloom_strength && day.bloom_threshold > base.bloom_threshold);
        assert_eq!(night, base);
    }

    #[test]
    fn the_bloom_radius_scales_with_the_display_density() {
        let (a, b) = (FxParams::standard(1.0, false), FxParams::standard(2.0, false));
        assert!((b.bloom_radius_px - 2.0 * a.bloom_radius_px).abs() < 1e-4);
    }

    #[test]
    fn night_light_strengthens_the_bloom_and_dims_the_colours() {
        let day = FxParams::standard(1.0, false).with_light((1.0, 1.0, 1.0), 1.0, 0.0);
        let night = FxParams::standard(1.0, false).with_light((0.5, 0.6, 1.0), 0.7, 1.0);
        assert!(night.bloom_strength > day.bloom_strength && night.saturation < day.saturation && night.exposure < day.exposure);
    }

    #[test]
    fn the_shader_has_no_blur_left() {
        assert!(!FRAGMENT.contains("u_focus"), "keine Unschärfe-Regler mehr");
    }
}
