// 样式三层优先级（§17.2.3）：活动样式 > 预设 > 默认。字段 Schema 见 docs/design/pending-validation.md PV-21 / PV-29。
export interface StageStyle {
  background: string;
  textColor: string;
  accent: string;
  title: string;
  showSeedHash: boolean;
}

export const DEFAULT_STYLE: StageStyle = {
  background: '#7a0c0c',
  textColor: '#ffe9b0',
  accent: '#ffc53d',
  title: '',
  showSeedHash: true,
};

const COLOR = /^#[0-9a-fA-F]{6}$/;

/** 逐字段取“活动样式”里合法的值，其余回落到默认；绝不信任未校验的 JSON。 */
export function resolveStyle(activity: Record<string, unknown>, preset: Partial<StageStyle> = {}): StageStyle {
  const pick = <K extends keyof StageStyle>(k: K): StageStyle[K] => {
    const v = activity[k] ?? preset[k];
    const d = DEFAULT_STYLE[k];
    if (typeof d === 'boolean') return (typeof v === 'boolean' ? v : d) as StageStyle[K];
    if (k === 'title') return (typeof v === 'string' ? v.slice(0, 60) : d) as StageStyle[K];
    return (typeof v === 'string' && COLOR.test(v) ? v : d) as StageStyle[K];
  };
  return {
    background: pick('background'),
    textColor: pick('textColor'),
    accent: pick('accent'),
    title: pick('title'),
    showSeedHash: pick('showSeedHash'),
  };
}
