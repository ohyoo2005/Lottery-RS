import { describe, expect, it } from 'vitest';
import display from '../pages/Display.tsx?raw';
import lottery from '../pages/Lottery.tsx?raw';
import stage from './Stage.tsx?raw';

// 红线 U3：大屏窗口与管理端预览必须使用同一个 Stage 组件（同组件、同数据管道）。
describe('U3 预览与大屏同组件', () => {
  it('Display 与 Lottery 都引用 display/Stage', () => {
    expect(display).toMatch(/from '\.\.\/display\/Stage'/);
    expect(lottery).toMatch(/from '\.\.\/display\/Stage'/);
  });
  it('舞台组件不含 Math.random（红线 T1）', () => {
    expect(stage).not.toMatch(/Math\.random/);
  });
});
