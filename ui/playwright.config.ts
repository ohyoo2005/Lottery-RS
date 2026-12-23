import { defineConfig } from '@playwright/test';

// 端到端测试：真实构建产物 + 浏览器 + 模拟的 Tauri IPC。不覆盖 Rust 后端与原生窗口行为（需真机）。
export default defineConfig({
  testDir: './e2e',
  timeout: 30_000,
  workers: 2,
  reporter: [['list']],
  use: {
    baseURL: 'http://localhost:4173',
    viewport: { width: 1280, height: 800 },
    // 用系统自带的 Chrome（CI 的 ubuntu 镜像已预装），不额外下载浏览器
    channel: 'chrome',
    locale: 'zh-CN',
  },
  webServer: {
    command: 'npm run build && npx vite preview --port 4173 --strictPort',
    url: 'http://localhost:4173',
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
