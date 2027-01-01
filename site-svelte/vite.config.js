import { readFileSync } from 'node:fs';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';
import site from './site.config.ts';

const manifest = new URL('./package.json', import.meta.url);
process.env.PUBLIC_MEERKAT_VERSION = JSON.parse(readFileSync(manifest, 'utf8')).version;

export default defineConfig({
  plugins: [sveltekit(site)],
});
