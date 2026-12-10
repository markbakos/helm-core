import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The dev UI proxies API calls to the debug daemon's default port.
export default defineConfig({
  plugins: [react()],
  server: { proxy: Object.fromEntries(["/health", "/api", "/login"].map((path) => [path, "http://127.0.0.1:7778"])) },
});
