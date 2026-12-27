export type HighlightSpan = readonly [number, number, string]

export type ThemeId = 'solarized-light' | 'solarized-dark'

export interface ExampleOption {
  id: string
  label: string
}

export interface TranscriptEntry {
  key: string
  prompt: string
  display: string
  output: string
  value: string
  error: string
  meta: string
  disasm: string
  displaySpans: readonly HighlightSpan[]
  outputSpans: readonly HighlightSpan[]
}

export interface DebugViewState {
  active: boolean
  done: boolean
  slowMo: boolean
  hitBreakpoint: boolean
  breakpoints: readonly string[]
  lineBreakpoints: readonly number[]
  title: string
  source: string
  sourceSpans: readonly HighlightSpan[]
  sourceLine: number
  funcId: number
  pc: number
  stepCount: number
  frames: string
  registers: string
  langState: string
  output: string
  value: string
  error: string
}


export interface FramebufferViewState {
  width: number
  height: number
  title: string
  running: boolean
  frameSeq: number
  rgba: Uint8ClampedArray | null
}

export interface TinyReplState {
  language: string
  prompt: string
  status: string
  banner: string
  examples: ExampleOption[]
  entries: TranscriptEntry[]
  svg: string
  screen: FramebufferViewState
  showCanvas: boolean
  showBytecode: boolean
  disasm: string
  disasmTitle: string
  theme: ThemeId
  themeMenuOpen: boolean
  selectedExampleId: string
  hostName: string
  debug: DebugViewState
}
