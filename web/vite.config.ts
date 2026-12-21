import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  server: {
    // localhost, not 127.0.0.1: the login cookies are tied to the host name.
    host: "localhost",
    port: 5180,
    strictPort: true,
    proxy: { "/api": "http://127.0.0.1:8080" },
  },
});
