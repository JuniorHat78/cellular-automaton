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
}

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOutput {
  let points = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
  var output: VertexOutput;
  output.position = vec4f(points[index], 0.0, 1.0);
  return output;
}

@fragment
fn fragment_main(@builtin(position) position: vec4f) -> @location(0) vec4f {
  if uniforms.grid_enabled < 0.5 {
    discard;
  }
  let world = (position.xy - uniforms.viewport * 0.5) / uniforms.zoom
    + vec2f(uniforms.offset_x, uniforms.offset_y);
  let edge = min(fract(world.x), fract(world.y));
  let distance_to_edge = min(edge, 1.0 - edge) * uniforms.zoom;
  let alpha = (1.0 - smoothstep(0.0, 1.1, distance_to_edge)) * 0.18;
  return vec4f(0.26, 0.48, 0.52, alpha);
}
