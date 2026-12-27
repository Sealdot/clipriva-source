import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [
    react(),
    {
      name: "clipriva-platform-entry",
      transformIndexHtml: {
        order: "pre",
        handler: (html) =>
          process.env.TAURI_ENV_PLATFORM === "windows" || process.platform === "win32"
            ? html
                .replace("/src/main.tsx", "/src/windows/main.tsx")
                .replace('lang="en"', 'lang="zh-CN"')
            : html,
      },
    },
  ],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    minify: process.env.TAURI_ENV_DEBUG ? false : "oxc",
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    css: true,
  },
});
