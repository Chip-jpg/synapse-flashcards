import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// Frontend tests: React screens in a simulated browser (jsdom), with Tauri
// replaced by `@tauri-apps/api/mocks`. Run with `npm test`.
export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    // Tests that type through whole screens take about a second on an idle
    // machine, and several times that on a busy one.
    testTimeout: 15_000,
  },
});
