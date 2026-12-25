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
}

export interface TinyReplState {
  language: string
  prompt: string
  status: string
  banner: string
  examples: ExampleOption[]
  entries: TranscriptEntry[]
  svg: string
  showCanvas: boolean
  showBytecode: boolean
  disasm: string
  disasmTitle: string
  theme: ThemeId
  themeMenuOpen: boolean
}
