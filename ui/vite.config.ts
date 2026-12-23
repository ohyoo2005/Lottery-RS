import { configDefaults, defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';

// 构建目标 ES2020（§16.4 JS 语法基线）；Tauri 固定开发端口 1420
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  // e2e/ 归 Playwright（npm run e2e），不让 vitest 拾取
  test: { exclude: [...configDefaults.exclude, 'e2e/**'] },
  build: { target: 'es2020', sourcemap: false },
});
