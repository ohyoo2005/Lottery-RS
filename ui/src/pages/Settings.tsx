import { useCallback, useEffect, useState } from 'react';
import { Button, Card, ColorPicker, Form, InputNumber, Input, Select, Space, Switch, Tabs, message } from 'antd';
import { settingGet, settingSet, type SettingValue } from '../api/prep';
import { applyTheme } from '../api/theme';
import { can } from '../api/session';
import { showError } from '../utils/useAsync';
import { emit } from '@tauri-apps/api/event';
import MediaSettings from '../components/MediaSettings';
import { cleanText } from '../utils/validators';

type Field =
  | { key: string; label: string; kind: 'bool' }
  | { key: string; label: string; kind: 'int'; min: number; max: number; unit?: string }
  | { key: string; label: string; kind: 'text'; max: number }
  | { key: string; label: string; kind: 'color' }
  | { key: string; label: string; kind: 'enum'; options: { value: string; label: string }[] };

// 取值范围以后端 core::settings 为准，这里只作输入提示；越界会被后端拒绝并提示。
const GROUPS: { scope: string; title: string; fields: Field[] }[] = [
  { scope: 'appearance', title: '外观', fields: [
    { key: 'appearance.theme', label: '主题', kind: 'enum', options: [
      { value: 'festive', label: '喜庆红金' }, { value: 'business', label: '商务蓝' }, { value: 'dark', label: '暗金奢华' }, { value: 'custom', label: '自定义主色' }] },
    { key: 'appearance.primary_color', label: '自定义主色（仅“自定义主色”主题生效）', kind: 'color' },
  ] },
  { scope: 'display', title: '大屏显示', fields: [
    { key: 'display.title', label: '大屏标题', kind: 'text', max: 60 },
    { key: 'display.show_department', label: '显示部门', kind: 'bool' },
    { key: 'display.show_prize_remaining', label: '显示奖项剩余名额', kind: 'bool' },
    { key: 'display.music_enabled', label: '开启背景音乐', kind: 'bool' },
    { key: 'display.sfx_enabled', label: '开启抽奖音效', kind: 'bool' },
    { key: 'display.sfx_theme', label: '内置音效风格', kind: 'enum', options: [
      { value: 'classic', label: '经典' }, { value: 'electronic', label: '电子' }, { value: 'drum', label: '鼓点' }] },
    { key: 'display.music_volume', label: '音量', kind: 'int', min: 0, max: 100, unit: '%' },
  ] },
  { scope: 'style', title: '抽奖样式', fields: [
    { key: 'style.preset', label: '样式预设', kind: 'enum', options: [
      { value: 'classic', label: '经典' }, { value: 'elegant', label: '典雅' }, { value: 'lively', label: '活泼' }] },
    { key: 'draw.spin_min_secs', label: '动画最短时长', kind: 'int', min: 2, max: 10, unit: '秒' },
    { key: 'draw.spin_max_secs', label: '动画最长时长', kind: 'int', min: 2, max: 12, unit: '秒' },
  ] },
  { scope: 'security', title: '安全策略', fields: [
    { key: 'security.pwd_min_length', label: '密码最小长度', kind: 'int', min: 8, max: 32, unit: '位' },
    { key: 'security.pwd_require_upper', label: '密码须含大写字母', kind: 'bool' },
    { key: 'security.pwd_require_symbol', label: '密码须含符号', kind: 'bool' },
    { key: 'security.pwd_expire_days', label: '密码有效期（0 = 不过期）', kind: 'int', min: 0, max: 365, unit: '天' },
    { key: 'security.idle_lock_minutes', label: '空闲锁屏（0 = 不锁屏）', kind: 'int', min: 0, max: 240, unit: '分钟' },
  ] },
  { scope: 'data', title: '数据策略', fields: [
    { key: 'data.recycle_keep_days', label: '回收站保留天数（提示用）', kind: 'int', min: 1, max: 365, unit: '天' },
    { key: 'data.auto_backup_on_start', label: '启动时自动备份', kind: 'bool' },
    { key: 'data.backup_mirror_dir', label: '备份冗余目录（每次备份后再复制一份到此处，建议另一块磁盘/U 盘；留空不启用）', kind: 'text', max: 260 },
  ] },
];

export default function Settings() {
  const [vals, setVals] = useState<Record<string, SettingValue>>({});
  const [orig, setOrig] = useState<Record<string, SettingValue>>({});
  const [busy, setBusy] = useState(false);
  const editable = can('setting:edit');

  const load = useCallback(() => { settingGet().then((v) => { setVals(v); setOrig(v); }).catch(showError); }, []);
  useEffect(load, [load]);

  const save = async (scope: string) => {
    const keys = (GROUPS.find((g) => g.scope === scope)?.fields ?? []).map((f) => f.key);
    const changed = keys.filter((k) => vals[k] !== orig[k]);
    if (changed.length === 0) { message.info('没有需要保存的修改。'); return; }
    setBusy(true);
    try {
      // 动画时长的“最短≤最长”由后端交叉校验：变大时先存最长，变小时先存最短
      changed.sort((a) => (a === 'draw.spin_max_secs' && Number(vals[a]) > Number(orig[a]) ? -1 : a === 'draw.spin_min_secs' && Number(vals[a]) < Number(orig[a]) ? -1 : 0));
      for (const k of changed) await settingSet(k, vals[k] as SettingValue);
      message.success('设置已保存。');
      if (scope === 'appearance') applyTheme(String(vals['appearance.theme']), String(vals['appearance.primary_color']));
      load();
      void emit('display://assets');
    } catch (e) { showError(e); load(); } finally { setBusy(false); }
  };

  const set = (k: string, v: SettingValue) => setVals((p) => ({ ...p, [k]: v }));
  const control = (f: Field) => {
    const v = vals[f.key];
    switch (f.kind) {
      case 'bool': return <Switch disabled={!editable} checked={Boolean(v)} onChange={(x) => set(f.key, x)} />;
      case 'int': return <InputNumber disabled={!editable} min={f.min} max={f.max} precision={0} value={Number(v)} addonAfter={f.unit} onChange={(x) => x !== null && set(f.key, x)} />;
      case 'text': return <Input disabled={!editable} maxLength={f.max} value={String(v ?? '')} onChange={(e) => set(f.key, f.key === 'data.backup_mirror_dir' ? e.target.value.replace(/[<>"|?*]/g, '') : cleanText(e.target.value))} />;
      case 'color': return <ColorPicker disabled={!editable} value={String(v ?? '#C8161D')} onChangeComplete={(c) => set(f.key, c.toHexString().toUpperCase().slice(0, 7))} showText />;
      case 'enum': return <Select disabled={!editable} style={{ minWidth: 160 }} value={String(v)} options={f.options} onChange={(x) => set(f.key, x)} />;
    }
  };

  return (
    <Tabs tabPosition="left" items={GROUPS.map((g) => ({
      key: g.scope, label: g.title,
      children: (
        <Card title={g.title} bordered={false}>
          <Form layout="vertical" style={{ maxWidth: 480 }}>
            {g.fields.map((f) => <Form.Item key={f.key} label={f.label}>{control(f)}</Form.Item>)}
            <Space>
              <Button type="primary" disabled={!editable} loading={busy} onClick={() => save(g.scope)}>保存</Button>
              {!editable && <span style={{ color: '#999' }}>当前账号没有“修改设置”权限，仅可查看。</span>}
            </Space>
          </Form>
          {g.scope === 'display' && <div style={{ marginTop: 16 }}><MediaSettings /></div>}
        </Card>
      ),
    }))} />
  );
}
