// SPDX-License-Identifier: MPL-2.0
// Discrete scene transitions. Coordinates refer to the logical canvas, even
// for letterboxed and high-DPI targets. Sample both retained images as bytes.
struct Clock {
    kind_progress: vec4<f32>,
    pattern: vec4<f32>,
    step: vec4<f32>,
    reserved: vec4<f32>,
    seed: vec4<f32>,
};
@group(0) @binding(2) var incoming: texture_2d<f32>;
@group(0) @binding(4) var outgoing: texture_2d<f32>;
@group(0) @binding(6) var rule: texture_2d<f32>;
@group(0) @binding(8) var<uniform> clock: Clock;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn source(image: texture_2d<f32>, xy: vec2<i32>, size: vec2<i32>, margin: vec2<f32>, scale: f32) -> vec4<f32> {
    if any(xy < vec2<i32>(0)) || any(xy >= size) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
    return textureLoad(image, vec2<i32>((vec2<f32>(xy) + 0.5) * scale + margin), 0);
}

// A packed BGR scanline is processed in groups of eight bytes. In the upper
// half, adding the packed products discards the low-byte carry.
fn blend(a: vec4<f32>, b: vec4<f32>, weight: i32, x: i32) -> vec4<f32> {
    let w = clamp(weight, 0, 256);
    let left = vec3<i32>(round(a.rgb * 255.0)) * (256 - w);
    let right = vec3<i32>(round(b.rgb * 255.0)) * w;
    let upper = ((vec3<i32>(x * 3) + vec3<i32>(2, 1, 0)) % 8) >= vec3<i32>(4);
    let rgb = select((left + right) / 256, left / 256 + right / 256, upper);
    return vec4<f32>(vec3<f32>(rgb) / 255.0, 1.0);
}

fn byte_rule(a: vec4<f32>, b: vec4<f32>, weight: vec3<i32>) -> vec4<f32> {
    let left = vec3<i32>(round(a.rgb * 255.0)) * (vec3<i32>(255) - weight);
    let right = vec3<i32>(round(b.rgb * 255.0)) * weight;
    return vec4<f32>(vec3<f32>(left / 256 + right / 256) / 255.0, 1.0);
}

fn pair16(bytes: vec2<f32>) -> i32 {
    let v = vec2<i32>(round(bytes * 255.0));
    return v.x + v.y * 256;
}

fn star_contains(point: vec2<f32>, radius: i32, inner: i32) -> bool {
    // Fold into a 36-degree sector between one tip and the adjacent notch.
    let sector = radians(36.0);
    let ang = atan2(point.y, -point.x) - radians(f32(radius));
    let t = abs(ang - round(ang / (2.0 * sector)) * (2.0 * sector));
    let p = length(point) * vec2<f32>(cos(t), sin(t));
    let notch = f32(inner) * vec2<f32>(cos(sector), sin(sector));
    return (f32(radius) - p.x) * notch.y >= p.y * (f32(radius) - notch.x);
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let canvas = max(clock.kind_progress.zw, vec2<f32>(1.0));
    let size = vec2<i32>(canvas);
    let screen = vec2<f32>(textureDimensions(incoming));
    let scale = min(screen.x / canvas.x, screen.y / canvas.y);
    let margin = (screen - canvas * scale) * 0.5;
    let p = vec2<i32>(floor((pos.xy - margin) / scale));
    let fresh = textureLoad(incoming, vec2<i32>(pos.xy), 0);
    if clock.kind_progress.y >= 1.0 || any(p < vec2<i32>(0)) || any(p >= size) { return fresh; }
    let old = textureLoad(outgoing, vec2<i32>(pos.xy), 0);
    let mode = i32(clock.pattern.x);
    let a = i32(clock.pattern.y);
    let b = i32(clock.pattern.z);
    let frame = i32(clock.step.x);
    let center = size / 2;
    let axis = select(p.y, p.x, b != 0);
    let relative = vec2<f32>(p - center) + 0.5;
    switch mode {
        case 0: { // Parallel or staggered blinds.
            let delay = select(0, axis / a, clock.pattern.w != 0.0);
            return select(old, fresh, axis % a + delay <= frame);
        }
        case 1: {
            // Midpoint scan conversion, including both ends of each horizontal
            // span. The error accumulator at (m,n) is r² - m(m-1) - n(n-2).
            let delta = abs(p - center);
            let m = max(delta.x, delta.y);
            let n = min(delta.x, delta.y);
            let radius = min(32767, b + frame * a);
            return select(old, fresh, m * (m - 1) + n * (n - 2) <= radius * radius);
        }
        case 2: {
            let tile = p * a / size;
            let rank = pair16(textureLoad(rule, tile, 0).rg);
            return blend(old, fresh, (frame - rank) * 256 / b, p.x);
        }
        case 3: { return blend(old, fresh, b + frame * a, p.x); }
        case 4: {
            let extent = select(size.y, size.x, b != 0);
            let index = select(axis, extent - 1 - axis, axis % 2 == 1);
            return select(old, fresh, index / 2 < (frame + 1) * a);
        }
        case 5: {
            let tile = p / (2 * a);
            let local = p % (2 * a);
            let edge = max(local - vec2<i32>(a), vec2<i32>(a - 1) - local);
            return select(old, fresh, frame >= tile.x + tile.y + max(edge.x, edge.y) + b);
        }
        case 6: {
            let start = (frame + 1) * a - 288;
            if p.x < start { return fresh; }
            if p.x >= start + 288 { return old; }
            return byte_rule(fresh, old, vec3<i32>(max(0, p.x - start - 32)));
        }
        case 7: {
            let left = textureLoad(rule, vec2<i32>(0, p.y), 0);
            let right = textureLoad(rule, vec2<i32>(1, p.y), 0);
            let rank = pair16(select(left.rg, right.rg, p.x >= pair16(left.ba)));
            return select(old, fresh, rank < (frame + 1) * a);
        }
        case 8: {
            let window = (256 + b - 1) / b;
            let first = max(0, (p.y + a / 2) / a);
            let visits = clamp(frame + 1 - first, 0, window);
            let delta = f32(visits * b) / 255.0;
            return clamp(fresh, old - delta, old + delta);
        }
        case 9: {
            let d = p.x + p.y;
            return select(old, fresh, d / a + d % a < (frame + 1) * b);
        }
        case 10: {
            let field = 2 * ((p.x ^ p.y) & 1) + (p.y & 1);
            let level = min(a, (frame + 4 - field) / 4);
            let rgb = (vec3<i32>(round(old.rgb * 255.0)) * (a - level) +
                       vec3<i32>(round(fresh.rgb * 255.0)) * level) / a;
            return vec4<f32>(vec3<f32>(rgb) / 255.0, 1.0);
        }
        case 11: {
            let width = min(center.x, (frame + 1) * a);
            if p.x >= width && p.x < size.x - width { return old; }
            let dx = select(width - center.x, center.x - width, p.x < width);
            return source(incoming, p + vec2<i32>(dx, 0), size, margin, scale);
        }
        case 12: {
            let x = p.x - frame * a;
            if x < 0 { return source(incoming, vec2<i32>(x + size.x, p.y), size, margin, scale); }
            return source(outgoing, vec2<i32>(x, p.y), size, margin, scale);
        }
        case 13: {
            let blocks = array<i32, 10>(2, 3, 4, 6, 8, 12, 16, 20, 28, 40);
            let block = blocks[clamp(min(frame, 19 - frame), 0, 9)];
            let origin = p - p % block;
            if frame < 10 { return source(outgoing, origin, size, margin, scale); }
            return source(incoming, origin, size, margin, scale);
        }
        case 14: {
            let shift = (frame + 1) * a;
            let origin = center + (p - center) * center.y / (center.y + shift);
            return blend(source(outgoing, origin, size, margin, scale), fresh, shift, p.x);
        }
        case 15: {
            let weight = (frame + 1) * a;
            let dx = select(weight, -weight, b > 0);
            return blend(source(outgoing, p + vec2<i32>(dx, 0), size, margin, scale),
                         source(incoming, p + vec2<i32>(dx + b, 0), size, margin, scale), weight, p.x);
        }
        case 16: {
            let radius = (frame + 1) * a;
            let filled = star_contains(relative, radius, (radius + b * frame) / 2);
            return byte_rule(old, fresh, vec3<i32>(select(0, min(radius / 2, 255), filled)));
        }
        case 17: {
            let at = p * vec2<i32>(textureDimensions(rule)) / size;
            let rule_rgb = vec3<i32>(round(textureLoad(rule, at, 0).rgb * 255.0));
            return byte_rule(old, fresh, clamp(rule_rgb + vec3<i32>((frame + 1) * a - 256), vec3<i32>(0), vec3<i32>(255)));
        }
        default: { return fresh; }
    }
}
