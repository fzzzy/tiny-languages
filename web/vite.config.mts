import { defineConfig } from 'vite'
import { sfcPlugin } from 'mumulib/vite-plugin-sfc'

export default defineConfig({
  root: 'src',
  base: './',
  plugins: [sfcPlugin()],
  server: {
    host: '0.0.0.0',
    port: 4173,
    allowedHosts: true,
    fs: {
      allow: ['..'],
    },
  },
  build: {
    outDir: '../dist',
    emptyOutDir: true,
  },
})
