//! OpenGL preview: terrain from textures, water, features and sky.

use crate::check::Region;
use crate::doc::*;
use crate::models::{self, Mesh, Model, Vertex};
use eframe::glow::{self, HasContext};
use glam::camera::rh::{proj::opengl, view};
use glam::{vec2, vec3, Mat4, Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

const CHUNK: usize = 64;

const TERRAIN_VS: &str = r#"
in vec3 a_pos;
uniform highp sampler2D u_height;
uniform vec2 u_origin;
uniform float u_step, u_base, u_skirt;
uniform ivec2 u_squares;
uniform mat4 u_mvp;
out vec3 v_pos;
out float v_wall;
void main() {
    ivec2 g = min(ivec2(u_origin) + ivec2(a_pos.xy * u_step), u_squares);
    float y = texelFetch(u_height, g, 0).r;
    bool edge = g.x == 0 || g.y == 0 || g.x == u_squares.x || g.y == u_squares.y;
    v_wall = 0.0;
    if (a_pos.z > 0.5) { if (edge) { y = u_base; v_wall = 1.0; } else y -= u_skirt; }
    v_pos = vec3(float(g.x) * 8.0, y, float(g.y) * 8.0);
    gl_Position = u_mvp * vec4(v_pos, 1.0);
}"#;

const TERRAIN_FS: &str = r#"
in vec3 v_pos;
in float v_wall;
uniform sampler2D u_slope, u_weight, u_aux, u_diffuse, u_near; // near: distance to metal and vents, painted shine
uniform mediump sampler2DArray u_tiles, u_detail;
uniform vec4 u_dscale, u_dmult;
uniform vec3 u_maps;   // exported: normal map, specular map, detail normals
uniform vec4 u_has_tile, u_tile;
uniform vec2 u_size;
uniform vec3 u_ca[4], u_cb[4], u_types[8];
uniform vec3 u_sun, u_suncol, u_ambient, u_wcol, u_eye, u_fogcol;
uniform vec4 u_look;   // variation, topolines, topo step, shade
uniform vec4 u_liquid; // on, level, opacity, lava
uniform vec4 u_show;   // pathing, types, grass, contour
uniform vec4 u_show2;  // metal, imported texture, grid, reach only
uniform vec2 u_fog, u_marks; // stains, metal veins
out vec4 o;
#INCLUDE
void main() {
    vec2 p = v_pos.xz, uv = p / u_size;
    vec2 sl = texture(u_slope, (p / 8.0 + 0.5) / (u_size / 8.0 + 1.0)).rg;
    vec3 n = normalize(vec3(-sl.x, 1.0, -sl.y));
    vec4 w = texture(u_weight, uv);
    float keep = texture(u_aux, uv).a;
    // grain smaller than a pixel averages out, as the mipmaps do in the game
    float px = max(length(dFdx(p)), length(dFdy(p))), grain = 1.0 - smoothstep(2.0, 9.0, px);
    vec4 d = vec4(0.5);
    if (grain > 0.0) d = mix(d, material(p), grain);
    vec4 b = blendw(w, d);
    float big = fbm(p / 190.0, 3), t0 = tone(p, big, u_look.x);
    vec3 c = vec3(0.0);
    for (int i = 0; i < 4; i++) {
        vec3 m = mix(u_ca[i], u_cb[i], t0) * (0.80 + 0.40 * d[i]);
        if (u_has_tile[i] > 0.5) m = textureGrad(u_tiles, vec3(p / u_tile[i], float(i)), dFdx(p) / u_tile[i], dFdy(p) / u_tile[i]).rgb * (1.0 + (big - 0.5) * u_look.x);
        c += b[i] * m;
    }
    if (u_show2.y > 0.5) c = mix(texture(u_diffuse, uv).rgb, c, keep);
    vec4 near = texture(u_near, uv);
    vec2 away = near.xy * 96.0, v = vein(p, away.x);
    v.x *= u_marks.y;
    if (min(away.x, away.y) < 80.0) {
        float wob = (fbm(p / 11.0, 3) - 0.5) * 34.0;
        c = mix(c, vec3(0.30, 0.24, 0.20) * (0.7 + 0.6 * d.y), (1.0 - smoothstep(24.0, 58.0, away.x + wob)) * 0.6 * u_marks.x);
        c = mix(c, metal(v.x, v.y), v.x);
        c = mix(c, vec3(0.10, 0.08, 0.07), (1.0 - smoothstep(14.0, 58.0, away.y + wob * 1.6)) * 0.85 * u_marks.x);
    }
    float g = length(sl);
    if (u_look.y > 0.0) {
        float q = (v_pos.y + (big - 0.5) * 10.0) / u_look.z;
        float ds = abs(q - round(q)) * u_look.z / max(g, 0.02);
        c *= 1.0 - u_look.y * smoothstep(0.06, 0.14, g) * (1.0 - smoothstep(0.45, 0.7, g)) * (1.0 - smoothstep(0.8, 2.6, ds));
    }
    vec4 aux = texture(u_aux, uv);
    vec4 cell = texelFetch(u_aux, ivec2(p / 16.0), 0);
    float flatten_ = 0.0;
    if (u_show.y > 0.5) { c = mix(c, u_types[int(cell.r * 255.0 + 0.5) % 8], 0.6); flatten_ = 0.4; }
    if (u_show.z > 0.5) c = mix(c, vec3(0.45, 0.78, 0.25), cell.g * 0.75);
    if (u_show.x > 0.5) {
        int k = int(cell.b * 255.0 + 0.5);
        vec3 pc = k % 8 == 0 ? vec3(0.25, 0.65, 0.59) : k % 8 == 1 ? vec3(0.94, 0.75, 0.29) : k % 8 == 2 ? vec3(0.72, 0.21, 0.17) : vec3(0.16, 0.34, 0.52);
        if (k >= 8) pc = mix(pc, vec3(0.05), 0.55 * step(0.5, fract((p.x + p.y) / 48.0)) + 0.2);
        c = mix(c, pc, 0.72); flatten_ = 0.4;
    }
    if (u_show.w > 0.5) {
        float q = v_pos.y / 20.0, a = abs(q - round(q)) / max(fwidth(q), 1e-4);
        c = mix(c, vec3(0.06, 0.07, 0.06), (1.0 - smoothstep(0.5, 1.5, a)) * 0.45 * step(0.01, g));
    }
    if (u_show2.z > 0.5) {
        vec2 q = p / 512.0, a = abs(q - round(q)) / max(fwidth(q), vec2(1e-5));
        c = mix(c, vec3(1.0), (1.0 - smoothstep(0.5, 1.5, min(a.x, a.y))) * 0.35);
    }
    c *= 1.0 + (min(max(dot(n, u_sun), 0.0) / max(u_sun.y, 0.2), 1.5) - 1.0) * u_look.w * (1.0 - flatten_);
    // from here on as in the engine's SMFFragProg.glsl, with the maps that the export writes
    vec3 tt = normalize(cross(n, vec3(-1.0, 0.0, 0.0)));
    mat3 stn = mat3(cross(n, tt), tt, n);
    vec3 look = c;
    if (u_maps.x > 0.5 && px < 14.0) {
        float e = max(1.5, px), r = relief(b, p);
        float rx = relief(b, p + vec2(e, 0.0)), rz = relief(b, p + vec2(0.0, e));
        if (v.x > 0.0) {
            r = mix(r, 3.0 + 5.0 * v.y, v.x);
            rx = mix(rx, 3.0 + 5.0 * vein(p + vec2(e, 0.0), away.x).y, v.x);
            rz = mix(rz, 3.0 + 5.0 * vein(p + vec2(0.0, e), away.x).y, v.x);
        }
        vec3 m = normalize(vec3((r - rx) / e, (r - rz) / e, 1.0));
        n = normalize(mix(n, stn * m, 0.85 * (1.0 - smoothstep(7.0, 14.0, px))));
    }
    float bright = 0.0;
    if (u_maps.z > 0.5) {
        vec4 cof = b * u_dmult, s = vec4(0.0);
        for (int i = 0; i < 4; i++) s += (texture(u_detail, vec3(p * u_dscale[i], float(i))) * 2.0 - 1.0) * cof[i];
        s.y = max(s.y, 0.01);
        bright = clamp(s.a, -1.0, 1.0);
        n = normalize(mix(n, normalize(stn * s.xyz), min(1.0, dot(cof, vec4(1.0)))));
    }
    vec3 light = (u_ambient + u_suncol * 0.85 * clamp(dot(n, u_sun), 0.0, 1.0)) * 0.8235;
    c = (c + bright) * light;
    float gloss = near.z * 255.0 / 128.0;
    if (u_maps.y > 0.5 || gloss > 1.02) {
        vec3 h = normalize(u_sun + normalize(u_eye - v_pos));
        vec4 s = vec4(0.0, 0.0, 0.0, 0.5);
        if (u_maps.y > 0.5) s = vec4(mix(look, vec3(1.0), 0.5) * dot(b, vec4(0.03, 0.05, 0.12, 0.05)) * (0.6 + 0.8 * d.z), 0.5 + 0.25 * b.z);
        s = mix(s, vec4(0.55, 0.57, 0.62, 0.7) * (0.5 + 0.5 * v.y), v.x);
        if (gloss <= 1.0) s.rgb *= gloss; else s += max(vec4(0.8, 0.8, 0.8, 0.9) - s, 0.0) * min(gloss - 1.0, 1.0);
        c += s.rgb * u_suncol * 0.55 * pow(clamp(dot(h, n), 0.001, 1.0), s.a * 16.0);
    }
    c = mix(max(c, 0.0), look, flatten_);
    if (u_liquid.x > 0.5 && v_pos.y < u_liquid.y) {
        float deep = u_liquid.y - v_pos.y;
        if (u_liquid.w < 0.5) c = mix(c, u_wcol * 0.55, 1.0 - exp(-deep * (0.008 + 0.018 * u_liquid.z)));
    }
    if (v_wall > 0.0) c = mix(vec3(0.085, 0.10, 0.11), vec3(0.15, 0.17, 0.18), 1.0 - v_wall);
    float dist = length(v_pos - u_eye);
    c = mix(c, u_fogcol, smoothstep(u_fog.x, u_fog.y, dist) * 0.5);
    o = vec4(c, 1.0);
}"#;

const WATER_VS: &str = r#"
in vec3 a_pos;
uniform mat4 u_mvp; uniform vec2 u_size; uniform float u_level;
out vec3 v_pos;
void main() { v_pos = vec3(a_pos.x * u_size.x, u_level, a_pos.y * u_size.y); gl_Position = u_mvp * vec4(v_pos, 1.0); }"#;
const WATER_FS: &str = r#"
in vec3 v_pos;
uniform vec3 u_col, u_eye, u_sun, u_sky; uniform float u_alpha, u_lava, u_time;
out vec4 o;
#INCLUDE
void main() {
    vec2 p = v_pos.xz;
    if (u_lava > 0.5) {
        float n = fbm(p / 170.0 + u_time * 0.03, 4), v = 1.0 - abs(2.0 * fbm(p / 90.0 - u_time * 0.02 + n, 3) - 1.0) * 2.4;
        o = vec4(mix(vec3(0.20, 0.05, 0.02), vec3(1.0, 0.45, 0.10), smoothstep(0.2, 0.9, v)), 1.0);
        return;
    }
    vec2 e = vec2(4.0, 0.0);
    float a = fbm(p / 46.0 + u_time * 0.12, 3), bx = fbm((p + e.xy) / 46.0 + u_time * 0.12, 3), bz = fbm((p + e.yx) / 46.0 + u_time * 0.12, 3);
    vec3 n = normalize(vec3((a - bx) * 0.55, 1.0, (a - bz) * 0.55)), v = normalize(u_eye - v_pos);
    float f = pow(1.0 - max(dot(n, v), 0.0), 4.0), s = pow(max(dot(reflect(-u_sun, n), v), 0.0), 140.0) * clamp(5000.0 / length(u_eye - v_pos), 0.0, 1.0);
    o = vec4(mix(u_col, u_sky, f * 0.7) + s * 0.35, clamp(u_alpha * 0.55 + 0.15 + f * 0.4 + s * 0.4, 0.0, 0.97));
}"#;

const MODEL_VS: &str = r#"
in vec3 a_pos; in vec3 a_nor; in vec2 a_uv; in vec4 i_pos; in vec2 i_rot;
uniform mat4 u_mvp;
out vec3 v_nor; out vec2 v_uv; out float v_mark;
void main() {
    float s = sin(i_rot.x), c = cos(i_rot.x);
    mat3 r = mat3(c, 0.0, -s, 0.0, 1.0, 0.0, s, 0.0, c);
    v_nor = r * a_nor; v_uv = a_uv; v_mark = i_rot.y;
    gl_Position = u_mvp * vec4(r * a_pos * i_pos.w + i_pos.xyz, 1.0);
}"#;
const MODEL_FS: &str = r#"
in vec3 v_nor; in vec2 v_uv; in float v_mark;
uniform sampler2D u_skin; uniform vec3 u_sun, u_suncol, u_ambient;
out vec4 o;
void main() {
    vec4 t = texture(u_skin, v_uv);
    if (t.a < 0.5) discard;
    vec3 n = normalize(v_nor);
    vec3 c = t.rgb * (u_ambient * (0.8 + 0.4 * n.y) + u_suncol * 0.9 * max(dot(n, u_sun), 0.0) + 0.05);
    o = vec4(mix(c, vec3(1.0, 0.54, 0.24), v_mark * 0.55), 1.0);
}"#;

const SKY_VS: &str = "in vec3 a_pos; out float v_y; void main() { v_y = a_pos.y; gl_Position = vec4(a_pos.xy * 2.0 - 1.0, 0.999, 1.0); }";
const SKY_FS: &str = "in float v_y; uniform vec3 u_a, u_b; out vec4 o; void main() { vec3 low = vec3(0.065, 0.075, 0.085); o = vec4(mix(mix(low, u_a, smoothstep(0.15, 0.75, v_y)), u_b, smoothstep(0.7, 1.0, v_y)), 1.0); }";

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub target: Vec2,
    pub dist: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub top: bool,
}

impl Camera {
    pub fn home(size: Vec2, top: bool) -> Self {
        Camera { target: size * vec2(0.5, if top { 0.5 } else { 0.54 }), dist: size.max_element() * 1.12, yaw: 0.0, pitch: 0.92, top }
    }
    pub fn eye(&self, ground: f32) -> Vec3 {
        let f = self.forward();
        vec3(self.target.x, ground, self.target.y) - f * self.dist
    }
    pub fn forward(&self) -> Vec3 {
        if self.top {
            return vec3(0.0, -1.0, 0.0);
        }
        vec3(self.yaw.sin() * self.pitch.cos(), -self.pitch.sin(), -self.yaw.cos() * self.pitch.cos())
    }
    pub fn matrix(&self, ground: f32, aspect: f32) -> Mat4 {
        let up = if self.top { vec3(0.0, 0.0, -1.0) } else { Vec3::Y };
        let eye = self.eye(ground);
        let look = view::look_to_mat4(eye, self.forward(), up);
        let proj = if self.top {
            let h = self.dist * 0.47;
            opengl::orthographic(-h * aspect, h * aspect, -h, h, -20000.0, self.dist + 20000.0)
        } else {
            opengl::perspective(0.82, aspect, (self.dist * 0.02).clamp(4.0, 200.0), self.dist * 4.0 + 20000.0)
        };
        proj * look
    }
}

#[derive(Clone, Default)]
pub struct Show {
    pub path: bool,
    pub types: bool,
    pub grass: bool,
    pub contour: bool,
    pub grid: bool,
    pub water: bool,
    pub features: bool,
    /// Units and buildings placed to judge sizes.
    pub scale: bool,
    pub reclaim: bool,
    pub metal: bool,
    pub starts: bool,
}

/// What one frame needs; cheap to copy into the paint callback.
#[derive(Clone)]
pub struct Frame {
    pub mvp: Mat4,
    pub eye: Vec3,
    pub show: Show,
    pub env: Env,
    pub look: Look,
    pub types: Vec<[u8; 3]>,
    pub size: Vec2,
    pub base: f32,
    pub time: f32,
    pub liquid: f32,
    /// Which maps the export writes: normal, specular, detail normals.
    pub maps: [bool; 3],
}

struct Gpu {
    vao: glow::VertexArray,
    count: i32,
}

struct Kind {
    gpu: Gpu,
    inst: glow::Buffer,
    n: i32,
    skin: glow::Texture,
}

pub struct Renderer {
    terrain: glow::Program,
    water: glow::Program,
    model: glow::Program,
    sky: glow::Program,
    grids: Vec<(Gpu, usize)>,
    quad: Gpu,
    tex: [glow::Texture; 8],
    dims: (usize, usize),
    kinds: HashMap<String, Kind>,
    has_diffuse: bool,
    has_tile: [f32; 4],
}

fn bytes<T: bytemuck::Pod>(v: &[T]) -> &[u8] {
    bytemuck::cast_slice(v)
}

unsafe fn program(gl: &glow::Context, vs: &str, fs: &str) -> Result<glow::Program, String> {
    unsafe {
        let head = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330\n" };
        let p = gl.create_program()?;
        for (i, n) in ["a_pos", "a_nor", "a_uv", "i_pos", "i_rot"].iter().enumerate() {
            gl.bind_attrib_location(p, i as u32, n);
        }
        for (k, s) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
            let sh = gl.create_shader(k)?;
            gl.shader_source(sh, &format!("{head}{}", s.replace("#INCLUDE", include_str!("terrain.glsl"))));
            gl.compile_shader(sh);
            if !gl.get_shader_compile_status(sh) {
                return Err(gl.get_shader_info_log(sh));
            }
            gl.attach_shader(p, sh);
            gl.delete_shader(sh);
        }
        gl.link_program(p);
        if gl.get_program_link_status(p) { Ok(p) } else { Err(gl.get_program_info_log(p)) }
    }
}

unsafe fn upload(gl: &glow::Context, v: &[f32], i: &[u32]) -> Gpu {
    unsafe {
        let vao = gl.create_vertex_array().unwrap();
        gl.bind_vertex_array(Some(vao));
        let b = gl.create_buffer().unwrap();
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(v), glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
        let e = gl.create_buffer().unwrap();
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(e));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(i), glow::STATIC_DRAW);
        gl.bind_vertex_array(None);
        Gpu { vao, count: i.len() as i32 }
    }
}

/// A chunk grid with a skirt that hides the cracks between levels of detail.
fn grid(n: usize) -> (Vec<f32>, Vec<u32>) {
    let w = n + 1;
    let mut v: Vec<f32> = (0..w * w).flat_map(|i| [(i % w) as f32, (i / w) as f32, 0.0]).collect();
    let mut t = vec![];
    for y in 0..n {
        for x in 0..n {
            let a = (y * w + x) as u32;
            let b = a + w as u32;
            t.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    let ring: Vec<usize> = (0..n).chain((0..n).map(|i| i * w + n)).chain((0..n).map(|i| n * w + n - i)).chain((0..n).map(|i| (n - i) * w)).collect();
    let base = (w * w) as u32;
    for &k in &ring {
        v.extend([(k % w) as f32, (k / w) as f32, 1.0]);
    }
    let m = ring.len();
    for i in 0..m {
        let j = (i + 1) % m;
        let (a, b, c, d) = (ring[i] as u32, ring[j] as u32, base + i as u32, base + j as u32);
        t.extend([a, b, c, b, d, c]);
    }
    (v, t)
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let grids = [64usize, 32, 16, 8].iter().map(|n| { let (v, i) = grid(*n); (upload(gl, &v, &i), CHUNK / n) }).collect();
            let tex: [glow::Texture; 8] = std::array::from_fn(|_| gl.create_texture().unwrap());
            Self::details(gl, tex[6]);
            let quad = upload(gl, &[0., 0., 0., 1., 0., 0., 0., 1., 0., 1., 1., 0.], &[0, 2, 1, 1, 2, 3]);
            Ok(Renderer {
                terrain: program(gl, TERRAIN_VS, TERRAIN_FS)?,
                water: program(gl, WATER_VS, WATER_FS)?,
                model: program(gl, MODEL_VS, MODEL_FS)?,
                sky: program(gl, SKY_VS, SKY_FS)?,
                grids,
                quad,
                tex,
                dims: (0, 0),
                kinds: HashMap::new(),
                has_diffuse: false,
                has_tile: [0.0; 4],
            })
        }
    }

    /// The detail normal textures that every export carries.
    unsafe fn details(gl: &glow::Context, t: glow::Texture) {
        const S: usize = 512;
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(t));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let all: Vec<u8> = (0..4).flat_map(|i| crate::bake::detail_normal(i, S)).collect();
            gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, 0, glow::RGBA8 as i32, S as i32, S as i32, 4, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&all)));
            gl.generate_mipmap(glow::TEXTURE_2D_ARRAY);
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::REPEAT), (glow::TEXTURE_WRAP_T, glow::REPEAT)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, k, v as i32);
            }
        }
    }

    unsafe fn image(gl: &glow::Context, t: glow::Texture, ifmt: u32, w: usize, h: usize, fmt: u32, ty: u32, linear: bool, data: Option<&[u8]>) {
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            let f = if linear { glow::LINEAR } else { glow::NEAREST } as i32;
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, f);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, f);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, ifmt as i32, w as i32, h as i32, 0, fmt, ty, glow::PixelUnpackData::Slice(data));
        }
    }

    /// Brings the ground textures up to date inside `area` (or completely).
    pub fn sync_ground(&mut self, gl: &glow::Context, doc: &Doc, area: Option<Rows>) {
        let (mx, mz) = (doc.mx(), doc.mz());
        unsafe {
            let full = self.dims != (mx, mz) || area.is_none();
            if self.dims != (mx, mz) {
                self.dims = (mx, mz);
                Self::image(gl, self.tex[0], glow::R32F, mx + 1, mz + 1, glow::RED, glow::FLOAT, false, None);
                Self::image(gl, self.tex[1], glow::RG16F, mx + 1, mz + 1, glow::RG, glow::FLOAT, true, None);
                Self::image(gl, self.tex[2], glow::RGBA8, mx, mz, glow::RGBA, glow::UNSIGNED_BYTE, true, None);
                Self::image(gl, self.tex[3], glow::RGBA8, mx / 2, mz / 2, glow::RGBA, glow::UNSIGNED_BYTE, false, None);
            }
            let a = if full { Rows { x0: 0, z0: 0, x1: mx + 1, z1: mz + 1 } } else { area.unwrap() };
            let a = Rows { x0: a.x0.saturating_sub(2), z0: a.z0.saturating_sub(2), x1: (a.x1 + 2).min(mx + 1), z1: (a.z1 + 2).min(mz + 1) };
            if a.x1 <= a.x0 || a.z1 <= a.z0 {
                return;
            }
            let (w, h) = (a.x1 - a.x0, a.z1 - a.z0);
            let row = mx + 1;
            let hs: Vec<f32> = (a.z0..a.z1).flat_map(|z| doc.h[z * row + a.x0..z * row + a.x1].iter().copied()).collect();
            let sl: Vec<[f32; 2]> = (0..w * h)
                .into_par_iter()
                .map(|i| {
                    let (x, z) = (a.x0 + i % w, a.z0 + i / w);
                    let d = |p: usize, q: usize, n: usize| (doc.h[q] - doc.h[p]) / (SQ * n.max(1) as f32);
                    let (xl, xr, zl, zr) = (x.saturating_sub(1), (x + 1).min(mx), z.saturating_sub(1), (z + 1).min(mz));
                    [d(z * row + xl, z * row + xr, xr - xl), d(zl * row + x, zr * row + x, zr - zl)]
                })
                .collect();
            let sub = |t, x: usize, z: usize, w: usize, h: usize, f, ty, d: &[u8]| {
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, x as i32, z as i32, w as i32, h as i32, f, ty, glow::PixelUnpackData::Slice(Some(d)));
            };
            sub(self.tex[0], a.x0, a.z0, w, h, glow::RED, glow::FLOAT, bytes(&hs));
            sub(self.tex[1], a.x0, a.z0, w, h, glow::RG, glow::FLOAT, bytes(&sl));
            let (cw, ch) = (a.x1.min(mx) - a.x0, a.z1.min(mz) - a.z0);
            let ws: Vec<[u8; 4]> = (0..cw * ch).into_par_iter().map(|i| doc.weights_at(a.x0 + i % cw, a.z0 + i / cw).map(|v| (v * 255.0 + 0.5) as u8)).collect();
            sub(self.tex[2], a.x0, a.z0, cw, ch, glow::RGBA, glow::UNSIGNED_BYTE, bytes(&ws));
        }
    }

    /// Terrain types, grass, passability (0 vehicles, 1 bots, 2 all-terrain, 3 deep water,
    /// +8 when `reach` cannot get there) and how much is hand-painted.
    pub fn sync_aux(&mut self, gl: &glow::Context, doc: &Doc, reach: &Region) {
        let (w, h) = (doc.mx() / 2, doc.mz() / 2);
        let s = doc.engine_slopes();
        let liquid = if doc.meta.env.water || doc.meta.env.lava { doc.liquid_level() - if doc.meta.env.lava { 0.0 } else { 22.0 } } else { f32::MIN };
        let px: Vec<[u8; 4]> = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, z) = (i % w, i / w);
                let y = doc.h[(z * 2 + 1) * (doc.mx() + 1) + x * 2 + 1];
                let k = if s[i] > crate::check::BOT { 2 } else if s[i] > crate::check::VEHICLE { 1 } else if y < liquid { 3 } else { 0 };
                let far = if reach.count > 0 && !reach.cells[i] { 8 } else { 0 };
                let p = doc.paint[z * 2 * doc.mx() + x * 2];
                [doc.types[i], doc.grass[z / 2 * (w / 2) + x / 2], k + far, p.iter().fold(0u8, |a, b| a.saturating_add(*b))]
            })
            .collect();
        unsafe { Self::image(gl, self.tex[3], glow::RGBA8, w, h, glow::RGBA, glow::UNSIGNED_BYTE, false, Some(bytes(&px))) }
        self.sync_near(gl, doc);
    }

    /// Distance to the metal spots and vents, and the painted shine.
    pub fn sync_near(&mut self, gl: &glow::Context, doc: &Doc) {
        let (w, h) = (doc.mx() / 2, doc.mz() / 2);
        let mut px: Vec<[u8; 4]> = doc.gloss.iter().map(|g| [255, 255, *g, 0]).collect();
        for (k, list) in [crate::bake::bare_spots(doc), doc.meta.geos.clone()].iter().enumerate() {
            for p in list {
                let (x0, z0, x1, z1) = crate::terrain::cells(*p, 96.0, 16.0, w, h);
                for z in z0..z1 {
                    for x in x0..x1 {
                        let d = ((vec2(x as f32, z as f32) + 0.5) * 16.0).distance(*p) / 96.0 * 255.0;
                        let o = &mut px[z * w + x][k];
                        *o = (*o).min(d as u8);
                    }
                }
            }
        }
        unsafe { Self::image(gl, self.tex[7], glow::RGBA8, w, h, glow::RGBA, glow::UNSIGNED_BYTE, true, Some(bytes(&px))) }
    }

    pub fn sync_assets(&mut self, gl: &glow::Context, doc: &Doc) {
        unsafe {
            self.has_diffuse = doc.assets.diffuse.is_some();
            if let Some(d) = &doc.assets.diffuse {
                let max = (gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) as u32).min(8192);
                let k = (d.width().max(d.height()) as f32 / max as f32).max(1.0);
                let (w, h) = ((d.width() as f32 / k) as u32, (d.height() as f32 / k) as u32);
                let small;
                let raw = if k > 1.0 { small = image::imageops::thumbnail(&**d, w, h); small.as_raw() } else { d.as_raw() };
                Self::image(gl, self.tex[4], glow::RGB8, w as usize, h as usize, glow::RGB, glow::UNSIGNED_BYTE, true, Some(raw));
                gl.generate_mipmap(glow::TEXTURE_2D);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
            } else {
                Self::image(gl, self.tex[4], glow::RGB8, 1, 1, glow::RGB, glow::UNSIGNED_BYTE, true, Some(&[90, 90, 90]));
            }
            const S: u32 = 512;
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.tex[5]));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, 0, glow::RGB8 as i32, S as i32, S as i32, 4, 0, glow::RGB, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            for (i, l) in doc.assets.layers.iter().enumerate() {
                self.has_tile[i] = l.is_some() as u8 as f32;
                let img = match l {
                    Some(l) => image::imageops::resize(&**l, S, S, image::imageops::FilterType::Triangle),
                    None => image::RgbImage::new(S, S),
                };
                gl.tex_sub_image_3d(glow::TEXTURE_2D_ARRAY, 0, 0, 0, i as i32, S as i32, S as i32, 1, glow::RGB, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(img.as_raw())));
            }
            gl.generate_mipmap(glow::TEXTURE_2D_ARRAY);
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::REPEAT), (glow::TEXTURE_WRAP_T, glow::REPEAT)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, k, v as i32);
            }
        }
        // imported models may have changed under the same name
        self.clear_kinds(gl);
    }

    fn clear_kinds(&mut self, gl: &glow::Context) {
        for (_, k) in self.kinds.drain() {
            unsafe {
                gl.delete_vertex_array(k.gpu.vao);
                gl.delete_buffer(k.inst);
                gl.delete_texture(k.skin);
            }
        }
    }

    pub fn sync_features(&mut self, gl: &glow::Context, doc: &Doc, marked: &dyn Fn(usize) -> bool) {
        let mut by: HashMap<&str, Vec<[f32; 6]>> = HashMap::new();
        for (i, f) in doc.meta.features.iter().enumerate() {
            by.entry(&f.name).or_default().push([f.p.x, doc.height(f.p), f.p.y, f.scale, f.rot, marked(i) as u8 as f32]);
        }
        self.kinds.values_mut().for_each(|k| k.n = 0);
        for (name, v) in by {
            if !self.kinds.contains_key(name) {
                let m = models::from_pack(&doc.assets.pack, name).unwrap_or_else(|| stand_in(name));
                let k = unsafe { self.kind(gl, &m) };
                self.kinds.insert(name.to_string(), k);
            }
            let k = self.kinds.get_mut(name).unwrap();
            k.n = v.len() as i32;
            unsafe {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(k.inst));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&v), glow::DYNAMIC_DRAW);
            }
        }
    }

    unsafe fn kind(&self, gl: &glow::Context, m: &Model) -> Kind {
        unsafe {
            let vao = gl.create_vertex_array().unwrap();
            gl.bind_vertex_array(Some(vao));
            let b = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&m.mesh.v), glow::STATIC_DRAW);
            for (i, (n, o)) in [(3, 0), (3, 12), (2, 24)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, n, glow::FLOAT, false, size_of::<Vertex>() as i32, o);
            }
            let inst = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(inst));
            for (i, (n, o)) in [(4, 0), (2, 16)].into_iter().enumerate() {
                gl.enable_vertex_attrib_array(3 + i as u32);
                gl.vertex_attrib_pointer_f32(3 + i as u32, n, glow::FLOAT, false, 24, o);
                gl.vertex_attrib_divisor(3 + i as u32, 1);
            }
            let e = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(e));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&m.mesh.i), glow::STATIC_DRAW);
            gl.bind_vertex_array(None);
            let skin = gl.create_texture().unwrap();
            let img = m.skin.clone().unwrap_or_else(|| image::RgbaImage::from_pixel(1, 1, image::Rgba([150, 146, 138, 255])));
            Self::image(gl, skin, glow::RGBA8, img.width() as usize, img.height() as usize, glow::RGBA, glow::UNSIGNED_BYTE, true, Some(img.as_raw()));
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
            for k in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, glow::REPEAT as i32);
            }
            Kind { gpu: Gpu { vao, count: m.mesh.i.len() as i32 }, inst, n: 0, skin }
        }
    }

    /// Paints a frame into a picture instead of the window.
    pub fn shot(&self, gl: &glow::Context, f: &Frame, w: u32, h: u32) -> Option<image::RgbImage> {
        unsafe {
            let fbo = gl.create_framebuffer().ok()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            let parts = [(glow::RGBA8, glow::COLOR_ATTACHMENT0), (glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)].map(|(format, at)| {
                let b = gl.create_renderbuffer().ok();
                gl.bind_renderbuffer(glow::RENDERBUFFER, b);
                gl.renderbuffer_storage(glow::RENDERBUFFER, format, w as i32, h as i32);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, at, glow::RENDERBUFFER, b);
                b
            });
            let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            let mut px = vec![0u8; (w * h * 4) as usize];
            if ok {
                gl.disable(glow::SCISSOR_TEST);
                gl.viewport(0, 0, w as i32, h as i32);
                self.paint(gl, f);
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            parts.into_iter().flatten().for_each(|b| gl.delete_renderbuffer(b));
            gl.delete_framebuffer(fbo);
            // the first row read is the lowest one
            let rgb = px.chunks_exact((w * 4) as usize).rev().flat_map(|r| r.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]])).collect();
            ok.then(|| image::RgbImage::from_raw(w, h, rgb)).flatten()
        }
    }

    pub fn paint(&self, gl: &glow::Context, f: &Frame) {
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.depth_func(glow::LEQUAL);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            let e = &f.env;
            let sun = e.sun_dir();
            let fog = Vec3::from_array(e.fog_color) * 0.42;
            let sky = Vec3::from_array(e.sky_color) * 0.30;
            let u3 = |p, n: &str, v: Vec3| gl.uniform_3_f32(gl.get_uniform_location(p, n).as_ref(), v.x, v.y, v.z);
            let u1 = |p, n: &str, v: f32| gl.uniform_1_f32(gl.get_uniform_location(p, n).as_ref(), v);
            let u4 = |p, n: &str, v: [f32; 4]| gl.uniform_4_f32(gl.get_uniform_location(p, n).as_ref(), v[0], v[1], v[2], v[3]);
            let mvp = |p| gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(p, "u_mvp").as_ref(), false, &f.mvp.to_cols_array());
            let draw = |g: &Gpu| {
                gl.bind_vertex_array(Some(g.vao));
                gl.draw_elements(glow::TRIANGLES, g.count, glow::UNSIGNED_INT, 0);
            };
            // sky
            gl.use_program(Some(self.sky));
            u3(self.sky, "u_a", fog);
            u3(self.sky, "u_b", sky);
            gl.depth_mask(false);
            draw(&self.quad);
            gl.depth_mask(true);
            // ground
            let p = self.terrain;
            gl.use_program(Some(p));
            mvp(p);
            for (i, n) in ["u_height", "u_slope", "u_weight", "u_aux", "u_diffuse", "u_tiles", "u_detail", "u_near"].iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + i as u32);
                gl.bind_texture(if i == 5 || i == 6 { glow::TEXTURE_2D_ARRAY } else { glow::TEXTURE_2D }, Some(self.tex[i]));
                gl.uniform_1_i32(gl.get_uniform_location(p, n).as_ref(), i as i32);
            }
            gl.uniform_2_i32(gl.get_uniform_location(p, "u_squares").as_ref(), self.dims.0 as i32, self.dims.1 as i32);
            gl.uniform_2_f32(gl.get_uniform_location(p, "u_size").as_ref(), f.size.x, f.size.y);
            let rgb = |c: [u8; 3]| c.map(|v| v as f32 / 255.0);
            let a: Vec<f32> = f.look.layers.iter().flat_map(|l| rgb(l.color)).collect();
            let b: Vec<f32> = f.look.layers.iter().flat_map(|l| rgb(l.alt)).collect();
            let t: Vec<f32> = (0..8).flat_map(|i| rgb(f.types.get(i).copied().unwrap_or([90; 3]))).collect();
            gl.uniform_3_f32_slice(gl.get_uniform_location(p, "u_ca").as_ref(), &a);
            gl.uniform_3_f32_slice(gl.get_uniform_location(p, "u_cb").as_ref(), &b);
            gl.uniform_3_f32_slice(gl.get_uniform_location(p, "u_types").as_ref(), &t);
            u4(p, "u_has_tile", self.has_tile);
            u4(p, "u_dscale", std::array::from_fn(|i| f.look.layers[i].scale));
            u4(p, "u_dmult", std::array::from_fn(|i| f.look.layers[i].detail));
            u3(p, "u_maps", Vec3::from_array(f.maps.map(|b| b as u8 as f32)));
            gl.uniform_2_f32(gl.get_uniform_location(p, "u_marks").as_ref(), f.look.marks, f.look.veins.clamp(0.0, 1.0));
            u4(p, "u_tile", std::array::from_fn(|i| f.look.layers[i].tile.max(8.0)));
            u4(p, "u_look", [f.look.variation, f.look.topolines, f.look.topo_step.max(1.0), f.look.shade]);
            let on = |b: bool| b as u8 as f32;
            u4(p, "u_show", [on(f.show.path), on(f.show.types), on(f.show.grass), on(f.show.contour)]);
            u4(p, "u_show2", [0.0, on(self.has_diffuse), on(f.show.grid), 0.0]);
            let liquid = f.show.water && (e.water || e.lava);
            u4(p, "u_liquid", [on(liquid), f.liquid, e.water_alpha, on(e.lava)]);
            u3(p, "u_wcol", e.water_color.into());
            u3(p, "u_sun", sun);
            u3(p, "u_suncol", e.sun_color.into());
            u3(p, "u_ambient", e.ambient.into());
            u3(p, "u_eye", f.eye);
            u3(p, "u_fogcol", fog);
            let far = f.size.length() * 1.6;
            gl.uniform_2_f32(gl.get_uniform_location(p, "u_fog").as_ref(), e.fog_start * far, (e.fog_end * far).max(e.fog_start * far + 1.0));
            u1(p, "u_base", f.base);
            let (lo, ls, lk) = (gl.get_uniform_location(p, "u_origin"), gl.get_uniform_location(p, "u_step"), gl.get_uniform_location(p, "u_skirt"));
            for cz in 0..self.dims.1 / CHUNK {
                for cx in 0..self.dims.0 / CHUNK {
                    let o = vec2((cx * CHUNK) as f32, (cz * CHUNK) as f32);
                    let mid = (o + CHUNK as f32 / 2.0) * SQ;
                    let d = vec3(mid.x, 0.0, mid.y).distance(f.eye);
                    let lod = if d < 3600.0 { 0 } else if d < 8000.0 { 1 } else if d < 17000.0 { 2 } else { 3 };
                    let (g, step) = &self.grids[lod];
                    gl.uniform_2_f32(lo.as_ref(), o.x, o.y);
                    gl.uniform_1_f32(ls.as_ref(), *step as f32);
                    gl.uniform_1_f32(lk.as_ref(), 12.0 * *step as f32);
                    draw(g);
                }
            }
            // features
            if f.show.features || f.show.scale {
                let p = self.model;
                gl.use_program(Some(p));
                mvp(p);
                u3(p, "u_sun", sun);
                u3(p, "u_suncol", e.sun_color.into());
                u3(p, "u_ambient", e.ambient.into());
                gl.active_texture(glow::TEXTURE0);
                gl.uniform_1_i32(gl.get_uniform_location(p, "u_skin").as_ref(), 0);
                for (_, k) in self.kinds.iter().filter(|(n, k)| k.n > 0 && if crate::scale::is(n) { f.show.scale } else { f.show.features }) {
                    gl.bind_texture(glow::TEXTURE_2D, Some(k.skin));
                    gl.bind_vertex_array(Some(k.gpu.vao));
                    gl.draw_elements_instanced(glow::TRIANGLES, k.gpu.count, glow::UNSIGNED_INT, 0, k.n);
                }
            }
            if liquid {
                let p = self.water;
                gl.use_program(Some(p));
                mvp(p);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                gl.uniform_2_f32(gl.get_uniform_location(p, "u_size").as_ref(), f.size.x, f.size.y);
                u1(p, "u_level", f.liquid);
                u1(p, "u_alpha", e.water_alpha);
                u1(p, "u_lava", on(e.lava));
                u1(p, "u_time", f.time);
                u3(p, "u_col", e.water_color.into());
                u3(p, "u_sky", Vec3::from_array(e.sky_color));
                u3(p, "u_sun", sun);
                u3(p, "u_eye", f.eye);
                draw(&self.quad);
            }
            gl.bind_vertex_array(None);
            gl.active_texture(glow::TEXTURE0);
            gl.disable(glow::DEPTH_TEST);
        }
    }
}

// ---------------------------------------------------------------- stand-ins

/// Simple shapes for models that live in the game, not in the map.
pub fn stand_in(name: &str) -> Model {
    let n: usize = name.trim_start_matches(|c: char| !c.is_ascii_digit()).rsplit('_').next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let last = name.chars().last().and_then(|c| c.to_digit(10)).unwrap_or(1) as f32;
    let mut m = Mesh::default();
    let color = match crate::terrain::feature_kind(name) {
        0 => {
            let h = [34.0, 50.0, 68.0, 90.0][n % 4];
            cone(&mut m, 0.0, h * 0.16, h * 0.035, h * 0.035, 6);
            for (y, r, t) in [(0.14, 0.24, 0.62), (0.40, 0.19, 0.84), (0.66, 0.13, 1.0)] {
                cone(&mut m, y * h, t * h, r * h, 0.0, 9);
            }
            [66, 98, 56]
        }
        1 => {
            let r = 7.0 + n as f32 * 1.15;
            cone(&mut m, -r * 0.3, r * 0.45, r, r * 0.86, 7);
            cone(&mut m, r * 0.45, r * 0.95, r * 0.86, r * 0.34, 7);
            cone(&mut m, r * 0.95, r * 1.0, r * 0.34, 0.0, 7);
            for v in &mut m.v {
                let k = 1.0 + 0.34 * crate::noise::vnoise(v.p[0] * 0.13 + n as f32, v.p[2] * 0.13 + v.p[1] * 0.05);
                v.p = [v.p[0] * k, v.p[1], v.p[2] * (2.0 - k)];
            }
            [142, 136, 126]
        }
        2 => {
            let h = [16.0, 28.0, 46.0][(last as usize).clamp(1, 3) - 1];
            cone(&mut m, 0.0, h * 0.7, h * 0.13, h * 0.20, 6);
            cone(&mut m, h * 0.7, h, h * 0.20, 0.0, 6);
            crystal_color(name)
        }
        _ => {
            cone(&mut m, 0.0, 26.0, 12.0, 12.0, 4);
            cone(&mut m, 26.0, 27.0, 12.0, 0.0, 4);
            [176, 170, 160]
        }
    };
    Model { mesh: m, skin: Some(image::RgbaImage::from_pixel(1, 1, image::Rgba([color[0], color[1], color[2], 255]))) }
}

pub fn crystal_color(name: &str) -> [u8; 3] {
    let t = [("violet", [155, 107, 214]), ("blue", [76, 134, 224]), ("green", [79, 184, 114]), ("lime", [166, 212, 74]), ("obsidian", [59, 63, 82]), ("quartz", [221, 227, 234]), ("orange", [240, 154, 62]), ("red", [219, 75, 75]), ("teal", [60, 184, 174]), ("team", [201, 206, 214])];
    t.iter().find(|t| name.contains(t.0)).map_or([127, 212, 232], |t| t.1)
}

fn cone(m: &mut Mesh, y0: f32, y1: f32, r0: f32, r1: f32, n: usize) {
    for i in 0..n {
        let a = |k: usize| std::f32::consts::TAU * k as f32 / n as f32;
        let at = |k, r: f32, y| vec3(f32::cos(a(k)) * r, y, f32::sin(a(k)) * r);
        let q = [at(i, r0, y0), at(i + 1, r0, y0), at(i + 1, r1, y1), at(i, r1, y1)];
        let mid = (a(i) + a(i + 1)) / 2.0;
        let s = vec3(mid.cos() * (y1 - y0), r0 - r1, mid.sin() * (y1 - y0)).normalize_or(Vec3::Y);
        let b = m.v.len() as u32;
        m.v.extend(q.map(|p| Vertex { p: p.into(), n: s.into(), uv: [0.5; 2] }));
        m.i.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
}
