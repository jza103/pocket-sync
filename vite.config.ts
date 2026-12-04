import { defineConfig } from "vite"
import react from "@vitejs/plugin-react"
import babel from "@rolldown/plugin-babel"
import postcssNesting from "postcss-nesting"
import i18nextLoader from "vite-plugin-i18next-loader"

import jotaiDebugLabel from "jotai-babel/plugin-debug-label"
import jotaiReactRefresh from "jotai-babel/plugin-react-refresh"

// https://vitejs.dev/config/
export default defineConfig({
  plugins: [
    react({ compiler: true }),
    babel({
      plugins: [jotaiDebugLabel, jotaiReactRefresh],
    }),
    i18nextLoader({ paths: ["./src/i18n/locales"] }),
  ],
  css: {
    postcss: {
      plugins: [postcssNesting],
    },
  },

  // In development run the exe with `--no-browser` and open
  // http://localhost:1420/#token=<token printed by the exe>.
  server: {
    port: 1420,
    strictPort: true,
    proxy: {
      "/api": {
        target: "http://127.0.0.1:47615",
        changeOrigin: true,
        ws: true,
      },
    },
  },
  build: {
    // Edge/Chrome on Windows 10+ (and any recent browser)
    target: ["es2022", "chrome110"],
    chunkSizeWarningLimit: 2000,
  },
})
