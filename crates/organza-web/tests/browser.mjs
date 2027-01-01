// Opens programs in Chrome without a window, uses them, and compares what they draw with what they should.
//
//     node crates/organza-web/tests/browser.mjs <folder with the programs> <folder for the pictures> [chrome]
//
// The folder has `window.wasm`, `text.wasm`, `glass.wasm` and `backgrounds.wasm`, the examples of organza-desktop. Nothing but Node and
// Chrome is needed, and a graphics card: without one Chrome runs the page, but its pictures do not show the canvas.
import { spawn } from 'node:child_process'
import { mkdtemp, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { inflateSync } from 'node:zlib'

const CHROME = process.platform === 'darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : 'google-chrome'
const [programs, pictures, chrome = CHROME] = process.argv.slice(2)
const web = join(import.meta.dirname, '../web')
const wait = time => new Promise(done => setTimeout(done, time))

/** Answers until `what` is true, for at most `most` milliseconds. */
async function until(name, what, most = 20_000) {
  for (const end = Date.now() + most; Date.now() < end; await wait(50)) if (await what()) return
  throw Error(`${name}: not within ${most} ms`)
}

const TYPES = { html: 'text/html', js: 'text/javascript', wasm: 'application/wasm' }
const server = createServer(async ({ url }, answer) => {
  const { pathname } = new URL(url, 'http://localhost')
  // `/window/` is the page of `window.wasm`.
  const [, program, file] = pathname.split('/')
  const from = file === 'app.wasm' ? join(programs, `${program}.wasm`) : join(web, file || 'index.html')
  const body = await readFile(from).catch(() => null)
  answer.writeHead(body ? 200 : 404, { 'content-type': TYPES[(file || '.html').split('.').pop()] ?? 'text/plain' })
  answer.end(body ?? '')
})
await new Promise(ready => server.listen(0, '127.0.0.1', ready))

const profile = await mkdtemp(join(tmpdir(), 'organza-web-'))
await mkdir(pictures, { recursive: true })
const browser = spawn(chrome, ['--headless=new', '--no-sandbox', '--no-first-run', '--remote-debugging-port=0',
  `--user-data-dir=${profile}`, '--enable-unsafe-webgpu', '--mute-audio',
  '--disable-background-networking', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] })
let said = ''
browser.stderr.on('data', data => (said += data))

/** A tab, by Chrome's own protocol. */
class Tab {
  #socket
  #last = 0
  #waiting = new Map()
  lines = []

  static async open(port) {
    const answer = await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })
    const tab = new Tab()
    tab.#socket = new WebSocket((await answer.json()).webSocketDebuggerUrl)
    await new Promise((ready, fail) => { [tab.#socket.onopen, tab.#socket.onerror] = [ready, fail] })
    tab.#socket.onmessage = ({ data }) => tab.#hear(JSON.parse(data))
    for (const part of ['Page', 'Runtime', 'Log']) await tab.ask(`${part}.enable`)
    return tab
  }

  #hear({ id, result, error, method, params }) {
    if (id) {
      const { done, fail } = this.#waiting.get(id)
      this.#waiting.delete(id)
      return error ? fail(Error(error.message)) : done(result)
    }
    if (method === 'Runtime.consoleAPICalled') this.lines.push(params.args.map(arg => arg.value ?? arg.description).join(' '))
    if (method === 'Runtime.exceptionThrown') this.lines.push(params.exceptionDetails.exception?.description ?? 'an error')
    if (method === 'Log.entryAdded') this.lines.push(params.entry.text)
  }

  ask(method, params = {}) {
    const id = ++this.#last
    this.#socket.send(JSON.stringify({ id, method, params }))
    return new Promise((done, fail) => this.#waiting.set(id, { done, fail }))
  }

  async run(expression) {
    const { result, exceptionDetails } = await this.ask('Runtime.evaluate',
      { expression, awaitPromise: true, returnByValue: true })
    if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result.value
  }

  /** Opens a program in a page of this size, and waits until it stands still, if it ever does. */
  async start(program, width, height, scale, dark = false, rests = true) {
    await this.ask('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false })
    await this.ask('Emulation.setEmulatedMedia',
      { features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }] })
    await this.ask('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/${program}/` })
    await this.ask('Emulation.setTouchEmulationEnabled', { enabled: true })
    await until(`${program} starts`, async () => {
      const text = await this.run('document.querySelector("p")?.textContent ?? ""')
      if (text) throw Error([text, ...this.lines].join('\n'))
      return this.run('window.organza?.frames() > 0')
    })
    if (rests) await this.rest()
  }

  frames() { return this.run('organza.frames()') }

  /** Waits until no frame is drawn. */
  async rest() {
    let [before, now] = [-1, await this.frames()]
    while (before !== now) {
      await wait(300)
      ;[before, now] = [now, await this.frames()]
    }
  }

  async mouse(type, x, y, more = {}) {
    await this.ask('Input.dispatchMouseEvent', { type, x, y, button: 'none', ...more })
  }

  async click(x, y) {
    await this.mouse('mouseMoved', x, y)
    for (const type of ['mousePressed', 'mouseReleased']) await this.mouse(type, x, y, { button: 'left', clickCount: 1 })
    await this.rest()
  }

  async key(key, code, modifiers = 0) {
    const text = key.length === 1 && !modifiers ? { text: key } : {}
    const number = { Backspace: 8, Tab: 9, Enter: 13, Insert: 45 }[key] ?? key.toUpperCase().charCodeAt(0)
    for (const type of ['keyDown', 'keyUp']) {
      await this.ask('Input.dispatchKeyEvent', { type, key, code, modifiers, windowsVirtualKeyCode: number, ...text })
    }
  }

  /** The pixels of the page. Saved as `name` for a look by eye. */
  async look(name, rests = true) {
    if (rests) await this.rest()
    const { data } = await this.ask('Page.captureScreenshot', { format: 'png' })
    const file = Buffer.from(data, 'base64')
    await writeFile(join(pictures, `${name}.png`), file)
    return picture(file)
  }
}

/** The pixels of a PNG file with 8 bits a channel: `{ width, height, at(x, y) }`. */
function picture(file) {
  const [width, height, kind] = [file.readUInt32BE(16), file.readUInt32BE(20), file[25]]
  const size = { 2: 3, 6: 4 }[kind]
  const parts = []
  for (let at = 8; at < file.length; at += 12 + file.readUInt32BE(at)) {
    if (file.toString('latin1', at + 4, at + 8) === 'IDAT') parts.push(file.subarray(at + 8, at + 8 + file.readUInt32BE(at)))
  }
  const data = inflateSync(Buffer.concat(parts))
  const row = width * size
  const pixels = Buffer.alloc(row * height)
  for (let y = 0; y < height; y++) {
    const filter = data[y * (row + 1)]
    for (let x = 0; x < row; x++) {
      const at = y * row + x
      const left = x < size ? 0 : pixels[at - size]
      const up = y ? pixels[at - row] : 0
      const corner = y && x >= size ? pixels[at - row - size] : 0
      const guess = left + up - corner
      const [a, b, c] = [left, up, corner].map(value => Math.abs(guess - value))
      const paeth = a <= b && a <= c ? left : b <= c ? up : corner
      pixels[at] = data[y * (row + 1) + 1 + x] + [0, left, up, (left + up) >> 1, paeth][filter]
    }
  }
  const at = (x, y) => [...pixels.subarray(y * row + x * size, y * row + x * size + 3)]
  /** How many pixels of a rectangle differ from its first one. */
  const ink = (x, y, w, h) => {
    const ground = at(x, y).join()
    let count = 0
    for (let i = x; i < x + w; i++) for (let j = y; j < y + h; j++) if (at(i, j).join() !== ground) count++
    return count
  }
  return { width, height, pixels, at, ink }
}

/** How many pixels of two pictures differ. */
function differ(a, b) {
  let count = 0
  for (let i = 0; i < a.pixels.length; i += a.pixels.length / a.width / a.height) {
    if (a.pixels[i] !== b.pixels[i] || a.pixels[i + 1] !== b.pixels[i + 1] || a.pixels[i + 2] !== b.pixels[i + 2]) count++
  }
  return count
}

const failures = []
const check = (name, isTrue, more = '') => {
  console.log(`${isTrue ? 'ok  ' : 'FAIL'} ${name}${more === '' ? '' : ` (${more})`}`)
  if (!isTrue) failures.push(name)
}

try {
  const portFile = join(profile, 'DevToolsActivePort')
  await until('Chrome starts', () => stat(portFile).then(() => true, () => false))
  const port = (await readFile(portFile, 'utf8')).split('\n')[0]
  const tab = await Tab.open(port)

  await tab.start('window', 520, 760, 2)
  const first = await tab.look('window')
  check('the canvas has the pixels of the screen', first.width === 1040 && first.height === 1520)
  check('the page draws once and then rests', await tab.frames() < 12, await tab.frames())
  check('there is text at the top', first.ink(48, 48, 120, 30) > 100, first.ink(48, 48, 120, 30))
  check('the title is that of the program', await tab.run('document.title') === 'Widgets')

  // The empty field is the first of the two under the heading "Text".
  const cursor = () => tab.run('getComputedStyle(document.elementFromPoint(60, 60)).cursor')
  let field = null
  for (let y = 60; y < 300 && !field; y += 6) {
    await tab.mouse('mouseMoved', 60, y)
    await wait(40)
    if (await cursor() === 'text') field = y + 8
  }
  check('the pointer changes over a field', field !== null, field ?? 'never')
  await tab.click(60, field)
  const empty = await tab.look('window-focus')
  check('a click gives a field the focus', differ(first, empty) > 100, differ(first, empty))
  for (const letter of 'Hello') await tab.key(letter, `Key${letter.toUpperCase()}`)
  const typed = await tab.look('window-typed')
  check('letters are typed', differ(empty, typed) > 300, differ(empty, typed))
  await tab.key('a', 'KeyA', 2)
  await tab.key('Backspace', 'Backspace')
  await tab.ask('Input.imeSetComposition', { text: 'にほ', selectionStart: 2, selectionEnd: 2 })
  const composed = await tab.look('window-composed')
  await tab.ask('Input.insertText', { text: '日本' })
  const chosen = await tab.look('window-chosen')
  check('a text that is composed is shown', differ(empty, composed) > 100, differ(empty, composed))
  check('and replaced by what was chosen', differ(composed, chosen) > 100, differ(composed, chosen))

  // What a screen reader finds, as Chrome tells it to the system.
  const found = async (role, name) => {
    await tab.rest()
    await wait(200)
    const { nodes } = await tab.ask('Accessibility.getFullAXTree')
    return nodes.filter(node => !node.ignored && node.role.value === role && (name === undefined || node.name?.value === name))
      .map(node => ({ value: node.value?.value, ...Object.fromEntries((node.properties ?? []).map(({ name, value }) => [name, value.value])) }))
  }
  const count = async (role, name) => (await found(role, name)).length
  for (const [role, name] of [['button', 'Save'], ['checkbox', 'Newsletter'], ['textbox', 'Name'], ['StaticText', 'Row 1']]) {
    check(`a screen reader finds the ${role} "${name}"`, await count(role, name) === 1, await count(role, name))
  }
  const short = value => (Number.isFinite(value) ? Number(value.toFixed(2)) : value)
  const values = async role => (await found(role)).map(({ value }) => short(value)).join()
  check('and what is in the fields', (await values('textbox')).endsWith('日本,Ada Lovelace'), await values('textbox'))
  await tab.run(`{ const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain', 'old')
    document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true })) }`)
  await tab.key('Insert', 'Insert', 8)
  check('Shift and Insert are for the browser, and paste no text from before', (await values('textbox')).endsWith('日本old,Ada Lovelace'),
    await values('textbox'))
  for (let i = 0; i < 3; i++) await tab.key('Backspace', 'Backspace')
  check('and where the sliders are', await values('slider') === '0,0.4,1', await values('slider'))
  const active = () => tab.run('document.getElementById(document.activeElement.getAttribute("aria-activedescendant"))?.ariaLabel ?? ""')
  check('and which one has the keyboard', await active() === 'Name', await active())
  const isOn = async name => (await found('checkbox', name))[0]?.checked
  const part = name => `document.querySelector('[role=checkbox][aria-label="${name}"]')`
  const unset = await tab.look('window-unset')
  await tab.run(`${part('Newsletter')}.click()`)
  const set = await tab.look('window-set')
  check('it can press what it finds', await isOn('Newsletter') === 'true', await isOn('Newsletter'))
  check('and the page shows that', differ(unset, set) > 100, differ(unset, set))
  const box = await tab.run(`{ const { x, y, width, height } = ${part('Newsletter')}.getBoundingClientRect(); [x + 8, y + height / 2] }`)
  await tab.click(...box)
  check('what it finds is where the page shows it, and a mouse presses once', await isOn('Newsletter') === 'false', box)
  await tab.run(`{ const slider = document.querySelectorAll('input[type=range]')[1]
    slider.value = 0.8
    slider.dispatchEvent(new Event('input', { bubbles: true })) }`)
  check('it can set a slider', Math.abs(Number((await values('slider')).split(',')[1]) - 0.8) < 0.06, await values('slider'))
  await tab.run(`document.querySelectorAll('input[type=range]')[0].focus()`)
  await wait(300)
  check('the keyboard stays with the page', await tab.run('document.activeElement.localName') === 'textarea')
  for (let i = 0; i < 20 && await active() !== 'Newsletter'; i++) await tab.key('Tab', 'Tab').then(() => wait(250))
  check('Tab takes it along', await active() === 'Newsletter', await active())

  // A reader that comes to something has the browser scroll to it. The rows of the area at the bottom.
  const row = name => `[...document.querySelectorAll('[id^=organza-]')].find(e => e.textContent === '${name}')`
  const lies = name => tab.run(`{ const { y, height } = ${row(name)}.getBoundingClientRect(); y + height / 2 }`)
  const resting = await tab.look('window-before-reader')
  const [top, away] = [await lies('Row 1'), await lies('Row 12')]
  check('a row out of view is not where the page shows something', away > 760, away)
  for (const [name, block] of [['Row 12', 'center'], ['Row 1', 'nearest'], ['Row 9', 'start'], ['Row 1', 'end']]) {
    await tab.run(`${row(name)}.scrollIntoView({ block: '${block}' })`)
    await tab.rest()
    await wait(300)
    const at = await lies(name)
    check(`the page shows ${name} to a reader that comes to it`, at > top - 20 && at < 760, at)
    if (name === 'Row 12') check('and draws it', differ(resting, await tab.look('window-reader')) > 300)
  }
  // It is at the edge of the area then: the space above the first row stays out of view.
  const back = top - await lies('Row 1')
  check('and the first row is back at the top', back > -2 && back < 12, back)

  // The wheel, over the same rows.
  const low = Math.round(top + 50)
  await tab.mouse('mouseMoved', 200, low)
  await tab.rest()
  const before = await tab.look('window-before-scroll')
  await tab.mouse('mouseWheel', 200, low, { deltaX: 0, deltaY: 120 })
  const scrolled = await tab.look('window-scrolled')
  check('the wheel scrolls', differ(before, scrolled) > 300, differ(before, scrolled))

  const finger = (type, ...places) =>
    tab.ask('Input.dispatchTouchEvent', { type, touchPoints: places.map(([x, y]) => ({ x, y })) })
  await finger('touchStart', [200, low + 10])
  for (let y = low; y >= low - 30; y -= 10) await finger('touchMove', [200, y])
  await finger('touchEnd')
  const thrown = await tab.look('window-finger')
  check('a finger scrolls too', differ(scrolled, thrown) > 300, differ(scrolled, thrown))

  const drawn = await tab.frames()
  await wait(1500)
  check('a page that stands still draws nothing but its caret', await tab.frames() - drawn < 6, await tab.frames() - drawn)

  await tab.start('window', 520, 760, 1, true)
  const dark = await tab.look('window-dark')
  check('dark pages are dark', dark.at(4, 4).every(channel => channel < 80), dark.at(4, 4))

  await tab.start('text', 760, 900, 2)
  const scripts = await tab.look('text')
  check('the page of scripts has ink', scripts.ink(0, 0, scripts.width, scripts.height) > 5000)

  // A list under a header and a card that blur what is behind them. Between two rows of the list there is
  // a gap with sharp edges, which is not one under the card.
  await tab.start('glass', 480, 560, 2)
  const glass = await tab.look('glass')
  const jump = (picture, x, from, to) => {
    let most = 0
    for (let y = from; y < to; y++) {
      const [above, below] = [picture.at(x, y), picture.at(x, y + 1)]
      most = Math.max(most, ...above.map((channel, i) => Math.abs(channel - below[i])))
    }
    return most
  }
  check('the edges of the list are sharp', jump(glass, 80, 790, 1030) > 60, jump(glass, 80, 790, 1030))
  check('and blurred under the card', jump(glass, 800, 800, 1025) < 12, jump(glass, 800, 800, 1025))
  const inked = []
  for (let x = 40; x < 700; x++) for (let y = 40; y < 130; y++) {
    const colour = glass.at(x, y)
    if (Math.max(...colour) - Math.min(...colour) > 120) inked.push(colour)
  }
  const [start, end] = [inked[0] ?? [], inked.at(-1) ?? []]
  check('the heading goes from one colour to another', start[2] > start[0] + 60 && end[0] > end[2] + 60, `${start} to ${end}`)
  const still = await tab.frames()
  await wait(1000)
  check('a page with a blur rests too', await tab.frames() === still, await tab.frames() - still)
  await tab.mouse('mouseMoved', 200, 300)
  await tab.mouse('mouseWheel', 200, 300, { deltaX: 0, deltaY: 90 })
  const moved = await tab.look('glass-scrolled')
  const header = [300, 150]
  check('what moves behind a blur shows in it', moved.at(...header).join() !== glass.at(...header).join(),
    `${glass.at(...header)} to ${moved.at(...header)}`)

  // Twelve small pictures, each of a shader of its own, over a large one. The second of them is clicked.
  await tab.start('backgrounds', 1000, 640, 1, false, false)
  await wait(1500)
  const satin = await tab.look('backgrounds', false)
  const flat = [...Array(12).keys()].filter(index => satin.ink(50 + index * 77, 532, 50, 30) < 60)
  check('each of the backgrounds is drawn', flat.length === 0 && satin.ink(400, 200, 500, 200) > 50_000, `flat: ${flat}`)
  await wait(700)
  check('and moves', differ(satin, await tab.look('backgrounds-later', false)) > 100_000)
  for (const type of ['mousePressed', 'mouseReleased']) await tab.mouse(type, 155, 548, { button: 'left', clickCount: 1 })
  await wait(1200)
  const [r, g, b] = (await tab.look('backgrounds-borealis', false)).at(500, 500)
  check('another one comes with a click', r < 0x40 && b < 0xa0, [r, g, b])

  check('the console is quiet', tab.lines.length === 0, tab.lines.join('\n') || 'nothing')
  const size = async name => `${name} ${((await stat(join(programs, `${name}.wasm`))).size / 1e6).toFixed(2)} MB`
  console.log(await size('window'), await size('text'), await size('glass'), await size('backgrounds'))
} catch (error) {
  failures.push(error.message)
  console.error(error, said.split('\n').slice(-20).join('\n'))
} finally {
  browser.kill()
  await new Promise(gone => (browser.exitCode === null ? browser.once('exit', gone) : gone()))
  server.close()
  await rm(profile, { recursive: true, force: true, maxRetries: 5 })
}
process.exit(failures.length ? 1 : 0)
