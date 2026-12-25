import { resolve } from 'node:path'
import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { i18n } from './i18n-plugin.mjs'

const host = process.env.TAURI_DEV_HOST

const SHIM = resolve(import.meta.dirname, 'src/dev/tauriCoreShim.ts')
/** Dev only: route '@tauri-apps/api/core' through a shim so capture tooling can fake results. */
const devInvokeShim = {
  name: 'dev-invoke-shim',
  apply: 'serve' as const,
  enforce: 'pre' as const,
  async resolveId(this: any, id: string, importer?: string) {
    if (id !== '@tauri-apps/api/core' || !importer || importer.split('\\').join('/') === SHIM.split('\\').join('/')) return null
    if (importer.includes('node_modules')) return null
    return SHIM
  },
}

/** WebView2 reads woff2, so the TrueType copies of the icon fonts stay out. */
const woff2Only = {
  name: 'woff2-only',
  enforce: 'pre' as const,
  transform: (code: string, id: string) =>
    /fontawesome.*\.css/.test(id) ? code.replace(/,\s*url\([^)]*\.ttf[^)]*\)\s*format\((["'])truetype\1\)/g, '') : undefined,
}

export default defineConfig({
  // Here and not in svelte.config.js, so that svelte-check sees the screens as written.
  plugins: [woff2Only, devInvokeShim, svelte({ preprocess: [i18n()] })],
  clearScreen: false,
  build: {
    target: 'es2022',
    minify: 'esbuild',
    cssMinify: 'esbuild',
    sourcemap: false,
    reportCompressedSize: false,
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, 'index.html'),
        console: resolve(import.meta.dirname, 'console.html'),
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? { protocol: 'ws', host, port: 1421 }
      : undefined,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
})