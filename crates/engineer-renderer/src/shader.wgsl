struct Uniforms { view_proj: mat4x4<f32>, light_dir: vec3<f32>, _pad: f32 }
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsIn { @location(0) pos: vec3<f32>, @location(1) norm: vec3<f32>, @location(2) color: vec4<f32> }
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) norm: vec3<f32>, @location(1) color: vec4<f32> }

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = u.view_proj * vec4<f32>(in.pos, 1.0);
    o.norm = in.norm;
    o.color = in.color;
    return o;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.norm);
    let ld = normalize(u.light_dir);
    let diff1 = max(dot(n, ld), 0.0);
    let diff2 = max(dot(-n, ld), 0.0) * 0.3;
    let amb = 0.35;
    let factor = clamp(amb + 0.65 * diff1 + diff2, 0.0, 1.0);
    return vec4<f32>(in.color.rgb * factor, in.color.a);
}
