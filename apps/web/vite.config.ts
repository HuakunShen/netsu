import adapter from '@sveltejs/adapter-static'
import { sveltekit } from '@sveltejs/kit/vite'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [
    tailwindcss(),
    // SvelteKit 3 reads its config from this plugin; there is no svelte.config.js.
    sveltekit({
      adapter: adapter({
        pages: 'build',
        assets: 'build',
        fallback: 'index.html',
        precompress: false,
        strict: true,
      }),
    }),
  ],
  server: {
    proxy: {
      '/api': { target: 'http://127.0.0.1:5280', changeOrigin: true },
    },
  },
  build: { assetsDir: '_app/immutable' },
  test: {
    include: ['src/**/*.test.ts'],
    environment: 'node',
  },
})
