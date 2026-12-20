import { applyGraphicsPreset, graphicsPresets, matchesPreset, presetHistory } from '../graphics-presets'
import { t } from '../i18n'
import { el, settingValue, tx } from '../render'
import { createScene, type Scene } from '../scene'
import { state } from '../state'
import { views } from '../views'

// The home screen: the sun is the graphics preset, and it sets while the game runs.

let scene: Scene | null | undefined
let shown = ''
let grab: { x: number; y: number } | null = null

const custom = (): boolean => !graphicsPresets().some(matchesPreset)

/** The stop the settings are at, or the one nearest to custom settings. */
function currentStop(): number {
  const list = graphicsPresets()
  const match = list.findIndex(matchesPreset)
  const near = match >= 0 ? match : list.findIndex(item => item.mode === settingValue('upscaler_mode'))
  return near >= 0 ? near : 2
}

export function renderHome(): string {
  shown = ''
  return `<section class="home" aria-label="${tx('Play')}">
    <div class="home-lead"><h1 id="home-title" aria-live="polite"></h1><p id="home-facts"></p>
      <button type="button" class="link-btn" id="home-undo" data-action="undo-preset" hidden>${tx('Undo')}</button></div>
    <div id="home-stops">${graphicsPresets().map((item, i) =>
      `<button type="button" data-stop="${i}" title="${tx(item.hint)}">${tx(item.label)}</button>`).join('')}</div>
    <div id="home-sun" role="slider" tabindex="0" aria-label="${tx('Graphics preset')}" aria-valuemin="0" aria-valuemax="3" hidden></div>
  </section>`
}

function showStop(index: number, own: boolean): void {
  const title = el('home-title')
  if (!title) return
  const item = graphicsPresets()[index]
  const name = own ? t('Custom') : t(item.label)
  const key = index + name
  if (key === shown) return
  shown = key
  for (const old of title.children) {
    old.classList.add('off')
    setTimeout(() => old.remove(), 300)
  }
  const next = document.createElement('span')
  next.textContent = name
  next.className = 'off'
  title.append(next)
  next.getBoundingClientRect()
  next.className = ''
  el('home-facts')!.textContent = own ? '' : t(item.hint)
  el('home-sun')!.setAttribute('aria-valuenow', String(index))
  el('home-sun')!.setAttribute('aria-valuetext', name)
  for (const [i, button] of [...el('home-stops')!.children].entries()) {
    button.setAttribute('aria-pressed', String(!own && i === index))
  }
}

function moved(pos: number, at: { x: number; y: number }): void {
  const sun = el('home-sun')
  if (!sun) return
  sun.style.transform = `translate(${at.x}px,${at.y}px)`
  if (grab) showStop(Math.max(0, Math.min(3, Math.round(pos))), false)
}

function placeStops(): void {
  if (!scene) return
  for (const [i, button] of [...el('home-stops')?.children ?? []].entries()) {
    ;(button as HTMLElement).style.left = scene.at(i).x + 'px'
  }
}

function choose(index: number): void {
  const stop = Math.max(0, Math.min(3, index))
  // Letting go where the settings already are changes nothing.
  if (custom() || stop !== currentStop()) applyGraphicsPreset(graphicsPresets()[stop].id)
  views.updateChrome()
}

export function mountHome(): void {
  const sun = el('home-sun')
  if (!sun) return
  const first = scene === undefined
  if (first) {
    try {
      scene = createScene(el<HTMLCanvasElement>('sky')!, graphicsPresets().length, moved, placeStops)
    } catch (error) {
      console.warn(error)
      scene = null
    }
  }
  el('home-stops')!.classList.toggle('plain', !scene)
  el('home-stops')!.onclick = event => {
    const button = (event.target as Element).closest<HTMLElement>('[data-stop]')
    if (button) choose(Number(button.dataset.stop))
  }
  if (!scene) return
  const sky = scene
  sun.hidden = false
  sky.run(true)
  sky.set(currentStop(), first)
  placeStops()
  sun.onpointerdown = event => {
    if (event.button) return
    sun.setPointerCapture(event.pointerId)
    const [, x, y] = /translate\((.+)px, ?(.+)px\)/.exec(sun.style.transform) ?? ['', '0', '0']
    grab = { x: Number(x) - event.clientX, y: Number(y) - event.clientY }
    sky.hold(true)
  }
  sun.onpointermove = event => {
    if (grab) sky.set(sky.along(event.clientX + grab.x, event.clientY + grab.y))
  }
  sun.onpointerup = sun.onpointercancel = () => {
    if (!grab) return
    grab = null
    sky.hold(false)
    choose(sky.rest())
  }
  sun.onkeydown = event => {
    const by = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[event.key]
    const to = by ? currentStop() + by : event.key === 'Home' ? 0 : event.key === 'End' ? 3 : undefined
    if (to === undefined) return
    event.preventDefault()
    choose(to)
  }
}

/** Runs on every page, so the sky stops when another page covers it. */
export function updateHome(): void {
  const home = state.tab === 'Play' && !state.firstRunPending
  el('app-frame')?.toggleAttribute('data-home', home)
  if (!home) return scene?.run(false)
  if (grab) return
  const stop = currentStop()
  showStop(stop, !state.hardwarePending && state.settingsLoaded && custom())
  const ready = !state.hardwarePending && state.settingsLoaded
  for (const button of el('home-stops')?.children ?? []) (button as HTMLButtonElement).disabled = !ready
  el('home-undo')!.hidden = !presetHistory()?.undo
  scene?.run(true)
  scene?.set(stop)
  scene?.sink(state.process?.active || state.starting ? 1 : 0)
}
