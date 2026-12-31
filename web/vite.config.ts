import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';

/** The built page runs its own script and no other, and talks to these servers and no other. */
const policy = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com",
  'font-src https://fonts.gstatic.com',
  "img-src 'self' data:",
  "connect-src https://soroban-testnet.stellar.org https://horizon-testnet.stellar.org https://friendbot.stellar.org https://horizon.stellar.org https://mainnet.sorobanrpc.com https://api.github.com https://raw.githubusercontent.com",
  "base-uri 'none'",
  "form-action 'none'",
].join('; ');
const contentSecurityPolicy: Plugin = {
  name: 'content-security-policy',
  apply: 'build', // the development server injects scripts of its own
  transformIndexHtml: () => [
    { tag: 'meta', attrs: { 'http-equiv': 'Content-Security-Policy', content: policy }, injectTo: 'head-prepend' },
  ],
};

export default defineConfig({
  base: '/clearexit/',
  plugins: [react(), contentSecurityPolicy],
  define: {
    global: 'globalThis',
  },
  build: {
    target: 'es2022',
    sourcemap: false,
  },
});
