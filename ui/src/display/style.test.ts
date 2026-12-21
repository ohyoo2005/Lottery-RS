import { describe, expect, it } from 'vitest';
import { DEFAULT_STYLE, resolveStyle } from './style';

describe('resolveStyle 三层优先级', () => {
  it('活动样式覆盖预设，预设覆盖默认', () => {
    const s = resolveStyle({ accent: '#112233' }, { accent: '#445566', textColor: '#abcdef' });
    expect(s.accent).toBe('#112233');
    expect(s.textColor).toBe('#abcdef');
    expect(s.background).toBe(DEFAULT_STYLE.background);
  });
  it('非法值回落默认', () => {
    const s = resolveStyle({ accent: 'red', title: 5, showSeedHash: 'yes' });
    expect(s.accent).toBe(DEFAULT_STYLE.accent);
    expect(s.title).toBe('');
    expect(s.showSeedHash).toBe(true);
  });
  it('标题截断到 60 字', () => {
    expect(resolveStyle({ title: 'x'.repeat(100) }).title).toHaveLength(60);
  });
});
