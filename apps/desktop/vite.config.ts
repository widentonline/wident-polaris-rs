import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig, loadEnv } from 'vite';

// Tauri expects a fixed port and must see Rust errors, so Vite neither clears the screen nor
// moves to another port.
//
// Opened in a browser, `npm run dev` is the web dashboard: it sends `/api` and `/auth` to the
// Horizon that HORIZON_PREVIEW_URL names, a local one by default, and signs in there.
export default defineConfig(({ mode }) => {
    const env = { ...loadEnv(mode, process.cwd(), 'HORIZON_'), ...process.env };
    const target = env.HORIZON_PREVIEW_URL ?? 'http://127.0.0.1:8090';

    return {
        plugins: [react(), tailwindcss()],
        clearScreen: false,
        server: {
            port: 1420,
            strictPort: true,
            watch: { ignored: ['**/src-tauri/**'] },
            proxy: {
                '/api': { target, changeOrigin: true },
                '/auth': { target, changeOrigin: true },
            },
        },
        build: { target: 'safari16' },
    };
});
