uint hsh(ivec2 p) {
    uint n = uint(p.x) * 374761393u + uint(p.y) * 668265263u;
    n = (n ^ (n >> 13)) * 1274126177u;
    return n ^ (n >> 16);
}
float h2(ivec2 p) { return float(hsh(p)) / 4294967295.0; }
float vnoise(vec2 x) {
    vec2 f = floor(x); ivec2 i = ivec2(f); vec2 u = x - f; u = u * u * (3.0 - 2.0 * u);
    float a = h2(i), b = h2(i + ivec2(1, 0)), c = h2(i + ivec2(0, 1)), d = h2(i + ivec2(1, 1));
    return a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y;
}
float fbm(vec2 p, int o) {
    float a = 0.5, s = 0.0, t = 0.0;
    for (int k = 0; k < o; k++) {
        s += a * vnoise(p); t += a; a *= 0.5;
        p = vec2(1.6 * p.x + 1.2 * p.y + 17.3, -1.2 * p.x + 1.6 * p.y + 9.1);
    }
    return s / t;
}
vec4 material(vec2 p) {
    float n2 = fbm(p / 14.0, 2), n3 = vnoise(p / 2.5), peb = vnoise(p / 5.0 + vec2(7.0, 0.0));
    float rid = 1.0 - abs(2.0 * fbm(p / 30.0 + vec2(50.0, 0.0), 3) - 1.0) * 1.8;
    float dune = 0.5 + 0.5 * sin(p.x * 0.10 + p.y * 0.16 + fbm(p / 60.0, 2) * 9.0);
    return vec4(0.55 * n2 + 0.45 * n3, 0.35 * n2 + 0.65 * peb, 0.75 * rid + 0.25 * n3, 0.35 * dune + 0.4 * n2 + 0.25 * n3);
}
vec4 blendw(vec4 w, vec4 d) {
    vec4 b = mix(vec4(0.0), w + 0.16 * (d - 0.5) * min(w * 4.0, 1.0), step(0.004, w));
    float m = max(max(b.x, b.y), max(b.z, b.w)) - 0.6;
    vec4 c = max(b - m, 0.0);
    return c / max(dot(c, vec4(1.0)), 1e-4);
}
float tone(vec2 p, float big, float variation) {
    return smoothstep(0.25, 0.75, big + 0.25 * (fbm(p / 45.0, 2) - 0.5)) * min(variation * 1.5, 1.0);
}
float relief(vec4 b, vec2 p) {
    float n2 = fbm(p / 14.0, 2), rid = 1.0 - abs(2.0 * fbm(p / 30.0 + vec2(50.0, 0.0), 3) - 1.0) * 1.8;
    float dune = 0.5 + 0.5 * sin(p.x * 0.10 + p.y * 0.16 + fbm(p / 60.0, 2) * 9.0);
    return dot(b, vec4(1.2 * n2, 2.2 * n2, 3.0 * rid, 0.35 * dune + 0.4 * n2));
}
vec2 vein(vec2 p, float d) {
    if (d > 64.0) return vec2(0.0);
    float edge = d + (fbm(p / 15.0 + vec2(3.0, 0.0), 3) - 0.5) * 52.0;
    float r = 1.0 - abs(2.0 * fbm(p / vec2(12.0, 7.0) + vec2(20.0, 0.0), 3) - 1.0) * 1.9;
    return vec2(1.0 - smoothstep(27.0, 33.0, edge), clamp(r, 0.0, 1.0));
}
vec3 metal(float k, float r) {
    return mix(vec3(0.25, 0.27, 0.31), vec3(0.74, 0.77, 0.83), smoothstep(0.05, 0.85, r)) * (0.45 + 0.55 * k);
}
