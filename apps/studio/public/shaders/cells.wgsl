struct Uniforms {
  viewport: vec2f,
  zoom: f32,
  offset_x: f32,
  offset_y: f32,
  effect_age: f32,
  grid_enabled: f32,
  glow_enabled: f32,
}

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var<storage, read> instances: array<vec4f>;

struct VertexOutput {
  @builtin(position) position: vec4f,
  @location(0) uv: vec2f,
  @location(1) status: f32,
}

@vertex
fn vertex_main(
  @builtin(vertex_index) vertex_index: u32,
  @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
  let corners = array<vec2f, 6>(
    vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0),
    vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0),
  );
  let instance = instances[instance_index];
  let inset = select(0.0, 0.06, uniforms.zoom >= 4.0);
  let corner = mix(vec2f(inset), vec2f(1.0 - inset), corners[vertex_index]);
  let local = instance.xy + corner - vec2f(uniforms.offset_x, uniforms.offset_y);
  let pixel = uniforms.viewport * 0.5 + local * uniforms.zoom;
  var output: VertexOutput;
  output.position = vec4f(pixel.x / uniforms.viewport.x * 2.0 - 1.0, 1.0 - pixel.y / uniforms.viewport.y * 2.0, 0.0, 1.0);
  output.uv = corners[vertex_index];
  output.status = instance.z;
  return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4f {
  let center_distance = length(input.uv - vec2f(0.5)) * 2.0;
  let soft_edge = 1.0 - smoothstep(0.88, 1.02, center_distance);
  var color = vec3f(0.41, 0.90, 0.93);
  var alpha = soft_edge;
  if input.status > 1.5 {
    color = vec3f(0.66, 0.48, 1.0);
    alpha *= max(0.0, 1.0 - uniforms.effect_age / 0.18) * 0.72;
  } else if input.status > 0.5 {
    let progress = clamp(uniforms.effect_age / 0.14, 0.0, 1.0);
    color = mix(vec3f(1.0, 0.50, 0.43), color, progress);
  }
  if uniforms.glow_enabled > 0.5 {
    alpha = max(alpha, max(0.0, 1.0 - center_distance) * 0.28);
  }
  return vec4f(color, alpha);
}
