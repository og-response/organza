// Runs a program made with Organza in this page. `start` is all that a page needs:
//
//     import { start } from './organza.js'
//     await start(document.querySelector('canvas'), 'app.wasm')
//
// The program is built for wasm32-wasip1. The parts here:
//
// - `system`: the few calls of WASI that the standard library of Rust makes: the clock, random numbers, and text for
//   the console. There are no files.
// - `Painter`: the device of WebGPU, its buffers and textures, and the pass that draws a frame.
// - `Letters`: how wide a text is and its pixels, from a canvas that nobody sees.
// - `Events`: the pointer, the keys, the input methods and the clipboard.
// - `Readers`: what a screen reader finds of the page, and what it wants of it.
//
// What the program calls is in `calls`, and `crates/organza-web/src/sys.rs` says what each does. None of them calls the
// program back, as it is in the middle of its work then.

/** Thrown when the program has made its page: it leaves `main` that way, and the page goes on with events. */
const PARKED = { toString: () => 'the page goes on with its events' }

const CURSORS = ['default', 'pointer', 'text', 'crosshair', 'grab', 'grabbing', 'not-allowed', 'ew-resize', 'ns-resize',
  'vertical-text', 'n-resize', 's-resize', 'w-resize', 'e-resize', 'nwse-resize', 'nesw-resize', 'col-resize',
  'row-resize', 'move', 'context-menu', 'alias', 'copy']

const decoder = new TextDecoder()
const encoder = new TextEncoder()

/** The memory of the program. It moves when it grows, so its views are made anew then. */
class Memory {
  #memory
  #views = {}
  set(memory) { this.#memory = memory }
  #view(Kind) {
    const kept = this.#views[Kind.name]
    if (kept?.buffer === this.#memory.buffer) return kept
    return (this.#views[Kind.name] = new Kind(this.#memory.buffer))
  }
  bytes(at, size) { return this.#view(Uint8Array).subarray(at, at + size) }
  u32(at, count) { return this.#view(Uint32Array).subarray(at >> 2, (at >> 2) + count) }
  i32(at, count) { return this.#view(Int32Array).subarray(at >> 2, (at >> 2) + count) }
  f32(at, count) { return this.#view(Float32Array).subarray(at >> 2, (at >> 2) + count) }
  text(at, size) { return decoder.decode(this.bytes(at, size)) }
}

/** The calls of WASI. One that is not here says that the system has no such thing. */
function system(memory) {
  const NONE = 52
  const BAD_FILE = 8
  let line = ['', '']
  const say = (file, text) => {
    const parts = (line[file - 1] + text).split('\n')
    line[file - 1] = parts.pop()
    for (const part of parts) (file === 1 ? console.log : console.error)(part)
  }
  const none = (count, size) => (memory.u32(count, 1)[0] = 0, memory.u32(size, 1)[0] = 0)
  const calls = {
    args_sizes_get: none,
    args_get: () => 0,
    environ_sizes_get: none,
    environ_get: () => 0,
    clock_time_get(clock, _, to) {
      const now = clock === 0 ? Date.now() : performance.now()
      const time = BigInt(Math.round(now * 1000)) * 1000n
      memory.u32(to, 2).set([Number(time & 0xffffffffn), Number(time >> 32n)])
      return 0
    },
    random_get(to, size) {
      // The browser gives no more at once.
      for (let at = 0; at < size; at += 65536) crypto.getRandomValues(memory.bytes(to + at, Math.min(65536, size - at)))
      return 0
    },
    fd_write(file, parts, count, written) {
      if (file !== 1 && file !== 2) return BAD_FILE
      let size = 0
      for (let i = 0; i < count; i++) {
        const [at, length] = memory.u32(parts + 8 * i, 2)
        say(file, memory.text(at, length))
        size += length
      }
      memory.u32(written, 1)[0] = size
      return 0
    },
    fd_prestat_get: () => BAD_FILE,
    fd_close: () => 0,
    sched_yield: () => 0,
    proc_exit(code) {
      throw code === 0 ? PARKED : Error(`the program ended with status ${code}`)
    },
  }
  return new Proxy(calls, { get: (all, name) => all[name] ?? (() => NONE) })
}

/** What an entry of the passes may be besides a draw call, and the number of the first texture of a blur: see sys.rs. */
const [COPY, STEP, FILL, BLURRED] = [2, 3, 4, 0xfffffffe]

/** Draws the frames. */
class Painter {
  #canvas
  #context
  #device
  #format
  #pipelines
  #stepPipeline
  #fillPipeline
  #fills = new Map()
  /** The code of the shaders that the browser does not take. */
  #refused = new Set()
  /** Has the program give all of the page again. */
  again = () => {}
  #atlases = [null, null]
  #images = new Map()
  #instances = null
  #numbers = null
  #nothing
  #sampler
  #groups = {}
  #readable = false
  frames = 0

  constructor(canvas) { this.#canvas = canvas }

  /** Asks for a device. `lost` is called when it goes. */
  async open(lost) {
    const gpu = navigator.gpu
    if (!gpu) throw Error('this browser has no WebGPU')
    const adapter = await gpu.requestAdapter()
    if (!adapter) throw Error('WebGPU has no device here')
    this.#device = await adapter.requestDevice()
    this.#device.lost.then(({ reason }) => reason === 'destroyed' || lost())
    this.#device.addEventListener('uncapturederror', event => console.error(`organza: ${event.error.message}`))
    this.#format = gpu.getPreferredCanvasFormat()
    this.#context = this.#canvas.getContext('webgpu')
    this.#configure(false)
    this.#atlases = [null, null]
    this.#images.clear()
    this.#fills.clear()
    this.#instances = this.#numbers = null
  }

  /** Sets the canvas up, for a page with a blur so that its pixels can be copied. */
  #configure(readable) {
    const usage = GPUTextureUsage.RENDER_ATTACHMENT | (readable ? GPUTextureUsage.COPY_SRC : 0)
    this.#context.configure({ device: this.#device, format: this.#format, alphaMode: 'opaque', usage })
    this.#readable = readable
  }

  /** Makes the pipelines: for the calls that lie along the pixels, for those that are turned, and for a step of a blur. */
  prepare(shader) {
    const device = this.#device
    const module = device.createShaderModule({ code: shader })
    const FRAGMENT = GPUShaderStage.FRAGMENT
    const texture = binding => ({ binding, visibility: FRAGMENT, texture: {} })
    const layout = entries => device.createBindGroupLayout({ entries })
    const layouts = [
      layout([texture(0), texture(1), { binding: 2, visibility: FRAGMENT, sampler: {} }]),
      layout([texture(0)]),
      layout([{ binding: 0, visibility: GPUShaderStage.VERTEX, buffer: { hasDynamicOffset: true, minBindingSize: 112 } }]),
    ]
    const formats = [['float32x4', 0], ['float32x4', 16], ['float32x4', 32], ['unorm8x4', 48], ['unorm8x4', 52],
      ['float32', 56], ['uint32', 60]]
    const attributes = formats.map(([format, offset], shaderLocation) => ({ format, offset, shaderLocation }))
    const over = { srcFactor: 'one', dstFactor: 'one-minus-src-alpha' }
    const instances = { buffers: [{ arrayStride: 64, stepMode: 'instance', attributes }] }
    const blend = { blend: { color: over, alpha: over } }
    const pipeline = (vertex, fragment, reads = instances, writes = blend) => device.createRenderPipeline({
      layout: device.createPipelineLayout({ bindGroupLayouts: layouts }),
      vertex: { module, entryPoint: vertex, ...reads },
      fragment: { module, entryPoint: fragment, targets: [{ format: this.#format, ...writes }] },
      primitive: { topology: 'triangle-strip' },
    })
    this.#pipelines = [pipeline('place', 'shape'), pipeline('place_turned', 'shape_turned')]
    this.#stepPipeline = () => (this.#pipelines[STEP] ??= pipeline('place_step', 'blur_step', {}, {}))
    // The second half of a box that a shader fills is the next instance.
    const halves = (at, list) => ({ arrayStride: 64, stepMode: 'instance',
      attributes: list.map(([format, offset], i) => ({ format, offset, shaderLocation: at + i })) })
    const second = [['float32x4', 16], ['unorm8x4', 48], ['unorm8x4', 52], ['float32', 56]]
    const makeFill = ({ vertex, fragment, code }, turned) => {
      device.pushErrorScope('validation')
      const made = device.createRenderPipeline({
        layout: device.createPipelineLayout({ bindGroupLayouts: layouts }),
        vertex: { module: vertex, entryPoint: turned ? 'place_fill_turned' : 'place_fill',
          buffers: [halves(0, formats.slice(0, 6)), halves(6, second)] },
        fragment: { module: fragment, entryPoint: 'fill', targets: [{ format: this.#format, ...blend }] },
        primitive: { topology: 'triangle-strip' },
      })
      // A browser says later that it does not take one. The frame that had it is lost then, and is drawn again without.
      device.popErrorScope().then(error => {
        if (!error || this.#refused.has(code)) return
        console.error(`organza: a shader is not drawn: ${error.message}`)
        this.#refused.add(code)
        this.again()
      })
      return made
    }
    this.#fillPipeline = (fill, turned) => (fill.made[turned] ??= makeFill(fill, turned))
    this.#sampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear' })
    this.#groups = { layouts }
    this.#nothing = this.#bind(this.#texture(1, 1, 'rgba8unorm'))
  }

  #texture(width, height, format, more = GPUTextureUsage.COPY_SRC) {
    const usage = GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST | more
    return this.#device.createTexture({ size: [width, height], format, usage })
  }

  /** An image, with what binds it. */
  #bind(texture) {
    const entries = [{ binding: 0, resource: texture.createView() }]
    return { texture, group: this.#device.createBindGroup({ layout: this.#groups.layouts[1], entries }) }
  }

  #write(texture, [x, y, width, height], bytes) {
    const place = { texture, origin: [x, y] }
    this.#device.queue.writeTexture(place, bytes, { bytesPerRow: bytes.length / height }, [width, height])
  }

  instances(size) {
    this.#instances?.destroy()
    this.#instances = this.#device.createBuffer({ size, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST })
  }

  writeInstances(at, bytes) { this.#device.queue.writeBuffer(this.#instances, at, bytes) }

  atlas(index, side, keeps) {
    const old = this.#atlases[index]
    const made = side ? this.#texture(side, side, index ? 'rgba8unorm' : 'r8unorm') : null
    if (old && made && keeps) {
      const commands = this.#device.createCommandEncoder()
      const least = Math.min(old.width, side)
      commands.copyTextureToTexture({ texture: old }, { texture: made }, [least, least])
      this.#device.queue.submit([commands.finish()])
    }
    old?.destroy()
    this.#atlases[index] = made
    this.#groups.atlases = null
  }

  writeAtlas(index, rect, bytes) { this.#write(this.#atlases[index], rect, bytes) }

  image(number, width, height, bytes) {
    // One that is larger than the device has textures for is not drawn.
    if (Math.max(width, height) > this.#device.limits.maxTextureDimension2D) return
    const texture = this.#texture(width, height, 'rgba8unorm')
    this.#write(texture, [0, 0, width, height], bytes)
    this.#images.set(number, this.#bind(texture))
  }

  dropImage(number) {
    this.#images.get(number)?.texture.destroy()
    this.#images.delete(number)
  }

  /** A shader that fills boxes, by its vertex and its fragment shader. */
  fill(number, ...codes) {
    const code = codes[1]
    if (this.#refused.has(code)) return this.#fills.delete(number)
    const [vertex, fragment] = codes.map(code => this.#device.createShaderModule({ code }))
    this.#fills.set(number, { vertex, fragment, code, made: [] })
  }

  /** Makes the two textures that a blur is made in, or none for sizes of 0. */
  blurs(...sizes) {
    for (const [index, [width, height]] of [sizes.slice(0, 2), sizes.slice(2)].entries()) {
      this.dropImage(BLURRED + index)
      if (!width) continue
      const texture = this.#texture(width, height, this.#format, GPUTextureUsage.RENDER_ATTACHMENT)
      this.#images.set(BLURRED + index, { ...this.#bind(texture), view: texture.createView() })
    }
    if (this.#readable !== sizes[0] > 0) this.#configure(!this.#readable)
  }

  /** A step of a blur: it reads the texture `from` and fills the corner of the other. */
  #step(commands, from, width, height, numbers) {
    const { view } = this.#images.get(from === BLURRED ? BLURRED + 1 : BLURRED)
    const pass = commands.beginRenderPass({ colorAttachments: [{ view, loadOp: 'clear', storeOp: 'store' }] })
    pass.setPipeline(this.#stepPipeline())
    pass.setViewport(0, 0, width, height, 0, 1)
    pass.setScissorRect(0, 0, width, height)
    pass.setBindGroup(0, this.#atlasGroup())
    pass.setBindGroup(1, this.#images.get(from).group)
    pass.setBindGroup(2, ...numbers)
    pass.draw(3)
    pass.end()
  }

  #atlasGroup() {
    const view = atlas => (atlas ?? this.#nothing.texture).createView()
    return (this.#groups.atlases ??= this.#device.createBindGroup({
      layout: this.#groups.layouts[0],
      entries: [{ binding: 0, resource: view(this.#atlases[0]) }, { binding: 1, resource: view(this.#atlases[1]) },
        { binding: 2, resource: this.#sampler }],
    }))
  }

  #numbersGroup(bytes) {
    if (!this.#numbers || this.#numbers.buffer.size < bytes.length) {
      this.#numbers?.buffer.destroy()
      const size = 256 * 2 ** Math.ceil(Math.log2(Math.max(bytes.length / 256, 16)))
      const buffer = this.#device.createBuffer({ size, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST })
      const entries = [{ binding: 0, resource: { buffer, size: 112 } }]
      this.#numbers = { buffer, group: this.#device.createBindGroup({ layout: this.#groups.layouts[2], entries }) }
    }
    if (bytes.length) this.#device.queue.writeBuffer(this.#numbers.buffer, 0, bytes)
    return this.#numbers.group
  }

  draw(numbers, passes, [r, g, b, a]) {
    const group = this.#numbersGroup(numbers)
    const commands = this.#device.createCommandEncoder()
    const canvas = this.#context.getCurrentTexture()
    const target = { view: canvas.createView(), storeOp: 'store', clearValue: { r, g, b, a } }
    const begin = loadOp => {
      const pass = commands.beginRenderPass({ colorAttachments: [{ ...target, loadOp }] })
      pass.setBindGroup(0, this.#atlasGroup())
      if (this.#instances) pass.setVertexBuffer(0, this.#instances)
      return pass
    }
    let pass = begin('clear')
    let bound = []
    for (let i = 0; 8 * i < passes.length; i++) {
      const [turned, number, x, y, width, height, first, count] = passes.subarray(8 * i, 8 * i + 8)
      if (turned === COPY) {
        pass.end()
        pass = null
        const to = { texture: this.#images.get(BLURRED).texture }
        commands.copyTextureToTexture({ texture: canvas, origin: [x, y] }, to, [width, height])
        continue
      }
      if (turned === STEP) {
        this.#step(commands, number, width, height, [group, [256 * i]])
        continue
      }
      if (!pass) [pass, bound] = [begin('load'), []]
      const isFill = turned >= FILL
      if (isFill && !this.#fills.has(number)) continue
      const image = number && !isFill ? this.#images.get(number) : this.#nothing
      if (!image) continue
      const scissor = `${x} ${y} ${width} ${height}`
      const pipeline = isFill ? this.#fillPipeline(this.#fills.get(number), turned - FILL) : this.#pipelines[turned]
      if (bound[0] !== pipeline) pass.setPipeline(pipeline)
      if (isFill) pass.setVertexBuffer(1, this.#instances, 64)
      if (bound[1] !== image) pass.setBindGroup(1, image.group)
      if (bound[2] !== scissor) pass.setScissorRect(x, y, width, height)
      bound = [pipeline, image, scissor]
      pass.setBindGroup(2, group, [256 * i])
      pass.draw(4, count, 0, first)
    }
    pass.end()
    this.#device.queue.submit([commands.finish()])
    this.frames++
  }
}

/** Measures texts and draws them, for the atlases. */
class Letters {
  #canvas = new OffscreenCanvas(64, 64)
  #ink = this.#context()
  #fonts = []
  #numbers = new Map()
  #font = -1
  #drawn = null
  /** The fonts of the program that are still read. */
  coming = []

  #context() {
    const ink = this.#canvas.getContext('2d', { willReadFrequently: true })
    // Letters stand where the page puts them, not on whole pixels.
    ink.textRendering = 'geometricPrecision'
    ink.fontKerning = 'normal'
    ink.fillStyle = '#fff'
    return ink
  }

  number(css) {
    if (!this.#numbers.has(css)) this.#numbers.set(css, this.#fonts.push(css) - 1)
    return this.#numbers.get(css)
  }

  add(name, weight, italic, bytes) {
    const face = new FontFace(name, bytes, { weight, style: italic ? 'italic' : 'normal' })
    document.fonts.add(face)
    this.coming.push(face.load().catch(error => console.error(`organza: the font ${name}: ${error.message}`)))
  }

  /** What was measured before the fonts of the program were there is wrong. */
  forget() { this.#font = -1 }

  #take(font) {
    if (this.#font !== font) this.#ink.font = this.#fonts[this.#font = font]
    return this.#ink
  }

  reach(font, below) {
    const measures = this.#take(font).measureText('x')
    return below ? measures.fontBoundingBoxDescent : measures.fontBoundingBoxAscent
  }

  width(font, text) { return this.#take(font).measureText(text).width }

  /** Draws `text`, and gives the bounds of its pixels from its origin. */
  picture(font, text, scale, shift, most) {
    const measures = this.#take(font).measureText(text)
    // Some letters have ink a little outside of what the browser says.
    const left = Math.floor(shift - measures.actualBoundingBoxLeft * scale) - 1
    const right = Math.ceil(shift + measures.actualBoundingBoxRight * scale) + 1
    const top = Math.floor(-measures.actualBoundingBoxAscent * scale) - 1
    const bottom = Math.ceil(measures.actualBoundingBoxDescent * scale) + 1
    const [width, height] = [right - left, bottom - top]
    if (!(width > 2 && height > 2 && width <= most && height <= most)) return null
    if (this.#canvas.width < width || this.#canvas.height < height) {
      const side = (old, wanted) => Math.max(old, 2 ** Math.ceil(Math.log2(wanted)))
      this.#canvas.width = side(this.#canvas.width, width)
      this.#canvas.height = side(this.#canvas.height, height)
      this.#ink = this.#context()
      this.#ink.font = this.#fonts[font]
    }
    const ink = this.#ink
    ink.setTransform(1, 0, 0, 1, 0, 0)
    ink.clearRect(0, 0, width, height)
    ink.setTransform(scale, 0, 0, scale, shift - left, -top)
    ink.fillText(text, 0, 0)
    this.#drawn = ink.getImageData(0, 0, width, height).data
    return [left, top, right, bottom]
  }

  /** Writes the pixels drawn last: how much each is covered, or its colours times that. */
  pixels(colours, to) {
    const from = this.#drawn
    if (!colours) {
      for (let i = 0; i < to.length; i++) to[i] = from[4 * i + 3]
      return
    }
    for (let i = 0; i < to.length; i += 4) {
      const alpha = from[i + 3]
      for (let c = 0; c < 3; c++) to[i + c] = Math.round(from[i + c] * alpha / 255)
      to[i + 3] = alpha
    }
  }
}

/** Gives the program what happens to the page. */
class Events {
  /** What lies over the canvas and takes the pointer for it. */
  #layer
  #program
  #input
  #after
  /** The finger that the program follows. */
  #finger = null

  /** `after` is called when the program has heard something. */
  constructor(layer, input, program, after) {
    [this.#layer, this.#input, this.#program, this.#after] = [layer, input, program, after]
    const isMac = /Mac|iPhone|iPad/.test(navigator.platform)
    const held = event => (event.shiftKey ? 1 : 0) | ((isMac ? event.metaKey : event.ctrlKey) ? 2 : 0)
      | (event.altKey ? 4 : 0)
    this.#pointer(held)
    this.#keys(held, isMac)
    this.#text()
    const seen = () => this.#tell(() => program.organza_visible(document.hidden ? 0 : 1))
    document.addEventListener('visibilitychange', seen)
  }

  #tell(what) {
    const answer = what()
    this.#after()
    return answer
  }

  /** Gives the program `text` for the next call. */
  #give(text) {
    const bytes = encoder.encode(text)
    const at = this.#program.organza_give(bytes.length)
    new Uint8Array(this.#program.memory.buffer, at, bytes.length).set(bytes)
    return text
  }

  #place(event) {
    const box = this.#layer.getBoundingClientRect()
    return [event.clientX - box.left, event.clientY - box.top]
  }

  #pointer(held) {
    const [layer, program] = [this.#layer, this.#program]
    const on = (name, what) => layer.addEventListener(name, event => this.#tell(() => what(event)), { passive: false })
    const move = event => {
      program.organza_held(held(event))
      program.organza_pointer(...this.#place(event))
    }
    const touch = what => event => {
      if (event.pointerType === 'touch') this.#touch(what, event)
    }
    const mouse = what => event => {
      if (event.pointerType !== 'touch') what(event)
    }
    on('pointerdown', mouse(event => {
      // The keyboard stays with the page, and the text of the page around it is not chosen.
      event.preventDefault()
      this.focus()
      move(event)
      if (event.button === 0) {
        layer.setPointerCapture(event.pointerId)
        program.organza_button(1)
      } else {
        program.organza_other_button(event.button === 2 ? 1 : 2)
      }
    }))
    on('pointermove', mouse(move))
    on('pointerup', mouse(event => {
      move(event)
      if (event.button === 0) program.organza_button(0)
    }))
    on('pointercancel', mouse(() => program.organza_button(0)))
    on('pointerleave', mouse(() => program.organza_left()))
    for (const [i, name] of ['down', 'move', 'up', 'cancel'].entries()) layer.addEventListener(`pointer${name}`, touch(i))
    on('contextmenu', event => event.preventDefault())
    on('wheel', event => {
      event.preventDefault()
      move(event)
      // Lines and pages of a wheel that counts them.
      const unit = [1, 40, layer.clientHeight][event.deltaMode]
      program.organza_wheel(-event.deltaX * unit, -event.deltaY * unit)
    })
  }

  /** What a finger means is for the program to say. Only the first one counts. */
  #touch(what, event) {
    if (what === 0 ? this.#finger !== null : this.#finger !== event.pointerId) return
    this.#finger = what < 2 ? event.pointerId : null
    if (what === 0) this.#layer.setPointerCapture(event.pointerId)
    this.#tell(() => this.#program.organza_touch(what, ...this.#place(event)))
    // A phone shows its keyboard only for an input that comes to the front while the finger is heard.
    if (what === 2) this.focus()
  }

  #keys(held, isMac) {
    const program = this.#program
    this.#input.addEventListener('keydown', event => {
      if (event.isComposing || event.keyCode === 229) return
      let [name, keys] = [event.key, held(event)]
      // The browser gives what is pasted only with its own event.
      if ((keys & 2) && name.toLowerCase() === 'v') return
      // So it does with Shift and Insert. On a Mac no app hears of Insert, and it neither copies nor pastes.
      if (name === 'Insert' && (isMac || keys === 1)) return
      if (isMac) [name, keys] = macKey(name, keys, event)
      // These keys made the character. Held with it they would be a shortcut.
      const isMade = isMac ? event.altKey && !event.metaKey && !event.ctrlKey : event.getModifierState('AltGraph')
      if (isMade && [...name].length === 1) keys &= 1
      this.#give(name)
      if (this.#tell(() => program.organza_key(keys))) event.preventDefault()
    })
    this.#input.addEventListener('keyup', event => this.#tell(() => program.organza_held(held(event))))
    this.#input.addEventListener('focus', () => this.#tell(() => program.organza_focus(1)))
    this.#input.addEventListener('blur', () => this.#tell(() => program.organza_focus(0)))
  }

  // What keys do not say: the text of an input method, of a keyboard on the screen, and of the clipboard.
  #text() {
    const [input, program] = [this.#input, this.#program]
    const compose = text => {
      this.#give(text)
      this.#tell(() => program.organza_compose(encoder.encode(text).length))
    }
    const type = text => {
      this.#give(text)
      this.#tell(() => program.organza_type())
      input.value = ''
    }
    input.addEventListener('compositionupdate', event => compose(event.data))
    input.addEventListener('compositionend', event => type(event.data))
    input.addEventListener('input', event => {
      if (event.isComposing) return
      if (event.inputType === 'insertText' && event.data) type(event.data)
      else if (event.inputType.startsWith('delete')) this.#press('Backspace')
      else if (event.inputType === 'insertLineBreak') this.#press('Enter')
      input.value = ''
    })
    input.addEventListener('paste', event => {
      event.preventDefault()
      this.#give(event.clipboardData.getData('text/plain').replaceAll('\r\n', '\n'))
      this.#tell(() => program.organza_paste())
    })
  }

  #press(name) {
    this.#give(name)
    this.#tell(() => this.#program.organza_key(0))
  }

  focus() { this.#input.focus({ preventScroll: true }) }
}

/** The key that does on a Mac what `name` does elsewhere: words go with alt there, and lines with the main key. */
function macKey(name, keys, event) {
  const isEdge = event.metaKey && name.startsWith('Arrow')
  const shift = keys & 1
  if (isEdge) return [name === 'ArrowLeft' || name === 'ArrowUp' ? 'Home' : 'End',
    shift | (name === 'ArrowUp' || name === 'ArrowDown' ? 2 : 0)]
  const isWord = event.altKey && /^(Arrow(Left|Right)|Backspace|Delete)$/.test(name)
  return isWord ? [name, shift | 2] : [name, keys]
}

/** The roles of Organza, in the order of its `Role`, in the words of ARIA. */
const ROLES = ['group', 'button', 'checkbox', 'switch', 'slider', 'combobox', 'menu', 'menuitem', 'dialog', 'list',
  'listitem', 'img', null, 'heading', 'link', 'textbox', 'textbox', 'tablist', 'tab', 'radiogroup', 'radio',
  'progressbar', 'group', 'textbox']
const [SLIDER, CHOICE, DIALOG, TEXT, HEADING, FIELD, AREA, STATUS] = [4, 5, 8, 12, 13, 15, 16, 22]
/** What is so of a node, each a bit of one number. */
const [FOCUSED, DISABLED, SELECTED, OPENS, OPEN, TOGGLES, ON, HAS_NUMBER, HAS_TEXT, AWAY] =
  [1, 2, 3, 6, 7, 8, 9, 10, 11, 12].map(bit => 1 << bit)
/** What the program may be asked for: see `organza_wish`. */
const [PRESS, LOWER, HIGHER, NUMBER, FOCUS, SHOW] = [0, 1, 2, 3, 4, 6]

/**
 * What a screen reader finds of the page: an element for each node that it reads, where the canvas shows the node. Nobody
 * sees them. The keyboard stays with the hidden input, which says which of them has the focus.
 *
 * What is scrolled away lies far below the layer, each thing at a place of its own. When a reader comes to one, the
 * browser scrolls the layer to it, as to anything in a page: so the program hears which one it shall show.
 */
class Readers {
  layer = document.createElement('div')
  #input
  #program
  #memory
  #wish
  /** The elements by the numbers of their nodes, and what is known of each. */
  #known = new Map()
  /** The elements of what is scrolled away, in the order of their places. */
  #away = []
  #words = document.createElement('div')

  /** `after` is called when the program has done what a reader wanted. */
  constructor(canvas, input, program, memory, after) {
    [this.#input, this.#program, this.#memory] = [input, program, memory]
    this.#wish = (known, what, number = 0) => {
      program.organza_wish(known.low, known.high, what, number)
      after()
    }
    this.layer.style.cssText = `position: absolute; overflow: hidden; opacity: 0; margin: 0; user-select: none;
      -webkit-user-select: none; touch-action: none; white-space: pre; font: 16px sans-serif`
    // What comes by itself is said from here: a reader hears of an element only when it was there before.
    this.#words.setAttribute('aria-live', 'polite')
    this.#words.style.cssText = 'position: absolute; width: 1px; height: 1px; overflow: clip; pointer-events: none'
    canvas.after(this.layer, this.#words)
    this.layer.addEventListener('click', event => {
      // The page has seen the button of a mouse go down and up. That of a reader comes alone, and counts no clicks.
      const known = event.detail === 0 && this.#of(event.target)
      if (known && known.role !== SLIDER) this.#wish(known, PRESS)
      if (known) input.focus({ preventScroll: true })
    })
    this.layer.addEventListener('input', event => this.#slide(event.target))
    this.layer.addEventListener('scroll', () => {
      // At least a part of it is at the edge, and at most half of the way to the next one lies between them.
      const nth = Math.ceil((this.layer.scrollTop - 1) / (2 * this.layer.clientHeight))
      const known = this.#away[nth - 1]
      this.layer.scrollTo(0, 0)
      if (known) this.#wish(known, SHOW)
    })
    this.layer.addEventListener('focusin', event => {
      this.#wish(this.#of(event.target), FOCUS)
      input.focus({ preventScroll: true })
    })
  }

  #of(element) { return this.#known.get(element.closest('[id^=organza-]')?.id) }

  /** A reader moved a slider: by one step of its element, or to a number. The page says where it really is then. */
  #slide(element) {
    const known = this.#of(element)
    const way = Number(element.value) - known.now
    element.value = known.now
    if (Math.abs(way) > 1.5 * Number(element.step)) this.#wish(known, NUMBER, known.now + way)
    else if (way) this.#wish(known, way > 0 ? HIGHER : LOWER)
  }

  /** Puts the layer where the canvas is. */
  place(canvas) {
    const { offsetLeft: left, offsetTop: top, clientWidth: width, clientHeight: height } = canvas
    Object.assign(this.layer.style, { left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` })
  }

  /** Makes the elements what the page is now. */
  look() {
    const size = this.#program.organza_find()
    if (!size) return
    const nodes = readNodes(this.#memory.bytes(this.#program.organza_found(), size))
    const { clientWidth, clientHeight } = this.layer
    this.#away = nodes.filter(node => node.flags & AWAY)
    for (const [i, node] of this.#away.entries()) {
      const [width, height] = [Math.min(node.width, clientWidth), Math.min(node.height, clientHeight)]
      Object.assign(node, { x: 0, y: 2 * clientHeight * (i + 1), width, height })
    }
    const there = new Set(nodes.map(node => node.id))
    for (const [id, { element }] of this.#known) if (!there.has(id)) (element.remove(), this.#known.delete(id))
    // The last child that each element has got so far.
    const last = new Map()
    const said = []
    let focused = null
    for (const node of nodes) {
      let known = this.#known.get(node.id)
      if (known?.role !== node.role) {
        const element = document.createElement(node.role === SLIDER ? 'input' : 'div')
        // What is in it is put there again, as it comes after it.
        known?.element.replaceWith(element)
        element.id = node.id
        if (node.role === SLIDER) (element.type = 'range', element.tabIndex = -1)
        else if (ROLES[node.role]) element.setAttribute('role', ROLES[node.role])
        element.style.cssText = 'position: absolute; margin: 0; overflow: visible'
        known = { element }
      }
      if (node.role === STATUS && node.label && node.label !== known.label) said.push(node.label)
      const { element } = known
      const parent = nodes[node.parent]
      const around = parent ? this.#known.get(parent.id).element : this.layer
      const next = last.has(around) ? last.get(around).nextElementSibling : around.firstElementChild
      if (next !== element) around.insertBefore(element, next)
      last.set(around, element)
      dress(element, node, parent)
      if (node.flags & FOCUSED) focused = element
      this.#known.set(node.id, { ...node, element })
    }
    attribute(this.#input, 'aria-activedescendant', focused?.id)
    if (said.length) this.#words.textContent = said.join('\n')
  }
}

/** The nodes in the bytes that `AccessBytes` of organza-shell makes, and says what they are. */
function readNodes(bytes) {
  const numbers = new DataView(bytes.buffer, bytes.byteOffset, bytes.length)
  const count = numbers.getUint32(0, true)
  let end = 4 + 64 * count
  const text = size => decoder.decode(bytes.slice(end, end += size))
  return Array.from({ length: count }, (_, i) => {
    const whole = Array.from({ length: 16 }, (_, n) => numbers.getInt32(4 + 64 * i + 4 * n, true))
    const [x, y, width, height, now, min, max] =
      Array.from({ length: 7 }, (_, n) => numbers.getFloat32(4 + 64 * i + 4 * (n + 6), true))
    const [low, high, parent, role, flags, index] = whole
    const [label, value, help] = whole.slice(13).map(text)
    return { id: `organza-${low}-${high}`, low, high, parent, role, flags, index, x, y, width, height, now, min, max, label,
      value, help }
  })
}

/** Gives an element an attribute, or takes it away. */
function attribute(element, name, value) {
  if (value === undefined || value === null || value === '') element.removeAttribute(name)
  else if (element.getAttribute(name) !== String(value)) element.setAttribute(name, value)
}

/** Makes an element what its node is. */
function dress(element, node, parent) {
  const { role, flags } = node
  const has = bit => (flags & bit) !== 0
  const place = { left: node.x - (parent?.x ?? 0), top: node.y - (parent?.y ?? 0), width: node.width, height: node.height }
  for (const [side, length] of Object.entries(place)) element.style[side] = `${length}px`
  // A finger that looks for something does not find what is scrolled away.
  element.style.pointerEvents = has(AWAY) ? 'none' : 'auto'
  // Its value is its text for these, as the text of a run is.
  const holds = [CHOICE, FIELD, AREA].includes(role)
  const text = role === TEXT ? node.label : node.value
  if ((role === TEXT || holds) && element.textContent !== text) element.textContent = text
  const set = (name, value) => attribute(element, `aria-${name}`, value)
  if (role !== TEXT) set('label', node.label)
  set('description', [holds || has(HAS_NUMBER) ? '' : node.value, node.help].filter(Boolean).join(', '))
  set('disabled', has(DISABLED) || null)
  set('expanded', has(OPENS) ? has(OPEN) : null)
  set('posinset', node.index >= 0 ? node.index + 1 : null)
  set('current', ROLES[role] === 'listitem' && has(SELECTED) ? true : null)
  set('modal', role === DIALOG || null)
  set('multiline', role === AREA || null)
  set('haspopup', role === CHOICE ? 'listbox' : null)
  set('level', role === HEADING ? 2 : null)
  if (ROLES[role] === 'tab') set('selected', has(ON))
  else if (has(TOGGLES)) {
    // Of the items of a menu only some are on or off.
    if (ROLES[role] === 'menuitem') attribute(element, 'role', 'menuitemcheckbox')
    set('checked', has(ON))
  }
  if (!has(HAS_NUMBER)) return
  const words = node.min === 0 && node.max === 1 ? `${Math.round(node.now * 100)}%` : String(Number(node.now.toFixed(2)))
  if (role === SLIDER) {
    const { min, max, now } = node
    Object.assign(element, { min, max, step: (max - min) / 100 || 1, value: now })
    set('valuetext', words)
  } else {
    for (const [name, number] of [['valuemin', node.min], ['valuemax', node.max], ['valuenow', node.now]]) set(name, number)
  }
}

/** What takes the keys and the texts for the canvas: an input that nobody sees, at the place of the caret. */
function hiddenInput(canvas) {
  const input = document.createElement('textarea')
  for (const name of ['autocapitalize', 'autocomplete', 'autocorrect', 'spellcheck']) input.setAttribute(name, 'off')
  input.setAttribute('aria-label', document.title)
  input.style.cssText = `position: absolute; left: 0; top: 0; width: 1px; height: 1em; padding: 0; border: 0;
    outline: 0; resize: none; overflow: hidden; opacity: 0; pointer-events: none; font-size: 16px`
  canvas.after(input)
  return input
}

/**
 * Starts the program at `address` in `canvas`, which keeps the size that the page gives it. The answer has the
 * program's functions and `frames()`, how many frames were drawn.
 */
export async function start(canvas, address) {
  const memory = new Memory()
  const [painter, letters, input] = [new Painter(canvas), new Letters(), hiddenInput(canvas)]
  const notices = []
  let program
  let events
  let readers

  const calls = {
    instances: size => painter.instances(size),
    write_instances: (at, bytes, size) => painter.writeInstances(at, memory.bytes(bytes, size)),
    atlas: (index, side, keeps) => painter.atlas(index, side, keeps),
    write_atlas: (index, x, y, width, height, bytes, size) =>
      painter.writeAtlas(index, [x, y, width, height], memory.bytes(bytes, size)),
    image: (number, width, height, bytes, size) => painter.image(number, width, height, memory.bytes(bytes, size)),
    fill: (number, vertex, vertexSize, fragment, fragmentSize) =>
      painter.fill(number, memory.text(vertex, vertexSize), memory.text(fragment, fragmentSize)),
    drop_image: number => painter.dropImage(number),
    blurs: (...sizes) => painter.blurs(...sizes),
    draw: (numbers, passes, count, ...colour) =>
      painter.draw(memory.bytes(numbers, 256 * count), memory.u32(passes, 8 * count), colour),
    font: (css, size) => letters.number(memory.text(css, size)),
    add_font: (name, nameSize, weight, weightSize, italic, bytes, size) =>
      letters.add(memory.text(name, nameSize), memory.text(weight, weightSize), italic, memory.bytes(bytes, size).slice()),
    reach: (font, below) => letters.reach(font, below),
    width: (font, text, size) => letters.width(font, memory.text(text, size)),
    picture(font, text, size, scale, shift, most, bounds) {
      const found = letters.picture(font, memory.text(text, size), scale, shift, most)
      if (found) memory.i32(bounds, 4).set(found)
      return found ? 1 : 0
    },
    pixels: (colours, to, size) => letters.pixels(colours, memory.bytes(to, size)),
    wake: () => schedule(),
    park() { throw PARKED },
    title: (text, size) => { if (size) document.title = memory.text(text, size) },
    notify(number, titleSize, text, size) {
      const bytes = memory.bytes(text, size).slice()
      const [title, body] = [bytes.subarray(0, titleSize), bytes.subarray(titleSize)].map(part => decoder.decode(part))
      notices.push({ number, title, body })
    },
    copy: (text, size) => {
      navigator.clipboard?.writeText(memory.text(text, size)).catch(error => console.error(`organza: ${error.message}`))
    },
    is_dark: () => (matchMedia('(prefers-color-scheme: dark)').matches ? 1 : 0),
  }

  // The browser asks the user the first time.
  const notify = async ({ number, title, body }) => {
    const noticed = isClicked => (program.organza_noticed(number, isClicked), schedule())
    if (!('Notification' in window) || await Notification.requestPermission() !== 'granted') return noticed(0)
    const shown = new Notification(title, { body })
    shown.onclick = () => (window.focus(), noticed(1))
    shown.onclose = () => noticed(0)
  }

  // One frame or one rest is asked for at a time.
  let frame = 0
  let rest = 0
  let finding = 0
  let drawn = 0
  const step = () => {
    frame = 0
    const wait = program.organza_step()
    look()
    if (drawn !== painter.frames) {
      drawn = painter.frames
      // A reader does not need each frame.
      finding ||= setTimeout(() => { finding = 0; readers.look() }, 100)
    }
    while (notices.length) notify(notices.shift())
    if (wait === 0) schedule()
    else if (wait > 0) rest = setTimeout(schedule, wait)
  }
  function schedule() {
    clearTimeout(rest)
    if (!program) return
    frame ||= document.hidden ? setTimeout(step) : requestAnimationFrame(step)
  }

  // Shows the pointer that the page wants, and puts the input where its caret is.
  let seen = ''
  function look() {
    const at = program.organza_seen()
    const [cursor, takesText] = memory.u32(at, 2)
    const [x, y, height] = memory.f32(at + 8, 3)
    const now = [cursor, takesText, x, y, height].join()
    if (seen === now) return
    seen = now
    readers.layer.style.cursor = CURSORS[cursor]
    input.inputMode = takesText ? 'text' : 'none'
    input.style.transform = `translate(${canvas.offsetLeft + x}px, ${canvas.offsetTop + y}px)`
    input.style.height = `${height || 1}px`
  }

  const resize = (width, height) => {
    [canvas.width, canvas.height] = [Math.max(1, width), Math.max(1, height)]
    program.organza_resize(width, height, devicePixelRatio)
    readers.place(canvas)
    schedule()
  }

  const reopen = async () => {
    await painter.open(reopen)
    prepare()
    program.organza_lost()
    schedule()
  }
  painter.again = () => {
    program.organza_lost()
    schedule()
  }
  const prepare = () => painter.prepare(memory.text(program.organza_shader(), program.organza_shader_size()))

  const source = fetch(address)
  const [module] = await Promise.all([WebAssembly.compileStreaming(source), painter.open(reopen)])
  const instance = await WebAssembly.instantiate(module, { organza: calls, wasi_snapshot_preview1: system(memory) })
  memory.set(instance.exports.memory)
  try {
    instance.exports._start()
  } catch (reason) {
    if (reason !== PARKED) throw reason
  }
  await Promise.all(letters.coming)
  letters.forget()
  program = instance.exports
  prepare()
  const after = () => (look(), schedule())
  readers = new Readers(canvas, input, program, memory, after)
  events = new Events(readers.layer, input, program, after)
  new ResizeObserver(([entry]) => {
    // Safari does not say how many device pixels there are.
    const [exact] = entry.devicePixelContentBoxSize ?? []
    const [width, height] = [entry.contentRect.width, entry.contentRect.height].map(side => side * devicePixelRatio)
    // It leaves out the scale that the tools of a developer pretend to have.
    if (exact && Math.abs(exact.inlineSize - width) < 2) resize(exact.inlineSize, exact.blockSize)
    else resize(Math.round(width), Math.round(height))
  }).observe(canvas, 'ResizeObserverEntry' in window && 'devicePixelContentBoxSize' in ResizeObserverEntry.prototype
    ? { box: 'device-pixel-content-box' } : {})
  events.focus()
  return { program, frames: () => painter.frames }
}
