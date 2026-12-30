// Uses the example programs on the phone that start.sh started: with fingers, the keyboard on the screen and the keys of
// a real one. What is there is read from pictures of the screen.
//
//     node crates/organza-linux/tests/phone/use.mjs <folder with window.apk and text.apk> <folder for the pictures>
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { inflateSync } from 'node:zlib'

const [apps, pictures] = process.argv.slice(2)
const ADB = join(process.env.ANDROID_HOME, 'platform-tools/adb')
const PACKAGE = 'org.organza.phone'
const wait = time => new Promise(done => setTimeout(done, time))
const adb = (...words) => execFileSync(ADB, words, { maxBuffer: 1 << 28 })
const shell = (...words) => adb('shell', ...words).toString()

/** The pixels of a PNG file of the screen, with four channels of 8 bits. */
function picture(file) {
  const [width, height] = [file.readUInt32BE(16), file.readUInt32BE(20)]
  const size = { 2: 3, 6: 4 }[file[25]]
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
  return { width, height, at: (x, y) => [...pixels.subarray(y * row + x * size, y * row + x * size + 3)] }
}

function look(name) {
  const file = adb('exec-out', 'screencap', '-p')
  writeFileSync(join(pictures, `${name}.png`), file)
  return picture(file)
}

/** How many pixels between two heights `counts` says yes to. */
function count({ width }, [top, bottom], counts) {
  let sum = 0
  for (let y = Math.round(top); y < Math.round(bottom); y++) for (let x = 0; x < width; x++) if (counts(x, y)) sum++
  return sum
}
const far = (a, b, most = 24) => a.some((value, i) => Math.abs(value - b[i]) > most)
const differ = (a, b, rows) => count(a, rows, (x, y) => far(a.at(x, y), b.at(x, y)))

const failures = []
const check = (name, isTrue, more = '') => {
  console.log(`${isTrue ? 'ok  ' : 'FAIL'} ${name}${more === '' ? '' : ` (${more})`}`)
  if (!isTrue) failures.push(name)
}
const runs = () => shell(`pidof ${PACKAGE} || true`).trim()
const open = async name => {
  // Each app is signed with a key of its own, so one does not replace another.
  shell(`pm uninstall ${PACKAGE} || true`)
  adb('install', join(apps, `${name}.apk`))
  shell('am', 'start', '-W', '-n', `${PACKAGE}/org.organza.OrganzaActivity`)
  await wait(4000)
}
const stop = () => shell('am', 'force-stop', PACKAGE)

try {
  adb('logcat', '-c')
  await open('text')
  const text = look('text')
  check('the program with the scripts runs', runs() !== '')
  check('it shows them', count(text, [100, text.height / 2], (x, y) => far(text.at(x, y), text.at(2, y))) > 20_000)
  stop()

  await open('window')
  check('the program with the page runs', runs() !== '')
  const first = look('1-page')
  // The dark button is the first thing of its colour. The page is laid out in points from there.
  const density = Number(shell('wm density').match(/\d+/g).at(-1)) / 160
  const isDark = (x, y) => !far(first.at(x, y), [15, 23, 42])
  let button = 0
  for (let y = 0; y < first.height && !button; y++) {
    if (count(first, [y, y + 1], isDark) > 30 * density && count(first, [y + 30, y + 31], isDark) > 20 * density) button = y
  }
  check('the page has its button', button > 0, button)
  check('the colour of the page goes from edge to edge', !far(first.at(5, 5), first.at(5, first.height - 5), 2))
  const row = points => button + points * density
  const tap = (x, points) => shell('input', 'tap', Math.round(x * density), Math.round(row(points)))
  const [field, list] = [[91, 133], [560, 660]].map(rows => rows.map(row))

  const isShown = () => /mInputShown=true/.test(shell('dumpsys input_method'))
  check('no keyboard is shown at first', !isShown())
  tap(100, 112)
  await wait(3000)
  check('a tap on a field brings the keyboard', isShown())
  const empty = look('2-keyboard')
  shell('input', 'text', 'Hix')
  shell('input', 'keyevent', 'KEYCODE_DEL')
  await wait(1000)
  const typed = look('3-typed')
  check('the keys of a real keyboard type', differ(empty, typed, field) > 200, differ(empty, typed, field))
  // A letter in the middle row of the keyboard on the screen.
  shell('input', 'tap', Math.round(first.width / 2), Math.round(first.height * 0.81))
  await wait(1000)
  const pressed = look('4-pressed')
  check('the keyboard on the screen types', differ(typed, pressed, field) > 50, differ(typed, pressed, field))
  tap(360, 20)
  await wait(2000)
  check('a tap beside the field sends it away', !isShown())

  const before = look('5-before')
  shell('input', 'swipe', Math.round(200 * density), Math.round(list[1] - 20), Math.round(200 * density), Math.round(list[0]), 300)
  await wait(3000)
  const scrolled = look('6-scrolled')
  check('a finger scrolls', differ(before, scrolled, list) > 300, differ(before, scrolled, list))

  // A page at rest costs nothing.
  const pid = runs()
  const spent = () => shell(`cat /proc/${pid}/stat`).split(') ')[1].split(' ').slice(11, 13).map(Number).reduce((a, b) => a + b)
  const start = spent()
  await wait(10_000)
  check('a page at rest needs no processor', spent() - start <= 3, `${spent() - start} hundredths of a second in 10 s`)

  shell('settings', 'put', 'system', 'accelerometer_rotation', '0')
  shell('settings', 'put', 'system', 'user_rotation', '1')
  await wait(4000)
  const wide = look('7-wide')
  check('it turns with the phone', wide.width > wide.height)
  check('and shows the page there', count(wide, [100, wide.height - 100], (x, y) => far(wide.at(x, y), wide.at(2, y))) > 10_000)
  shell('settings', 'put', 'system', 'user_rotation', '0')
  await wait(3000)

  shell('input', 'keyevent', 'KEYCODE_HOME')
  await wait(3000)
  check('the program lives on when it is not seen', runs() === pid)
  shell('am', 'start', '-W', '-n', `${PACKAGE}/org.organza.OrganzaActivity`)
  await wait(3000)
  const back = look('8-back')
  const page = [button - 60, first.height * 0.9]
  check('the page is there again as it was', differ(scrolled, back, page) < 300, differ(scrolled, back, page))
  shell('input', 'keyevent', 'KEYCODE_BACK')
  await wait(2000)
  check('the back key leaves the app', !/topResumedActivity.*organza/.test(shell('dumpsys activity activities')))
  stop()

  // As TalkBack uses it: see Reader.java.
  const read = shell('am', 'instrument', '-w', `${PACKAGE}/.Reader`)
  const lines = read.split('\n').filter(line => /^(ok|FAIL) /.test(line)).map(line => [line.slice(5).trim(), line.startsWith('ok')])
  lines.forEach(([name, isTrue]) => check(name, isTrue))
  check('the test of what a screen reader finds ran', lines.length > 10, lines.length || read)

  shell('cmd', 'uimode', 'night', 'yes')
  await open('window')
  const dark = look('dark')
  check('it is dark when the phone is', dark.at(5, Math.round(dark.height / 2)).every(value => value < 60))
} finally {
  writeFileSync(join(pictures, 'log.txt'), adb('logcat', '-d', '-v', 'brief', 'organza:V', 'AndroidRuntime:V', 'DEBUG:V', 'libc:W', 'vulkan:V', 'linker:V', '*:E'))
}
console.log(failures.length ? `${failures.length} of the checks failed` : 'all of the checks are ok')
process.exit(failures.length ? 1 : 0)
