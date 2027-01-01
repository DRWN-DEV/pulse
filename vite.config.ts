import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  build: {
    target: "es2022",
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes("node_modules")) {
            if (id.includes("react-dom") || id.includes("react/") || id.includes("scheduler")) {
              return "react-vendor";
            }
            if (id.includes("framer-motion") || id.includes("/motion/")) {
              return "motion-vendor";
            }
            if (id.includes("gsap") || id.includes("@gsap")) {
              return "gsap-vendor";
            }
            if (id.includes("lucide-react")) {
              return "icons-vendor";
            }
            if (id.includes("@tauri-apps")) {
              return "tauri-vendor";
            }
            return "vendor-misc";
          }
          if (id.includes("/src/store/PulseContext")) {
            return "pulse-store";
          }
          if (id.includes("/src/components/layout/LeftRail")) {
            return "pulse-rail";
          }
          return undefined;
        },
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
