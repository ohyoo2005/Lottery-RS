import { describe, expect, it } from 'vitest';
import { applyTheme } from './theme';

// useTheme 依赖 React 渲染环境，这里只验证预设与自定义主色的解析入口不抛错
describe('theme', () => {
  it('预设与自定义主题可应用', () => {
    expect(() => applyTheme('festive')).not.toThrow();
    expect(() => applyTheme('dark')).not.toThrow();
    expect(() => applyTheme('custom', '#123456')).not.toThrow();
    expect(() => applyTheme('unknown')).not.toThrow();
  });
});
