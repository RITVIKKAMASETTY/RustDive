import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  // Tauri expects the page at exactly this address during development.
  server: { port: 1420, strictPort: true },
  clearScreen: false,
});
