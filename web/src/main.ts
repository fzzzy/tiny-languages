import { App, mountApp, mumuElement } from 'mumulib'
import TinyRepl from './tiny-repl.sfc.html'
import type { ExampleOption, ThemeId, TranscriptEntry } from './types'
import init, { Repl, example_source } from './pkg/tiny_wasm.js'
import './style.css'

customElements.define('tiny-repl', mumuElement(TinyRepl))

type LangId = 'basic' | 'forth' | 'lisp' | 'scheme' | 'logo'

const THEME_STORAGE_KEY = 'tiny-languages-theme'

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
}

interface AppState {
  language: LangId
  prompt: string
  status: string
  transcripts: Record<LangId, TranscriptEntry[]>
  svg: string
  showBytecode: boolean
  disasm: string
  disasmTitle: string
  theme: ThemeId
  themeMenuOpen: boolean
}

class ReplApp extends App<AppState> {
  static state: AppState = {
    language: 'scheme',
    prompt: 'scheme> ',
    status: 'Loading WebAssembly…',
    transcripts: {
      basic: [],
      forth: [],
      lisp: [],
      scheme: [],
      logo: [],
    },
    svg: '',
    showBytecode: false,
    disasm: '',
    disasmTitle: '',
    theme: initialTheme,
    themeMenuOpen: false,
  }

  #ready = false
  #nextKey = 1
  #sessions: Partial<Record<LangId, Repl>> = {}

  get banner(): string {
    return BANNERS[this.state.language]
  }

  get examples(): ExampleOption[] {
    return EXAMPLES[this.state.language]
  }

  get entries(): TranscriptEntry[] {
    return this.state.transcripts[this.state.language]
  }

  get showCanvas(): boolean {
    return this.state.language === 'logo'
  }

  #session(lang: LangId): Repl {
    let repl = this.#sessions[lang]
    if (!repl) {
      repl = new Repl(lang)
      this.#sessions[lang] = repl
    }
    return repl
  }

  onMount(): void {
    void this.#boot()
  }

  async #boot(): Promise<void> {
    try {
      await init()
      this.#ready = true
      const repl = this.#session(this.state.language)
      this.update({ prompt: repl.prompt, status: 'WASM ready' })
    } catch (err) {
      this.update({ status: `WASM failed: ${String(err)}` })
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
    const language = event.detail.lang
    const prompt = this.#ready ? this.#session(language).prompt : `${language}> `
    const list = this.state.transcripts[language]
    const lastWithDisasm = [...list].reverse().find((e) => e.disasm)
    this.update({
      language,
      prompt,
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
    const lang = this.state.language
    const exId = event.detail.id
    const spec = EXAMPLES[lang].find((e) => e.id === exId)
    const src = example_source(lang, exId)
    if (!src) return
    this.#session(lang).reset()
    this.#runSnippet(src, `[example: ${exId}]`)
    if (spec?.autoRun) {
      this.#runSnippet('RUN')
    }
  }

  resetSession(): void {
    if (!this.#ready) return
    const lang = this.state.language
    this.#session(lang).reset()
    this.update({
      transcripts: { ...this.state.transcripts, [lang]: [] },
      svg: lang === 'logo' ? '' : this.state.svg,
      disasm: '',
      disasmTitle: '',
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

    const entry: TranscriptEntry = {
      key: String(this.#nextKey++),
      prompt: repl.prompt,
      display,
      output: outcome.output.replace(/\n$/, ''),
      value: val ? (lang === 'forth' ? val : `=> ${val}`) : '',
      error: outcome.error ? `error: ${outcome.error}` : '',
      meta:
        instrs > 0
          ? `${instrs.toLocaleString()} VM instrs · ${elapsedMs.toFixed(1)} ms`
          : '',
      disasm,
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
