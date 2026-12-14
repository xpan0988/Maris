import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The phone Companion's own UI entry (docs/research/mobile-product-definition.md
// §7.6). It shares the repository's React and Vite, not the desktop's screens.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  root: __dirname,
  clearScreen: false,
  plugins: [react()],
  build: { outDir: "dist", emptyOutDir: true },
  server: {
    port: 1430,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1431 } : undefined
  }
});
