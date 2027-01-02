import { App, mountApp, mumuElement } from 'mumulib'
import TinyRepl from './tiny-repl.sfc.html'
import type { DebugViewState, ExampleOption, FramebufferViewState, HighlightSpan, ThemeId, TranscriptEntry } from './types'
import init, { DebugSession, DebugSnapshot, Repl, TapeHostContext, TapeSession, example_source, highlight_source, inspect_tape_summary, run_tape_with_host } from './pkg/tiny_wasm.js'
import './style.css'

customElements.define('tiny-repl', mumuElement(TinyRepl))

type LangId = 'basic' | 'forth' | 'lisp' | 'scheme' | 'logo' | 'c'

const THEME_STORAGE_KEY = 'tiny-languages-theme'
const SLOW_MO_INTERVAL_MS = 1000 / 16

const EMPTY_SCREEN: FramebufferViewState = {
  width: 0,
  height: 0,
  title: '',
  running: false,
  frameSeq: 0,
  rgba: null,
}

const EMPTY_DEBUG: DebugViewState = {
  active: false,
  done: false,
  slowMo: false,
  hitBreakpoint: false,
  breakpoints: [],
  lineBreakpoints: [],
  title: '',
  source: '',
  sourceSpans: [],
  sourceLine: 0,
  funcId: -1,
  pc: -1,
  stepCount: 0,
  frames: '',
  registers: '',
  langState: '',
  output: '',
  value: '',
  error: '',
}

function loadSavedTheme(): ThemeId {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY)
    if (saved === 'solarized-dark' || saved === 'solarized-light') {
      return saved
    }
  } catch {
    // Ignore storage errors in restricted contexts
  }
  return 'solarized-light'
}

function applyTheme(theme: ThemeId): void {
  document.documentElement.dataset.theme = theme
  try {
    localStorage.setItem(THEME_STORAGE_KEY, theme)
  } catch {
    // Ignore storage errors
  }
}

const initialTheme = loadSavedTheme()
applyTheme(initialTheme)

interface ExampleSpec extends ExampleOption {
  autoRun?: boolean
}

const EXAMPLES: Record<LangId, ExampleSpec[]> = {
  basic: [
    { id: 'fibonacci', label: 'Fibonacci (fibonacci.bas)', autoRun: true },
    { id: 'reverse', label: "REVERSE.BAS (People's Computer Co.)" },
  ],
  forth: [{ id: 'fibonacci', label: 'Fibonacci (fibonacci.fs)' }],
  lisp: [
    { id: 'classic_1960', label: 'Classic 1960 LISP (classic_1960.lisp)' },
    { id: 'metacircular', label: 'Metacircular EVAL (metacircular.lisp)' },
    { id: 'diff', label: 'Symbolic Differentiation (diff.lisp)' },
  ],
  scheme: [{ id: 'sicp_demo', label: 'SICP Demo (sicp_demo.scm)' }],
  logo: [
    { id: 'spirograph', label: 'Spirograph (spirograph.logo)' },
    { id: 'koch', label: 'Koch Snowflake (koch.logo)' },
    { id: 'tree', label: 'Fractal Tree (tree.logo)' },
    { id: 'polyspi', label: 'Polyspi Spiral (polyspi.logo)' },
  ],
  c: [
    { id: 'fibonacci', label: 'Fibonacci (fibonacci.c)' },
    { id: 'quicksort', label: 'Quicksort (quicksort.c)' },
  ],
}

const BANNERS: Record<LangId, string> = {
  basic:
    'Tiny BASIC (1975) — enter numbered lines (10 PRINT 6*7), LIST, RUN, CLEAR, or an immediate statement.',
  forth:
    'Forth-2012 Core — stack persists across lines; define words with : SQUARE DUP * ;',
  lisp:
    'McCarthy LISP 1.5 (1960) — try (DEFUN SQ (X) (TIMES X X)) then (SQ 7)',
  scheme:
    'R7RS-small Scheme (bignums, rationals, complex, hygienic macros) — try (expt 2 100) or (define ...)',
  logo:
    'UCBLogo Turtle Graphics — try REPEAT 36 [REPEAT 4 [FD 80 RT 90] RT 10] or CS to clear.',
  c:
    'ANSI C89 (ISO C90) — define functions/structs (`int sq(int x) { return x*x; }`), evaluate expressions (`sq(7)`), or load a full example.',
}


interface HostDisplaySpec {
  width: number
  height: number
  stride?: number
  format?: 'mono1' | 'rgba32'
  title?: string
}

interface HostBundle {
  name?: string
  description?: string
  display?: HostDisplaySpec
  init?: (ctx: TapeHostContext) => void
  functions?: Record<string, (ctx: TapeHostContext, ...args: number[]) => number | void>
  fallback?: (ctx: TapeHostContext, symbol: string, args: number[]) => number | undefined
}

interface TinyVMHandle {
  readonly running: boolean
  readonly frame: number
  readonly instrs: number
  readonly memorySize: number
  readonly fbWidth: number
  readonly fbHeight: number
  readonly fbAddr: number
  readonly fbStride: number
  readonly mouseX: number
  readonly mouseY: number
  readonly mouseDown: boolean
  readonly a5: number
  readonly aiActive: boolean
  readonly aiError: string
  globals(): string[]
  globalAddr(name: string): number
  readU8(addr: number): number
  readI16LE(addr: number): number
  readI32LE(addr: number): number
  readU16(addr: number): number
  readI16(addr: number): number
  readU32(addr: number): number
  readI32(addr: number): number
  readBytes(addr: number, len: number): Uint8Array
  readRect(addr: number): { top: number; left: number; bottom: number; right: number }
  readPStr(addr: number): string
  readCStr(addr: number, maxLen?: number): string
  readPixel(x: number, y: number): boolean
  writeU8(addr: number, val: number): void
  writeI16LE(addr: number, val: number): void
  writeI32LE(addr: number, val: number): void
  writeU16(addr: number, val: number): void
  writeI16(addr: number, val: number): void
  writeU32(addr: number, val: number): void
  writeI32(addr: number, val: number): void
  setMouse(x: number, y: number, down: boolean): void
  click(x: number, y: number, holdMs?: number): Promise<void>
  keyDown(key: string, mods?: { shift?: boolean; meta?: boolean; alt?: boolean; ctrl?: boolean }): void
  keyUp(key: string): void
  keyPress(key: string, holdMs?: number, mods?: { shift?: boolean; meta?: boolean; alt?: boolean; ctrl?: boolean }): Promise<void>
  step(maxInstrs?: number): boolean
  setAI(fnOrCode: ((vm: TinyVMHandle, frame: number) => void) | string): void
  clearAI(): void
}

interface ActiveHost {
  name: string
  fnCount: number
  display?: HostDisplaySpec
  init?: (ctx: TapeHostContext) => void
  dispatch: (ctx: TapeHostContext, symbol: string, args: number[]) => number | undefined
}

interface AppState {
  language: LangId
  prompt: string
  status: string
  transcripts: Record<LangId, TranscriptEntry[]>
  svg: string
  screen: FramebufferViewState
  showBytecode: boolean
  disasm: string
  disasmTitle: string
  theme: ThemeId
  themeMenuOpen: boolean
  loadedTapes: ExampleOption[]
  selectedExampleId: string
  hostName: string
  debug: DebugViewState
}

class ReplApp extends App<AppState> {
  static state: AppState = {
    language: 'c',
    prompt: 'c89> ',
    status: 'Loading WebAssembly…',
    transcripts: {
      basic: [],
      forth: [],
      lisp: [],
      scheme: [],
      logo: [],
      c: [],
    },
    svg: '',
    screen: EMPTY_SCREEN,
    showBytecode: false,
    disasm: '',
    disasmTitle: '',
    theme: initialTheme,
    themeMenuOpen: false,
    loadedTapes: [],
    selectedExampleId: '',
    hostName: '',
    debug: EMPTY_DEBUG,
  }

  #ready = false
  #nextKey = 1
  #sessions: Partial<Record<LangId, Repl>> = {}
  #debugSession: DebugSession | null = null
  #debugTitle = ''
  #debugSource = ''
  #debugSourceSpans: HighlightSpan[] = []
  #debugEntryKey: string | null = null
  #breakpoints: Set<string> = new Set()
  #loadedTapeStore: Map<string, { name: string; bytes: Uint8Array }> = new Map()
  #activeHost: ActiveHost | null = null
  #liveTape: TapeSession | null = null
  #liveTapeName = ''
  #liveTapeEntryKey: string | null = null
  #liveTapeLastOut = ''
  #liveRaf: number | null = null
  #frameSeq = 0
  #aiFn: ((vm: TinyVMHandle, frame: number) => void) | null = null
  #aiFrame = 0
  #aiError = ''
  #lineBreakpoints: Set<number> = new Set()
  #slowMoTimer: number | null = null

  get banner(): string {
    return BANNERS[this.state.language]
  }

  get examples(): ExampleOption[] {
    return [...EXAMPLES[this.state.language], ...this.state.loadedTapes]
  }

  get entries(): TranscriptEntry[] {
    return this.state.transcripts[this.state.language]
  }

  get showCanvas(): boolean {
    return this.state.language === 'logo' || (this.state.screen.width > 0 && this.state.screen.rgba !== null)
  }

  #highlight(lang: LangId, text: string): HighlightSpan[] {
    if (!this.#ready || !text || text.startsWith('[')) return []
    try {
      return JSON.parse(highlight_source(lang, text)) as HighlightSpan[]
    } catch {
      return []
    }
  }

  #session(lang: LangId): Repl {
    let repl = this.#sessions[lang]
    if (!repl) {
      repl = new Repl(lang)
      this.#sessions[lang] = repl
    }
    return repl
  }

  #stopSlowMoTimer(): void {
    if (this.#slowMoTimer !== null) {
      window.clearInterval(this.#slowMoTimer)
      this.#slowMoTimer = null
    }
  }

  #clearDebug(): void {
    this.#stopSlowMoTimer()
    if (this.#debugSession) {
      this.#debugSession.free()
      this.#debugSession = null
    }
    this.#debugTitle = ''
    this.#debugSource = ''
    this.#debugSourceSpans = []
    this.#debugEntryKey = null
    this.#breakpoints.clear()
    this.#lineBreakpoints.clear()
  }

  #applyDebugSnapshot(snap: DebugSnapshot): void {
    const lang = this.state.language
    const disasm = snap.disasm
    const svg = snap.svg
    const stepCount = Number(snap.step_count)
    const outText = snap.output
    const valText = snap.value
    const errText = snap.error
    const fbW = snap.fb_width
    const fbH = snap.fb_height
    const fbBytes = fbW > 0 && fbH > 0 ? snap.fb_rgba : null
    if (snap.done) {
      this.#stopSlowMoTimer()
    }
    const debug: DebugViewState = {
      active: true,
      done: snap.done,
      slowMo: !snap.done && this.#slowMoTimer !== null,
      hitBreakpoint: snap.hit_breakpoint,
      breakpoints: [...this.#breakpoints],
      lineBreakpoints: [...this.#lineBreakpoints],
      title: this.#debugTitle,
      source: this.#debugSource,
      sourceSpans: this.#debugSourceSpans,
      sourceLine: snap.source_line,
      funcId: snap.func_id,
      pc: snap.pc,
      stepCount,
      frames: snap.frames,
      registers: snap.registers,
      langState: snap.lang_state,
      output: outText,
      value: valText,
      error: errText,
    }
    snap.free()

    let nextTranscripts = this.state.transcripts
    if (this.#debugEntryKey !== null) {
      const key = this.#debugEntryKey
      const prompt = this.#session(lang).prompt
      const updatedEntry: TranscriptEntry = {
        key,
        prompt,
        display: `[${this.#debugTitle}]`,
        output: outText.replace(/\n$/, ''),
        value: valText ? (lang === 'forth' ? valText : `=> ${valText}`) : '',
        error: errText ? `error: ${errText}` : '',
        meta:
          stepCount > 0
            ? `${stepCount.toLocaleString()} VM instrs${debug.done ? '' : ' (stepping)'}`
            : '',
        disasm,
        displaySpans: [],
        outputSpans: [],
      }
      const existing = this.state.transcripts[lang]
      const idx = existing.findIndex((e) => e.key === key)
      const nextList =
        idx >= 0
          ? [...existing.slice(0, idx), updatedEntry, ...existing.slice(idx + 1)]
          : [...existing, updatedEntry]
      nextTranscripts = { ...this.state.transcripts, [lang]: nextList }
    }

    const nextScreen: FramebufferViewState =
      fbBytes && fbW > 0 && fbH > 0
        ? {
            width: fbW,
            height: fbH,
            title: this.#activeHost?.display?.title || `Screen (${fbW}×${fbH})`,
            running: false,
            frameSeq: ++this.#frameSeq,
            rgba: new Uint8ClampedArray(fbBytes),
          }
        : this.state.screen
    this.update({
      transcripts: nextTranscripts,
      showBytecode: true,
      disasm,
      disasmTitle: this.#debugTitle,
      svg: svg || this.state.svg,
      screen: nextScreen,
      debug,
      status: debug.done
        ? `debug finished (${stepCount.toLocaleString()} steps)`
        : `debugging · step ${stepCount.toLocaleString()}`,
    })
  }

  onMount(): void {
    this.#installVmApi()
    void this.#boot()
  }

  #installVmApi(): void {
    const self = this
    const req = (): TapeSession => {
      if (!self.#liveTape) throw new Error('No live tape session is running')
      return self.#liveTape
    }
    const readU8 = (addr: number): number => req().read_u8(addr)
    const readU16 = (addr: number): number => ((readU8(addr) << 8) | readU8(addr + 1)) & 0xffff
    const readI16 = (addr: number): number => (readU16(addr) << 16) >> 16
    const readU32 = (addr: number): number =>
      (((readU8(addr) << 24) | (readU8(addr + 1) << 16) | (readU8(addr + 2) << 8) | readU8(addr + 3)) >>> 0)
    const readI32 = (addr: number): number => readU32(addr) | 0
    const writeU8 = (addr: number, val: number): void => req().write_u8(addr, val & 0xff)
    const writeU16 = (addr: number, val: number): void => {
      writeU8(addr, (val >>> 8) & 0xff)
      writeU8(addr + 1, val & 0xff)
    }
    const writeU32 = (addr: number, val: number): void => {
      writeU8(addr, (val >>> 24) & 0xff)
      writeU8(addr + 1, (val >>> 16) & 0xff)
      writeU8(addr + 2, (val >>> 8) & 0xff)
      writeU8(addr + 3, val & 0xff)
    }
    const api: TinyVMHandle = {
      get running() { return self.#liveTape !== null && !self.#liveTape.done },
      get frame() { return self.#aiFrame },
      get instrs() { return self.#liveTape ? Number(self.#liveTape.instrs) : 0 },
      get memorySize() { return self.#liveTape ? self.#liveTape.memory_size() : 0 },
      get fbWidth() { return self.#liveTape ? self.#liveTape.fb_width : 0 },
      get fbHeight() { return self.#liveTape ? self.#liveTape.fb_height : 0 },
      get fbAddr() { return self.#liveTape ? self.#liveTape.fb_addr : 0 },
      get fbStride() { return self.#liveTape ? self.#liveTape.fb_stride : 0 },
      get mouseX() { return self.#liveTape ? self.#liveTape.mouse_x() : 0 },
      get mouseY() { return self.#liveTape ? self.#liveTape.mouse_y() : 0 },
      get mouseDown() { return self.#liveTape ? self.#liveTape.mouse_down() : false },
      get a5() {
        if (!self.#liveTape) return 0
        // Classic Mac low-mem CurrentA5 is at 0x0904 (big-endian u32)
        const cur = readU32(0x0904)
        return cur || 0x30000
      },
      get aiActive() { return self.#aiFn !== null },
      get aiError() { return self.#aiError },
      globals: () => {
        if (!self.#liveTape) return []
        try { return JSON.parse(self.#liveTape.global_names_json()) as string[] } catch { return [] }
      },
      globalAddr: (name: string) => (self.#liveTape ? self.#liveTape.global_addr(name) : 0),
      readU8,
      readI16LE: (addr: number) => req().read_i16(addr),
      readI32LE: (addr: number) => req().read_i32(addr),
      readU16,
      readI16,
      readU32,
      readI32,
      readBytes: (addr: number, len: number) => new Uint8Array(req().read_bytes(addr, len)),
      readRect: (addr: number) => ({
        top: readI16(addr),
        left: readI16(addr + 2),
        bottom: readI16(addr + 4),
        right: readI16(addr + 6),
      }),
      readPStr: (addr: number) => {
        const n = readU8(addr)
        let s = ''
        for (let i = 0; i < n; i++) s += String.fromCharCode(readU8(addr + 1 + i))
        return s
      },
      readCStr: (addr: number, maxLen = 256) => {
        let s = ''
        for (let i = 0; i < maxLen; i++) {
          const b = readU8(addr + i)
          if (b === 0) break
          s += String.fromCharCode(b)
        }
        return s
      },
      readPixel: (x: number, y: number) => {
        const s = req()
        const fb = s.fb_addr
        const stride = s.fb_stride
        const w = s.fb_width
        const h = s.fb_height
        if (!fb || !stride || x < 0 || y < 0 || x >= w || y >= h) return false
        const byte = s.read_u8(fb + y * stride + (x >> 3))
        return ((byte >> (7 - (x & 7))) & 1) !== 0
      },
      writeU8,
      writeI16LE: (addr: number, val: number) => req().write_i16(addr, val),
      writeI32LE: (addr: number, val: number) => req().write_i32(addr, val),
      writeU16,
      writeI16: writeU16,
      writeU32,
      writeI32: writeU32,
      setMouse: (x: number, y: number, down: boolean) => {
        if (self.#liveTape) self.#liveTape.set_mouse(x | 0, y | 0, Boolean(down))
        if (self.#debugSession) self.#debugSession.set_mouse(x | 0, y | 0, Boolean(down))
      },
      click: async (x: number, y: number, holdMs = 80) => {
        api.setMouse(x, y, true)
        await new Promise((r) => window.setTimeout(r, holdMs))
        api.setMouse(x, y, false)
      },
      keyDown: (key: string, mods?: { shift?: boolean; meta?: boolean; alt?: boolean; ctrl?: boolean }) => {
        window.dispatchEvent(new KeyboardEvent('keydown', {
          key,
          shiftKey: Boolean(mods?.shift),
          metaKey: Boolean(mods?.meta),
          altKey: Boolean(mods?.alt),
          ctrlKey: Boolean(mods?.ctrl),
          bubbles: true,
        }))
      },
      keyUp: (key: string) => {
        window.dispatchEvent(new KeyboardEvent('keyup', { key, bubbles: true }))
      },
      keyPress: async (key: string, holdMs = 50, mods?: { shift?: boolean; meta?: boolean; alt?: boolean; ctrl?: boolean }) => {
        api.keyDown(key, mods)
        await new Promise((r) => window.setTimeout(r, holdMs))
        api.keyUp(key)
      },
      step: (maxInstrs = 500_000) => req().step_frame(maxInstrs),
      setAI: (fnOrCode: ((vm: TinyVMHandle, frame: number) => void) | string) => {
        self.#aiError = ''
        self.#aiFrame = 0
        if (typeof fnOrCode === 'function') {
          self.#aiFn = fnOrCode
        } else if (typeof fnOrCode === 'string') {
          const trimmed = fnOrCode.trim()
          const compiled = new Function('vm', 'frame', trimmed) as (vm: TinyVMHandle, frame: number) => void
          self.#aiFn = compiled
        } else {
          self.#aiFn = null
        }
      },
      clearAI: () => {
        self.#aiFn = null
        self.#aiError = ''
      },
    }
    ;(window as unknown as { tinyVM: TinyVMHandle }).tinyVM = api
  }

  async #boot(): Promise<void> {
    try {
      await init()
      this.#ready = true
      const repl = this.#session(this.state.language)
      this.update({ prompt: repl.prompt, status: 'WASM ready' })
      await this.#tryLoadDefaultMacHost()
      this.#connectCMCU()
    } catch (err) {
      this.update({ status: `WASM failed: ${String(err)}` })
    }
  }

  async #tryLoadDefaultMacHost(): Promise<void> {
    const params = new URLSearchParams(window.location.search)
    const explicit = params.get('host')
    const candidate = explicit || './local/mac.host.js'
    try {
      const resp = await fetch(candidate, { cache: 'no-store' })
      if (!resp.ok) return
      const ctype = (resp.headers.get('content-type') || '').toLowerCase()
      if (ctype.includes('text/html')) return
      const source = await resp.text()
      if (!source.trim() || source.trimStart().startsWith('<')) return
      const name = candidate.split('/').pop()?.split('?')[0] || 'mac.host.js'
      await this.#activateHostSource(name, source)
    } catch {
      // Optional local host not present — fall back silently with no host loaded
    }
  }

  #cmcuSource: EventSource | null = null
  #cmcuMouseX = 0
  #cmcuMouseY = 0
  #cmcuMouseDown = false

  #connectCMCU(): void {
    if (this.#cmcuSource || typeof EventSource === 'undefined') return
    // Probe /cmcu/status.json first so static deployments without cmcu_server.py stay quiet.
    void fetch('./cmcu/status.json', { cache: 'no-store' })
      .then((r) => {
        if (!r.ok) return
        const es = new EventSource('./cmcu/events.sse')
        this.#cmcuSource = es
        es.onmessage = (ev) => {
          void this.#handleCMCUMessage(ev.data)
        }
        es.onerror = () => {
          // If the server closed this tab because a newer tab connected, stop retrying on 4xx/closed.
          if (es.readyState === EventSource.CLOSED) {
            this.#cmcuSource = null
          }
        }
      })
      .catch(() => {})
  }

  async #handleCMCUMessage(raw: string): Promise<void> {
    let msg: { id?: number; cmd?: string }
    try {
      msg = JSON.parse(raw) as { id?: number; cmd?: string }
    } catch {
      return
    }
    if (typeof msg.id !== 'number' || typeof msg.cmd !== 'string') return
    let reply: Record<string, unknown>
    try {
      reply = await this.#execCMCUCommand(msg.cmd)
    } catch (err) {
      reply = { ok: false, error: String(err) }
    }
    try {
      await fetch('./cmcu/reply.json', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ id: msg.id, ...reply }),
      })
    } catch {
      // Ignore reply failure if server restarted
    }
  }

  #cmcuKeysymToKey(keysym: string): string {
    const map: Record<string, string> = {
      Return: 'Enter',
      KP_Enter: 'Enter',
      BackSpace: 'Backspace',
      Escape: 'Escape',
      Tab: 'Tab',
      space: ' ',
      Left: 'ArrowLeft',
      Right: 'ArrowRight',
      Up: 'ArrowUp',
      Down: 'ArrowDown',
      Delete: 'Delete',
      Shift_L: 'Shift',
      Shift_R: 'Shift',
      Control_L: 'Control',
      Control_R: 'Control',
      Alt_L: 'Alt',
      Alt_R: 'Alt',
      Meta_L: 'Meta',
      Meta_R: 'Meta',
      Super_L: 'Meta',
      Super_R: 'Meta',
      Command: 'Meta',
      Option: 'Alt',
    }
    return map[keysym] ?? keysym
  }

  #parseDurationMs(raw: string): number {
    const s = raw.trim()
    if (s.endsWith('ms')) return Math.max(0, Number(s.slice(0, -2)))
    if (s.endsWith('s')) return Math.max(0, Number(s.slice(0, -1)) * 1000)
    return Math.max(0, Number(s) * 1000)
  }

  async #captureFramebufferPngBase64(): Promise<string> {
    const scr = this.state.screen
    if (!scr.rgba || scr.width <= 0 || scr.height <= 0) {
      throw new Error('no framebuffer active')
    }
    const canvas = document.createElement('canvas')
    canvas.width = scr.width
    canvas.height = scr.height
    const ctx2d = canvas.getContext('2d')
    if (!ctx2d) throw new Error('2d canvas unavailable')
    const img = ctx2d.createImageData(scr.width, scr.height)
    img.data.set(scr.rgba)
    ctx2d.putImageData(img, 0, 0)
    const dataUrl = canvas.toDataURL('image/png')
    return dataUrl.slice(dataUrl.indexOf(',') + 1)
  }

  async #execCMCUCommand(rawLine: string): Promise<Record<string, unknown>> {
    const api = (window as unknown as { tinyVM?: TinyVMHandle }).tinyVM
    if (!api) return { ok: false, error: 'tinyVM not initialized' }

    const trimmed = rawLine.trim()
    const spaceIdx = trimmed.search(/\s/)
    const verb = (spaceIdx < 0 ? trimmed : trimmed.slice(0, spaceIdx)).toLowerCase()
    const rest = spaceIdx < 0 ? '' : trimmed.slice(spaceIdx + 1).trim()
    const args = rest ? rest.split(/\s+/) : []
    const setPtr = (x: number, y: number, down: boolean): void => {
      this.#cmcuMouseX = Math.max(0, Math.min(511, Math.round(x)))
      this.#cmcuMouseY = Math.max(0, Math.min(341, Math.round(y)))
      this.#cmcuMouseDown = down
      api.setMouse(this.#cmcuMouseX, this.#cmcuMouseY, down)
    }
    const waitMs = (ms: number): Promise<void> =>
      new Promise((r) => window.setTimeout(r, ms))
    const num = (s: string | undefined, label: string): number => {
      if (s === undefined) throw new Error(`${verb}: missing ${label}`)
      const n = Number(s)
      if (!Number.isFinite(n)) throw new Error(`${verb}: invalid ${label} ${s}`)
      return n
    }

    switch (verb) {
      case 'snap':
      case 'screenshot': {
        const png_b64 = await this.#captureFramebufferPngBase64()
        return { ok: true, png_b64 }
      }
      case 'status': {
        const entries = this.state.transcripts[this.state.language] ?? []
        const lastEntry = entries.length > 0 ? entries[entries.length - 1] : null
        const trapPc = api.running ? (api.readI32LE(0x414) >>> 0) : 0
        return {
          ok: true,
          result: JSON.stringify({
            running: api.running,
            instrs: api.instrs,
            tape: this.#liveTapeName,
            status: this.state.status,
            trapPc: trapPc ? `0x${trapPc.toString(16)}` : null,
            lastError: lastEntry?.error || null,
          }),
        }
      }
      case 'repl': {
        const n = args.length >= 1 ? Math.max(1, Math.min(50, Math.floor(num(args[0], 'count')))) : 5
        const entries = this.state.transcripts[this.state.language] ?? []
        const tail = entries.slice(-n).map((e) => ({
          display: e.display,
          output: e.output,
          value: e.value,
          error: e.error,
          meta: e.meta,
        }))
        return { ok: true, result: JSON.stringify(tail) }
      }
      case 'trap': {
        const entries = this.state.transcripts[this.state.language] ?? []
        let lastTrap: TranscriptEntry | null = null
        for (let i = entries.length - 1; i >= 0; i--) {
          if (entries[i].error) {
            lastTrap = entries[i]
            break
          }
        }
        const trapPc = api.running ? (api.readI32LE(0x414) >>> 0) : 0
        const cbPc = api.running ? (api.readI32LE(0x410) >>> 0) : 0
        return {
          ok: true,
          result: JSON.stringify({
            running: api.running,
            tape: this.#liveTapeName,
            status: this.state.status,
            trapPc: trapPc ? `0x${trapPc.toString(16)}` : null,
            cbPc: cbPc ? `0x${cbPc.toString(16)}` : null,
            error: lastTrap?.error || null,
            display: lastTrap?.display || null,
            meta: lastTrap?.meta || null,
          }),
        }
      }
      case 'clear': {
        const lang = this.state.language
        this.update({ transcripts: { ...this.state.transcripts, [lang]: [] } })
        return { ok: true }
      }
      case 'regs': {
        if (!api.running) return { ok: false, error: 'regs: no running tape' }
        return {
          ok: true,
          result: JSON.stringify({
            running: true,
            instrs: api.instrs,
            a5: `0x${(api.a5 >>> 0).toString(16)}`,
            sp: `0x${(api.readI32LE(0x400) >>> 0).toString(16)}`,
            d0: `0x${(api.readI32LE(0x404) >>> 0).toString(16)}`,
            a0: `0x${(api.readI32LE(0x408) >>> 0).toString(16)}`,
            a1: `0x${(api.readI32LE(0x40c) >>> 0).toString(16)}`,
            cbPc: `0x${(api.readI32LE(0x410) >>> 0).toString(16)}`,
            trapPc: `0x${(api.readI32LE(0x414) >>> 0).toString(16)}`,
            mouseX: api.mouseX,
            mouseY: api.mouseY,
            mouseDown: api.mouseDown,
          }),
        }
      }
      case 'peek': {
        if (!api.running) return { ok: false, error: 'peek: no running tape' }
        const addr = Math.floor(num(args[0], 'addr')) >>> 0
        const len = args.length >= 2 ? Math.max(1, Math.min(256, Math.floor(num(args[1], 'len')))) : 16
        let hex = ''
        for (let i = 0; i < len; i++) {
          hex += api.readU8(addr + i).toString(16).padStart(2, '0')
        }
        return { ok: true, result: hex }
      }
      case 'load': {
        // Hot-reload ./local/mac.host.js + ./local/<tape> cleanly without reloading the browser tab!
        const tapeArg = args[0]
        if (!tapeArg) return { ok: false, error: 'load: missing tape filename' }
        const tapeUrl = tapeArg.includes('/') ? tapeArg : `./local/${tapeArg}`
        await this.#tryLoadDefaultMacHost()
        const resp = await fetch(tapeUrl, { cache: 'no-store' })
        if (!resp.ok) return { ok: false, error: `load: HTTP ${resp.status} for ${tapeUrl}` }
        const bytes = new Uint8Array(await resp.arrayBuffer())
        const name = tapeArg.split('/').pop() || tapeArg
        this.#runTapeBytes(name, bytes)
        return { ok: true, result: name }
      }
      case 'reset':
      case 'restart': {
        if (!this.#liveTapeName) return { ok: false, error: 'reset: no tape loaded' }
        return await this.#execCMCUCommand(`load ${this.#liveTapeName}`)
      }
      case 'click': {
        const x = args.length >= 2 ? num(args[0], 'x') : this.#cmcuMouseX
        const y = args.length >= 2 ? num(args[1], 'y') : this.#cmcuMouseY
        const holdMs = args.length >= 3 ? this.#parseDurationMs(args[2]) : 80
        setPtr(x, y, true)
        await waitMs(holdMs)
        setPtr(x, y, false)
        return { ok: true }
      }
      case 'doubleclick':
      case 'tripleclick': {
        const times = verb === 'tripleclick' ? 3 : 2
        const x = args.length >= 2 ? num(args[0], 'x') : this.#cmcuMouseX
        const y = args.length >= 2 ? num(args[1], 'y') : this.#cmcuMouseY
        for (let i = 0; i < times; i++) {
          setPtr(x, y, true)
          await waitMs(60)
          setPtr(x, y, false)
          if (i + 1 < times) await waitMs(60)
        }
        return { ok: true }
      }
      case 'move':
      case 'warp': {
        setPtr(num(args[0], 'x'), num(args[1], 'y'), this.#cmcuMouseDown)
        return { ok: true }
      }
      case 'dragwarp': {
        setPtr(num(args[0], 'x'), num(args[1], 'y'), true)
        return { ok: true }
      }
      case 'moveby': {
        setPtr(
          this.#cmcuMouseX + num(args[0], 'dx'),
          this.#cmcuMouseY + num(args[1], 'dy'),
          this.#cmcuMouseDown,
        )
        return { ok: true }
      }
      case 'mousedown': {
        const x = args.length >= 2 ? num(args[0], 'x') : this.#cmcuMouseX
        const y = args.length >= 2 ? num(args[1], 'y') : this.#cmcuMouseY
        setPtr(x, y, true)
        return { ok: true }
      }
      case 'mouseup': {
        const x = args.length >= 2 ? num(args[0], 'x') : this.#cmcuMouseX
        const y = args.length >= 2 ? num(args[1], 'y') : this.#cmcuMouseY
        setPtr(x, y, false)
        return { ok: true }
      }
      case 'drag': {
        const x1 = num(args[0], 'x1')
        const y1 = num(args[1], 'y1')
        const x2 = num(args[2], 'x2')
        const y2 = num(args[3], 'y2')
        setPtr(x1, y1, true)
        const steps = 8
        for (let i = 1; i <= steps; i++) {
          await waitMs(25)
          setPtr(x1 + ((x2 - x1) * i) / steps, y1 + ((y2 - y1) * i) / steps, true)
        }
        await waitMs(25)
        setPtr(x2, y2, false)
        return { ok: true }
      }
      case 'type': {
        if (!rest) return { ok: false, error: 'type: missing text' }
        let text = rest
        if (
          text.length >= 2 &&
          ((text.startsWith('"') && text.endsWith('"')) ||
            (text.startsWith("'") && text.endsWith("'")))
        ) {
          text = text.slice(1, -1)
        }
        for (const ch of text) {
          await api.keyPress(ch === '\r' || ch === '\n' ? 'Enter' : ch, 35)
          await waitMs(25)
        }
        return { ok: true }
      }
      case 'key': {
        if (!args[0]) return { ok: false, error: 'key: missing keysym' }
        const holdMs = args[1] ? this.#parseDurationMs(args[1]) : 50
        await api.keyPress(this.#cmcuKeysymToKey(args[0]), holdMs)
        return { ok: true }
      }
      case 'keydown': {
        if (!args[0]) return { ok: false, error: 'keydown: missing keysym' }
        api.keyDown(this.#cmcuKeysymToKey(args[0]))
        return { ok: true }
      }
      case 'keyup': {
        if (!args[0]) return { ok: false, error: 'keyup: missing keysym' }
        api.keyUp(this.#cmcuKeysymToKey(args[0]))
        return { ok: true }
      }
      case 'chord': {
        if (args.length < 2) return { ok: false, error: 'chord: expected <modifier> <key>' }
        const mod = args[0].toLowerCase()
        const mods = {
          meta: mod.includes('meta') || mod.includes('cmd') || mod.includes('command') || mod.includes('super'),
          shift: mod.includes('shift'),
          alt: mod.includes('alt') || mod.includes('opt'),
          ctrl: mod.includes('ctrl') || mod.includes('control'),
        }
        await api.keyPress(this.#cmcuKeysymToKey(args[1]), 60, mods)
        return { ok: true }
      }
      default:
        return { ok: false, error: `unknown command '${verb}'` }
    }
  }

  toggleThemeMenu(): void {
    this.update({ themeMenuOpen: !this.state.themeMenuOpen })
  }

  setTheme(event: CustomEvent<{ theme: ThemeId }>): void {
    const theme = event.detail.theme
    applyTheme(theme)
    this.update({ theme, themeMenuOpen: false })
  }

  selectLanguage(event: CustomEvent<{ lang: LangId }>): void {
    this.#clearDebug()
    const language = event.detail.lang
    const prompt = this.#ready ? this.#session(language).prompt : `${language}> `
    const list = this.state.transcripts[language]
    const lastWithDisasm = [...list].reverse().find((e) => e.disasm)
    this.update({
      language,
      prompt,
      debug: EMPTY_DEBUG,
      disasm: lastWithDisasm?.disasm ?? '',
      disasmTitle: lastWithDisasm?.display ?? '',
    })
  }

  toggleBytecode(): void {
    this.update({ showBytecode: !this.state.showBytecode })
  }

  inspectEntry(event: CustomEvent<{ key: string }>): void {
    const list = this.state.transcripts[this.state.language]
    const found = list.find((e) => e.key === event.detail.key)
    if (!found || !found.disasm) return
    this.update({
      showBytecode: true,
      disasm: found.disasm,
      disasmTitle: found.display,
    })
  }

  evalCode(event: CustomEvent<{ code: string }>): void {
    if (!this.#ready) return
    this.#runSnippet(event.detail.code)
  }

  runExample(event: CustomEvent<{ id: string }>): void {
    if (!this.#ready) return
    const exId = event.detail.id
    this.update({ selectedExampleId: exId })
    const loaded = this.#loadedTapeStore.get(exId)
    if (loaded) {
      this.#runTapeBytes(loaded.name, loaded.bytes)
      return
    }
    this.#clearDebug()
    const lang = this.state.language
    const spec = EXAMPLES[lang].find((e) => e.id === exId)
    const src = example_source(lang, exId)
    if (!src) return
    this.update({ debug: EMPTY_DEBUG })
    this.#session(lang).reset()
    this.#runSnippet(src, `[example: ${exId}]`)
    if (spec?.autoRun) {
      this.#runSnippet('RUN')
    }
  }

  #startDebugSession(lang: LangId, src: string, title: string): void {
    this.#clearDebug()
    try {
      const session = new DebugSession(lang, src)
      this.#debugSession = session
      this.#debugTitle = title
      this.#debugSource = src
      this.#debugSourceSpans = JSON.parse(highlight_source(lang, src)) as HighlightSpan[]
      this.#debugEntryKey = String(this.#nextKey++)
      this.#applyDebugSnapshot(session.snapshot())
    } catch (err) {
      this.update({ status: `debug error: ${String(err)}` })
    }
  }

  debugExample(event: CustomEvent<{ id: string }>): void {
    if (!this.#ready) return
    const exId = event.detail.id
    this.update({ selectedExampleId: exId })
    const loaded = this.#loadedTapeStore.get(exId)
    if (loaded) {
      this.#debugTapeBytes(loaded.name, loaded.bytes)
      return
    }
    const lang = this.state.language
    const src = example_source(lang, exId)
    if (!src) return
    this.#startDebugSession(lang, src, `debug: ${exId}`)
  }



  loadHostFile(event: CustomEvent<{ name: string; source: string }>): void {
    if (!this.#ready) return
    void this.#activateHostSource(event.detail.name, event.detail.source)
  }

  async #activateHostSource(filename: string, source: string): Promise<void> {
    const blob = new Blob([source], { type: 'text/javascript' })
    const url = URL.createObjectURL(blob)
    try {
      const mod = (await import(/* @vite-ignore */ url)) as { default?: HostBundle } & HostBundle
      const bundle: HostBundle = mod.default ?? mod
      const fns = bundle.functions ?? {}
      const fallback = typeof bundle.fallback === 'function' ? bundle.fallback : undefined
      const initFn = typeof bundle.init === 'function' ? bundle.init : undefined
      const fnNames = Object.keys(fns).filter((k) => typeof fns[k] === 'function')
      if (fnNames.length === 0 && !fallback) {
        throw new Error('host module must export `functions: { ... }` or `fallback(ctx, symbol, args)`')
      }
      const name = bundle.name?.trim() || filename.replace(/\.(m?js)$/, '')
      const dispatch = (
        ctx: TapeHostContext,
        symbol: string,
        args: number[],
      ): number | undefined => {
        const direct = fns[symbol]
        if (typeof direct === 'function') {
          const r = direct(ctx, ...args)
          return typeof r === 'number' ? r : 0
        }
        // Also match stripped arity suffix (e.g. `softworks_mul16#2` -> `softworks_mul16`)
        const hashIdx = symbol.indexOf('#')
        if (hashIdx > 0) {
          const base = fns[symbol.slice(0, hashIdx)]
          if (typeof base === 'function') {
            const r = base(ctx, ...args)
            return typeof r === 'number' ? r : 0
          }
        }
        if (fallback) {
          return fallback(ctx, symbol, args)
        }
        return undefined
      }
      this.#activeHost = { name, fnCount: fnNames.length, display: bundle.display, init: initFn, dispatch }
      this.update({
        hostName: name,
        status: `Loaded host "${name}" (${fnNames.length} functions${fallback ? ' + fallback' : ''})`,
      })
    } catch (err) {
      this.update({ status: `host load error: ${String(err)}` })
    } finally {
      URL.revokeObjectURL(url)
    }
  }

  loadTapeFile(event: CustomEvent<{ name: string; bytes: Uint8Array; autoRun?: boolean }>): void {
    if (!this.#ready) return
    const { name, bytes, autoRun } = event.detail
    try {
      const info = inspect_tape_summary(bytes)
      const id = `tape:${name}`
      this.#loadedTapeStore.set(id, { name, bytes })
      const existing = this.state.loadedTapes.filter((t) => t.id !== id)
      const nextTapes: ExampleOption[] = [...existing, { id, label: `Tape: ${name}` }]
      this.update({
        loadedTapes: nextTapes,
        selectedExampleId: id,
        status: `Loaded ${name} (${info}) — press Run or Debug`,
      })
      if (autoRun) {
        this.#runTapeBytes(name, bytes)
      }
    } catch (err) {
      this.update({ status: `invalid tape: ${String(err)}` })
    }
  }

  #clearLiveTape(): void {
    if (this.#liveRaf !== null) {
      cancelAnimationFrame(this.#liveRaf)
      this.#liveRaf = null
    }
    if (this.#liveTape) {
      this.#liveTape.free()
      this.#liveTape = null
    }
    this.#liveTapeEntryKey = null
    this.#liveTapeLastOut = ''
  }

  stopLiveTape(): void {
    this.#clearLiveTape()
    this.update({
      screen: { ...this.state.screen, running: false },
      status: 'live tape stopped',
    })
  }

  screenMouse(event: CustomEvent<{ x: number; y: number; down: boolean }>): void {
    const { x, y, down } = event.detail
    if (this.#liveTape) {
      this.#liveTape.set_mouse(x, y, down)
    }
    if (this.#debugSession) {
      this.#debugSession.set_mouse(x, y, down)
    }
  }

  #tickLiveTape = (): void => {
    this.#liveRaf = null
    const session = this.#liveTape
    if (!session) return

    // If a JS AI controller is installed, run it once per frame with direct VM memory & input access
    if (this.#aiFn) {
      try {
        const api = (window as unknown as { tinyVM?: TinyVMHandle }).tinyVM
        if (api) this.#aiFn(api, ++this.#aiFrame)
      } catch (err) {
        this.#aiError = String(err)
        this.#aiFn = null
      }
    }

    // Run up to 500,000 instructions per animation frame (or stop early when host yields!)
    const stillRunning = session.step_frame(500_000)
    const fbW = session.fb_width
    const fbH = session.fb_height
    const fbBytes = fbW > 0 && fbH > 0 ? session.blit_rgba() : null
    const outText = session.output.replace(/\n$/, '')
    const valText = stillRunning ? '' : session.value
    const errText = stillRunning ? '' : session.error
    const lang = this.state.language
    const host = this.#activeHost

    const nextScreen: FramebufferViewState =
      fbBytes && fbW > 0 && fbH > 0
        ? {
            width: fbW,
            height: fbH,
            title: host?.display?.title || `Screen (${fbW}×${fbH})`,
            running: stillRunning,
            frameSeq: ++this.#frameSeq,
            rgba: new Uint8ClampedArray(fbBytes),
          }
        : { ...this.state.screen, running: stillRunning }

    const outChanged = outText !== this.#liveTapeLastOut
    let nextTranscripts = this.state.transcripts
    if (this.#liveTapeEntryKey && (!stillRunning || outChanged)) {
      this.#liveTapeLastOut = outText
      const key = this.#liveTapeEntryKey
      const instrs = stillRunning ? 0 : Number(session.instrs)
      const updated: TranscriptEntry = {
        key,
        prompt: 'tape> ',
        display: host
          ? `[live tape: ${this.#liveTapeName} · host: ${host.name}]`
          : `[live tape: ${this.#liveTapeName}]`,
        output: outText,
        value: valText ? `=> ${valText}` : '',
        error: errText ? `error: ${errText}` : '',
        meta: stillRunning ? 'running' : `${instrs.toLocaleString()} VM instrs`,
        disasm: '',
        displaySpans: [],
        outputSpans: [],
      }
      const existing = this.state.transcripts[lang]
      const idx = existing.findIndex((e) => e.key === key)
      const nextList =
        idx >= 0
          ? [...existing.slice(0, idx), updated, ...existing.slice(idx + 1)]
          : [...existing, updated]
      nextTranscripts = { ...this.state.transcripts, [lang]: nextList }
    }

    if (!stillRunning) {
      const instrs = Number(session.instrs)
      const nextStatus = errText
        ? `trapped after ${instrs.toLocaleString()} instrs`
        : `${this.#liveTapeName} finished (${instrs.toLocaleString()} instrs)`
      const disasm = session.disasm
      this.#clearLiveTape()
      this.update({
        transcripts: nextTranscripts,
        screen: nextScreen,
        disasm: disasm || this.state.disasm,
        disasmTitle: `[tape: ${this.#liveTapeName}]`,
        status: nextStatus,
      })
      return
    }

    const runningStatus = `running ${this.#liveTapeName}`
    if (nextTranscripts !== this.state.transcripts || this.state.status !== runningStatus) {
      this.update({
        transcripts: nextTranscripts,
        screen: nextScreen,
        status: runningStatus,
      })
    } else {
      this.update({ screen: nextScreen })
    }
    this.#liveRaf = requestAnimationFrame(this.#tickLiveTape)
  }

  #runTapeBytes(name: string, bytes: Uint8Array): void {
    this.#clearDebug()
    this.#clearLiveTape()
    const lang = this.state.language
    const host = this.#activeHost

    // If the active host bundle declares a display framebuffer, launch an interactive
    // requestAnimationFrame TapeSession so the canvas paints & accepts live mouse input!
    if (host?.display) {
      try {
        const session = new TapeSession(bytes, host.init, host.dispatch)
        this.#liveTape = session
        this.#liveTapeName = name
        this.#liveTapeEntryKey = String(this.#nextKey++)
        this.#tickLiveTape()
      } catch (err) {
        this.update({ status: `live tape error: ${String(err)}` })
      }
      return
    }

    // Otherwise run synchronously to completion/trap (and still blit any framebuffer declared in init!).
    const t0 = performance.now()
    const outcome = run_tape_with_host(bytes, host?.init, host?.dispatch)
    const elapsedMs = performance.now() - t0
    const instrs = Number(outcome.instrs)
    const disasm = outcome.disasm
    const cleanOutput = outcome.output.replace(/\n$/, '')
    const fbW = outcome.fb_width
    const fbH = outcome.fb_height
    const fbBytes = fbW > 0 && fbH > 0 ? outcome.fb_rgba : null
    const entry: TranscriptEntry = {
      key: String(this.#nextKey++),
      prompt: 'tape> ',
      display: host ? `[run tape: ${name} · host: ${host.name}]` : `[run tape: ${name}]`,
      output: cleanOutput,
      value: outcome.value ? `=> ${outcome.value}` : '',
      error: outcome.error ? `error: ${outcome.error}` : '',
      meta:
        instrs > 0
          ? `${instrs.toLocaleString()} VM instrs · ${elapsedMs.toFixed(1)} ms`
          : '',
      disasm,
      displaySpans: [],
      outputSpans: [],
    }
    const nextList = [...this.state.transcripts[lang], entry]
    const nextStatus = outcome.error
      ? `trapped after ${instrs.toLocaleString()} instrs (${elapsedMs.toFixed(1)} ms)`
      : `${instrs.toLocaleString()} instrs (${elapsedMs.toFixed(1)} ms)`
    outcome.free()
    const nextScreen: FramebufferViewState =
      fbBytes && fbW > 0 && fbH > 0
        ? {
            width: fbW,
            height: fbH,
            title: `Screen (${fbW}×${fbH})`,
            running: false,
            frameSeq: ++this.#frameSeq,
            rgba: new Uint8ClampedArray(fbBytes),
          }
        : this.state.screen
    this.update({
      transcripts: { ...this.state.transcripts, [lang]: nextList },
      showBytecode: true,
      screen: nextScreen,
      disasm: disasm || this.state.disasm,
      disasmTitle: `[tape: ${name}]`,
      status: nextStatus,
    })
  }

  #debugTapeBytes(name: string, bytes: Uint8Array): void {
    this.#clearDebug()
    this.#clearLiveTape()
    try {
      const host = this.#activeHost
      const session = DebugSession.from_tape_with_host(bytes, host?.init, host?.dispatch)
      this.#debugSession = session
      this.#debugTitle = host ? `debug tape: ${name} · host: ${host.name}` : `debug tape: ${name}`
      this.#debugSource = ''
      this.#debugSourceSpans = []
      this.#debugEntryKey = String(this.#nextKey++)
      this.#applyDebugSnapshot(session.snapshot())
    } catch (err) {
      this.update({ status: `debug tape error: ${String(err)}` })
    }
  }

  toggleBreakpoint(event: CustomEvent<{ funcId: number; pc: number }>): void {
    if (!this.#debugSession) return
    const { funcId, pc } = event.detail
    const isSet = this.#debugSession.toggle_breakpoint(funcId, pc)
    const key = `${funcId}:${pc}`
    if (isSet) {
      this.#breakpoints.add(key)
    } else {
      this.#breakpoints.delete(key)
    }
    this.update({
      debug: {
        ...this.state.debug,
        breakpoints: [...this.#breakpoints],
      },
    })
  }

  toggleLineBreakpoint(event: CustomEvent<{ line: number }>): void {
    if (!this.#debugSession) return
    const { line } = event.detail
    const isSet = this.#debugSession.toggle_line_breakpoint(line)
    if (isSet) {
      this.#lineBreakpoints.add(line)
    } else {
      this.#lineBreakpoints.delete(line)
    }
    this.update({
      debug: {
        ...this.state.debug,
        lineBreakpoints: [...this.#lineBreakpoints],
      },
    })
  }

  debugStepLine(): void {
    if (!this.#debugSession || this.state.debug.done) return
    this.#stopSlowMoTimer()
    this.#applyDebugSnapshot(this.#debugSession.step_line())
  }

  debugStepOver(): void {
    if (!this.#debugSession || this.state.debug.done) return
    this.#stopSlowMoTimer()
    this.#applyDebugSnapshot(this.#debugSession.step_over())
  }

  debugStepOut(): void {
    if (!this.#debugSession || this.state.debug.done) return
    this.#stopSlowMoTimer()
    this.#applyDebugSnapshot(this.#debugSession.step_out())
  }

  debugInput(event: CustomEvent<{ code: string }>): void {
    if (!this.#ready) return
    const lang = this.state.language
    const code = event.detail.code
    const assembled = this.#session(lang).assemble_for_debug(code)
    if (!assembled.trim()) return
    this.#startDebugSession(lang, assembled, `debug: ${code.split('\n')[0].slice(0, 40)}`)
  }

  debugContinue(): void {
    if (!this.#debugSession || this.state.debug.done) return
    this.#stopSlowMoTimer()
    this.#applyDebugSnapshot(this.#debugSession.continue_run())
  }

  debugStep(): void {
    if (!this.#debugSession) return
    this.#stopSlowMoTimer()
    this.#applyDebugSnapshot(this.#debugSession.step_instruction())
  }

  debugSlowMo(): void {
    if (!this.#debugSession || this.state.debug.done) return
    if (this.#slowMoTimer !== null) {
      this.#stopSlowMoTimer()
      this.update({
        debug: { ...this.state.debug, slowMo: false },
        status: `paused · step ${this.state.debug.stepCount.toLocaleString()}`,
      })
      return
    }
    this.#slowMoTimer = window.setInterval(() => {
      if (!this.#debugSession || this.state.debug.done) {
        this.#stopSlowMoTimer()
        return
      }
      const prevLine = this.state.debug.sourceLine
      const snap = this.#debugSession.step_instruction()
      const atPcBp = this.#breakpoints.has(`${snap.func_id}:${snap.pc}`)
      const atLineBp =
        snap.source_line > 0 &&
        snap.source_line !== prevLine &&
        this.#lineBreakpoints.has(snap.source_line)
      const atBp = !snap.done && (atPcBp || atLineBp)
      if (atBp) {
        this.#stopSlowMoTimer()
      }
      this.#applyDebugSnapshot(snap)
      if (atBp) {
        this.update({
          debug: { ...this.state.debug, hitBreakpoint: true, slowMo: false },
          status: `hit breakpoint · step ${this.state.debug.stepCount.toLocaleString()}`,
        })
      }
    }, SLOW_MO_INTERVAL_MS)
    // Take the first step immediately so the toggle feels snappy, then every 250ms!
    this.#applyDebugSnapshot(this.#debugSession.step_instruction())
  }

  debugStop(): void {
    this.#clearDebug()
    this.update({
      debug: EMPTY_DEBUG,
      status: 'debugger stopped',
    })
  }

  resetSession(): void {
    if (!this.#ready) return
    this.#clearDebug()
    const lang = this.state.language
    this.#session(lang).reset()
    this.update({
      transcripts: { ...this.state.transcripts, [lang]: [] },
      svg: lang === 'logo' ? '' : this.state.svg,
      screen: EMPTY_SCREEN,
      disasm: '',
      disasmTitle: '',
      debug: EMPTY_DEBUG,
      status: `${lang} session reset`,
    })
  }

  #runSnippet(code: string, displayLabel?: string): void {
    const lang = this.state.language
    const repl = this.#session(lang)
    const t0 = performance.now()
    const outcome = repl.eval(code)
    const elapsedMs = performance.now() - t0
    const instrs = Number(outcome.instrs)
    const val = outcome.value
    const disasm = outcome.disasm
    const display = displayLabel ?? code

    const cleanOutput = outcome.output.replace(/\n$/, '')
    const isListCmd = lang === 'basic' && code.trim().toUpperCase() === 'LIST'
    const entry: TranscriptEntry = {
      key: String(this.#nextKey++),
      prompt: repl.prompt,
      display,
      output: cleanOutput,
      value: val ? (lang === 'forth' ? val : `=> ${val}`) : '',
      error: outcome.error ? `error: ${outcome.error}` : '',
      meta:
        instrs > 0
          ? `${instrs.toLocaleString()} VM instrs · ${elapsedMs.toFixed(1)} ms`
          : '',
      disasm,
      displaySpans: this.#highlight(lang, display),
      outputSpans: isListCmd ? this.#highlight(lang, cleanOutput) : [],
    }

    const nextList = [...this.state.transcripts[lang], entry]
    const nextSvg = outcome.svg || this.state.svg
    const nextStatus =
      instrs > 0
        ? `${instrs.toLocaleString()} instrs (${elapsedMs.toFixed(1)} ms)`
        : this.state.status

    outcome.free()
    this.update({
      transcripts: { ...this.state.transcripts, [lang]: nextList },
      svg: nextSvg,
      disasm: disasm || this.state.disasm,
      disasmTitle: disasm ? display : this.state.disasmTitle,
      status: nextStatus,
    })
  }
}

mountApp(ReplApp)
