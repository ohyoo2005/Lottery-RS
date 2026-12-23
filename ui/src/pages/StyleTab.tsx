import { useEffect, useState } from 'react';
import { Alert, Button, ColorPicker, Form, Input, Select, Space, Switch, Typography } from 'antd';
import { activityStyleGet, activityStyleSet, type StyleCfg } from '../api/prep';
import { act, showError } from '../utils/useAsync';
import { cleanText } from '../utils/validators';

const PRESETS = [
  { value: '', label: '（无，用默认）', bg: '#7a0c0c', fg: '#ffe9b0', ac: '#ffc53d' },
  { value: 'festive', label: '喜庆红金', bg: '#7a0c0c', fg: '#ffe9b0', ac: '#ffc53d' },
  { value: 'tech', label: '科技蓝', bg: '#0b1d3a', fg: '#e6f4ff', ac: '#40a9ff' },
  { value: 'minimal', label: '简约白', bg: '#fafafa', fg: '#262626', ac: '#1677ff' },
];

/** 活动样式：预设 + 颜色/标题覆盖。保存时由后端校验（含文字与背景的对比度）。 */
export default function StyleTab({ id, editable }: { id: number; editable: boolean }) {
  const [s, setS] = useState<StyleCfg>({});
  useEffect(() => { activityStyleGet(id).then(setS).catch(showError); }, [id]);
  const p = PRESETS.find((x) => x.value === (s.preset ?? '')) ?? (PRESETS[0] as (typeof PRESETS)[number]);
  const bg = s.background ?? p.bg;
  const fg = s.textColor ?? p.fg;
  const ac = s.accent ?? p.ac;
  const color = (k: 'background' | 'textColor' | 'accent', v: string) => (
    <ColorPicker disabled={!editable} value={v} showText onChange={(c) => setS({ ...s, [k]: c.toHexString().slice(0, 7) })} />
  );
  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Alert type="info" showIcon message="样式优先级：这里的自定义项 > 预设 > 默认。大屏与“独立预览窗口”使用同一套渲染，保存后在抽奖控制台点“独立预览窗口”即可看到真实效果。" />
      <Form layout="vertical">
        <Form.Item label="预设"><Select disabled={!editable} style={{ width: 220 }} value={s.preset ?? ''} onChange={(v) => setS({ ...s, preset: v || undefined })} options={PRESETS.map((x) => ({ value: x.value, label: x.label }))} /></Form.Item>
        <Space size={24} wrap>
          <Form.Item label="背景色">{color('background', bg)}</Form.Item>
          <Form.Item label="文字色">{color('textColor', fg)}</Form.Item>
          <Form.Item label="强调色">{color('accent', ac)}</Form.Item>
          <Form.Item label="大屏标题（可空，空则用系统设置）"><Input disabled={!editable} style={{ width: 280 }} maxLength={60} value={s.title ?? ''} onChange={(e) => setS({ ...s, title: cleanText(e.target.value) || undefined })} /></Form.Item>
          <Form.Item label="大屏显示种子哈希"><Switch disabled={!editable} checked={s.showSeedHash ?? true} onChange={(v) => setS({ ...s, showSeedHash: v })} /></Form.Item>
        </Space>
      </Form>
      <div style={{ background: bg, color: fg, padding: 24, borderRadius: 8, textAlign: 'center' }}>
        <Typography.Title level={3} style={{ color: fg, margin: 0 }}>{s.title || '年会抽奖'}</Typography.Title>
        <div style={{ marginTop: 12, fontSize: 28, color: ac, fontWeight: 700 }}>一等奖 · 张三</div>
      </div>
      {editable && (
        <Space>
          <Button type="primary" onClick={() => void act(() => activityStyleSet(id, s), '样式已保存。')}>保存样式</Button>
          <Button onClick={() => setS({})}>恢复默认</Button>
        </Space>
      )}
    </Space>
  );
}
