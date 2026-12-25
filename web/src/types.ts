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
}
