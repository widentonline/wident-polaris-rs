import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig, loadEnv } from 'vite';

// Tauri expects a fixed port and must see Rust errors, so Vite neither clears the screen nor
// moves to another port.
//
// Opened in a browser instead of the app, `npm run dev` reads one server through `/__horizon`:
// HORIZON_PREVIEW_URL and HORIZON_PREVIEW_TOKEN name it, the playground example by default. The
// token is added here, so it never reaches the page.
export default defineConfig(({ mode }) => {
    const env = { ...loadEnv(mode, process.cwd(), 'HORIZON_'), ...process.env };
    const target = new URL(env.HORIZON_PREVIEW_URL ?? 'http://127.0.0.1:8010/horizon/api');

    return {
        plugins: [react(), tailwindcss()],
        clearScreen: false,
        server: {
            port: 1420,
            strictPort: true,
            watch: { ignored: ['**/src-tauri/**'] },
            proxy: {
                '/__horizon': {
                    target: target.origin,
                    changeOrigin: true,
                    rewrite: (path) => path.replace(/^\/__horizon/, target.pathname.replace(/\/$/, '')),
                    headers: { Authorization: `Bearer ${env.HORIZON_PREVIEW_TOKEN ?? 'playground'}` },
                },
            },
        },
        build: { target: 'safari16' },
    };
});
