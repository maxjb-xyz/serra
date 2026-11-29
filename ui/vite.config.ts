import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Tauri expects a fixed dev port and relative asset paths in the bundle.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: "./",
  server: { port: 1420, strictPort: true },
  // Loaded from local disk inside the Tauri webview, so a single ~500 kB chunk is fine.
  build: { target: "es2022", chunkSizeWarningLimit: 800 },
});
