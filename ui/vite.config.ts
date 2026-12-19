import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// 构建目标 ES2020（§16.4 JS 语法基线）；Tauri 固定开发端口 1420
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: 'es2020', sourcemap: false },
});
