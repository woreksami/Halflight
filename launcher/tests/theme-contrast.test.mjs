import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const css = file => readFileSync(new URL('../src/' + file, import.meta.url), 'utf8')
const rgb = hex => hex.match(/[a-f0-9]{2}/gi).map(pair => parseInt(pair, 16) / 255)
const mix = (a, b, weight) => a.map((channel, i) => channel * weight + b[i] * (1 - weight))

function luminance(rgb) {
  const [r, g, b] = rgb.map(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function readable(label, foreground, background) {
  const a = luminance(foreground)
  const b = luminance(background)
  const contrast = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
  assert.ok(contrast >= 4.5, label + ' contrast ' + contrast.toFixed(2))
}

test('descriptions and warnings are readable on their actual surfaces', () => {
  const tokens = Object.fromEntries([...css('theme.css').matchAll(/--([\w-]+): (#[a-f0-9]{6});/g)].map(m => [m[1], rgb(m[2])]))
  assert.equal(Object.keys(tokens).length, 14)
  assert.match(css('shell.css').split('.profile-note {')[1].split('}')[0], /color: var\(--fg-muted\);/)
  readable('accent text', tokens['accent-fg'], tokens.accent)
  for (const surface of ['bg', 'bg-elevated', 'surface', 'surface-hover']) {
    for (const text of ['fg', 'fg-muted']) readable(text + ' on ' + surface, tokens[text], tokens[surface])
  }
  const page = mix(tokens['bg-elevated'], tokens.surface, 0.82)
  readable('page', tokens['fg-muted'], page)
  readable('experimental', tokens.warn, mix(tokens.warn, page, 0.09))
  for (const ink of ['warn', 'danger']) {
    // Hovered log rows sit on the surface token.
    for (const surface of ['bg', 'surface']) readable('log ' + ink, tokens[ink], tokens[surface])
  }
})

test('the community link uses opaque ink on readable resting and hover backgrounds', () => {
  const shell = css('shell.css')
  const link = shell.split('\n.rail-link {')[1].split('}')[0]
  assert.match(link, /color: var\(--link-fg\);/)
  for (const selector of ['.rail-link']) {
    const rules = shell.split('\n' + selector + ' {')[1].split('}')[0]
    const fg = rules.split('--link-fg: ')[1].split(';')[0]
    for (const key of ['--link-bg', '--link-hi']) {
      const color = rules.split(key + ': ')[1].split(';')[0]
      readable(selector + ' ' + key, rgb(fg), rgb(color))
    }
  }
  for (const tag of ['strong', 'small']) {
    const rules = shell.split('\n.rail-link-text ' + tag + ' {')[1].split('}')[0]
    assert.doesNotMatch(rules, /opacity:|color:|text-overflow: ellipsis/)
  }
})
