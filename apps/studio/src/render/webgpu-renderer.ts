import type { Camera } from "./camera.js";
import type { Renderer, RendererCallbacks, SimulationFrame, VisualSettings } from "./renderer.js";

const UNIFORM_BYTES = 32;
const FLOATS_PER_INSTANCE = 4;

export class WebGpuRenderer implements Renderer {
  readonly kind = "webgpu" as const;
  readonly #canvas: HTMLCanvasElement;
  readonly #context: GPUCanvasContext;
  readonly #device: GPUDevice;
  readonly #format: GPUTextureFormat;
  readonly #gridPipeline: GPURenderPipeline;
  readonly #cellPipeline: GPURenderPipeline;
  readonly #bindGroupLayout: GPUBindGroupLayout;
  readonly #uniformBuffer: GPUBuffer;
  #instanceBuffer: GPUBuffer;
  #instanceCapacity = 1;
  #bindGroup: GPUBindGroup;

  static async create(canvas: HTMLCanvasElement, callbacks: RendererCallbacks): Promise<WebGpuRenderer> {
    if (!navigator.gpu) throw new Error("WebGPU is not available in this browser");
    const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
    if (!adapter) throw new Error("No WebGPU adapter was available");
    const device = await adapter.requestDevice();
    const context = canvas.getContext("webgpu");
    if (!context) throw new Error("The canvas could not create a WebGPU context");
    const [gridSource, cellSource] = await Promise.all([
      fetch("/shaders/grid.wgsl").then(requireText),
      fetch("/shaders/cells.wgsl").then(requireText),
    ]);
    return new WebGpuRenderer(canvas, context, device, gridSource, cellSource, callbacks);
  }

  private constructor(
    canvas: HTMLCanvasElement,
    context: GPUCanvasContext,
    device: GPUDevice,
    gridSource: string,
    cellSource: string,
    callbacks: RendererCallbacks,
  ) {
    this.#canvas = canvas;
    this.#context = context;
    this.#device = device;
    this.#format = navigator.gpu.getPreferredCanvasFormat();
    this.#uniformBuffer = device.createBuffer({
      label: "studio uniforms",
      size: UNIFORM_BYTES,
      usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
    });
    this.#instanceBuffer = this.#createInstanceBuffer(this.#instanceCapacity);

    const gridModule = device.createShaderModule({ label: "studio grid", code: gridSource });
    const cellModule = device.createShaderModule({ label: "studio cells", code: cellSource });
    this.#bindGroupLayout = device.createBindGroupLayout({
      label: "studio frame layout",
      entries: [
        {
          binding: 0,
          visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT,
          buffer: { type: "uniform" },
        },
        {
          binding: 1,
          visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT,
          buffer: { type: "read-only-storage" },
        },
      ],
    });
    const pipelineLayout = device.createPipelineLayout({
      label: "studio pipeline layout",
      bindGroupLayouts: [this.#bindGroupLayout],
    });
    this.#gridPipeline = device.createRenderPipeline({
      label: "studio grid pipeline",
      layout: pipelineLayout,
      vertex: { module: gridModule, entryPoint: "vertex_main" },
      fragment: { module: gridModule, entryPoint: "fragment_main", targets: [{ format: this.#format }] },
      primitive: { topology: "triangle-list" },
    });
    this.#cellPipeline = device.createRenderPipeline({
      label: "studio cell pipeline",
      layout: pipelineLayout,
      vertex: { module: cellModule, entryPoint: "vertex_main" },
      fragment: {
        module: cellModule,
        entryPoint: "fragment_main",
        targets: [{
          format: this.#format,
          blend: {
            color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" },
            alpha: { srcFactor: "one", dstFactor: "one-minus-src-alpha" },
          },
        }],
      },
      primitive: { topology: "triangle-list" },
    });
    this.#bindGroup = this.#createBindGroup();
    this.resize();
    void device.lost.then((info) => {
      callbacks.onWarning(`WebGPU device lost: ${info.message || info.reason}`);
      callbacks.onDeviceLost();
    });
  }

  resize(): void {
    const scale = Math.min(devicePixelRatio, 2);
    const width = Math.max(1, Math.floor(this.#canvas.clientWidth * scale));
    const height = Math.max(1, Math.floor(this.#canvas.clientHeight * scale));
    if (this.#canvas.width !== width || this.#canvas.height !== height) {
      this.#canvas.width = width;
      this.#canvas.height = height;
      this.#context.configure({ device: this.#device, format: this.#format, alphaMode: "opaque" });
    }
  }

  render(frame: SimulationFrame, camera: Camera, settings: VisualSettings): void {
    this.resize();
    const width = this.#canvas.clientWidth;
    const height = this.#canvas.clientHeight;
    const pixelScale = this.#canvas.width / width;
    const ageSeconds = settings.reducedMotion ? 10 : (performance.now() - frame.receivedAt) / 1000;
    const instances = buildInstances(frame, camera, width, height, settings);
    const instanceCount = instances.length / FLOATS_PER_INSTANCE;
    this.#ensureInstanceCapacity(instanceCount);
    if (instances.byteLength > 0) this.#device.queue.writeBuffer(this.#instanceBuffer, 0, instances);
    const uniforms = new Float32Array([
      this.#canvas.width,
      this.#canvas.height,
      camera.zoom * pixelScale,
      camera.offsetX,
      camera.offsetY,
      ageSeconds,
      settings.grid && camera.zoom >= 6 ? 1 : 0,
      settings.glow && camera.zoom >= 3 && frame.population < 500_000 ? 1 : 0,
    ]);
    this.#device.queue.writeBuffer(this.#uniformBuffer, 0, uniforms);

    const encoder = this.#device.createCommandEncoder({ label: "studio frame" });
    const pass = encoder.beginRenderPass({
      colorAttachments: [{
        view: this.#context.getCurrentTexture().createView(),
        clearValue: { r: 0.019, g: 0.03, b: 0.037, a: 1 },
        loadOp: "clear",
        storeOp: "store",
      }],
    });
    pass.setPipeline(this.#gridPipeline);
    pass.setBindGroup(0, this.#bindGroup);
    pass.draw(3);
    if (instanceCount > 0) {
      pass.setPipeline(this.#cellPipeline);
      pass.setBindGroup(0, this.#bindGroup);
      pass.draw(6, instanceCount);
    }
    pass.end();
    this.#device.queue.submit([encoder.finish()]);
  }

  destroy(): void {
    this.#instanceBuffer.destroy();
    this.#uniformBuffer.destroy();
    this.#device.destroy();
  }

  #ensureInstanceCapacity(count: number): void {
    if (count <= this.#instanceCapacity) return;
    this.#instanceCapacity = nextPowerOfTwo(count);
    this.#instanceBuffer.destroy();
    this.#instanceBuffer = this.#createInstanceBuffer(this.#instanceCapacity);
    this.#bindGroup = this.#createBindGroup();
  }

  #createInstanceBuffer(capacity: number): GPUBuffer {
    return this.#device.createBuffer({
      label: `studio instances (${capacity})`,
      size: Math.max(16, capacity * FLOATS_PER_INSTANCE * 4),
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
  }

  #createBindGroup(): GPUBindGroup {
    return this.#device.createBindGroup({
      label: "studio frame bindings",
      layout: this.#bindGroupLayout,
      entries: [
        { binding: 0, resource: { buffer: this.#uniformBuffer } },
        { binding: 1, resource: { buffer: this.#instanceBuffer } },
      ],
    });
  }
}

function buildInstances(
  frame: SimulationFrame,
  camera: Camera,
  width: number,
  height: number,
  settings: VisualSettings,
): Float32Array {
  const bounds = camera.visibleBounds(width, height, 3);
  const values: number[] = [];
  let bornIndex = 0;
  for (let index = 0; index < frame.cells.length; index += 2) {
    const x = frame.cells[index] ?? 0n;
    const y = frame.cells[index + 1] ?? 0n;
    while (comparePair(frame.born, bornIndex, x, y) < 0) bornIndex += 2;
    const born = settings.births && comparePair(frame.born, bornIndex, x, y) === 0;
    if (x >= bounds.minX && x <= bounds.maxX && y >= bounds.minY && y <= bounds.maxY) {
      values.push(Number(x - camera.anchorX), Number(y - camera.anchorY), born ? 1 : 0, 0);
    }
  }
  if (settings.trails) {
    for (let index = 0; index < frame.died.length; index += 2) {
      const x = frame.died[index] ?? 0n;
      const y = frame.died[index + 1] ?? 0n;
      if (x >= bounds.minX && x <= bounds.maxX && y >= bounds.minY && y <= bounds.maxY) {
        values.push(Number(x - camera.anchorX), Number(y - camera.anchorY), 2, 0);
      }
    }
  }
  return Float32Array.from(values);
}

function comparePair(values: BigInt64Array, index: number, x: bigint, y: bigint): number {
  if (index >= values.length) return 1;
  const currentX = values[index] ?? 0n;
  const currentY = values[index + 1] ?? 0n;
  if (currentX === x && currentY === y) return 0;
  return currentX < x || (currentX === x && currentY < y) ? -1 : 1;
}

function nextPowerOfTwo(value: number): number {
  return 2 ** Math.ceil(Math.log2(Math.max(1, value)));
}

async function requireText(response: Response): Promise<string> {
  if (!response.ok) throw new Error(`Failed to load shader: ${response.status}`);
  return response.text();
}
