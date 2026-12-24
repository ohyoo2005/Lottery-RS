import { useCallback, useEffect, useState } from 'react';
import { emit } from '@tauri-apps/api/event';
import { Alert, Button, Card, Popconfirm, Space, Typography, Upload } from 'antd';
import { assetUrl, mediaRemove, mediaSet, stageAssetsGet, type MediaKind, type StageAssets } from '../api/shell';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';
import { bytesToBase64 } from '../utils/files';
import { compressBackground, MAX_AUDIO_BYTES } from '../utils/image';

const AUDIO: { kind: MediaKind; label: string; hint: string }[] = [
  { kind: 'bgm', label: '背景音乐', hint: '需同时打开“开启背景音乐”开关' },
  { kind: 'sfx_spin', label: '滚动音效', hint: '不上传则使用内置合成音效' },
  { kind: 'sfx_win', label: '开奖音效', hint: '不上传则使用内置合成音效' },
];

/** 大屏背景图与音频素材（保存在本机数据库，随备份一起走）。 */
export default function MediaSettings() {
  const [a, setA] = useState<StageAssets | null>(null);
  const editable = can('setting:edit');
  const load = useCallback(() => { stageAssetsGet().then(setA).catch(showError); }, []);
  useEffect(load, [load]);
  const changed = async () => { load(); await emit('display://assets'); };

  const upload = (kind: MediaKind, file: File) => act(async () => {
    let bytes: ArrayBuffer;
    if (kind === 'stage_background') bytes = await compressBackground(file);
    else {
      if (!/\.(mp3|wav|ogg)$/i.test(file.name)) throw new Error('音频只支持 MP3、WAV 或 OGG，请更换文件后重试。');
      if (file.size > MAX_AUDIO_BYTES) throw new Error('音频超过 3MB，请剪短或压缩后重试。');
      bytes = await file.arrayBuffer();
    }
    await mediaSet(kind, bytesToBase64(bytes));
  }, '已保存。', changed);

  const row = (kind: MediaKind, accept: string) => (
    <Space wrap>
      <Upload accept={accept} maxCount={1} showUploadList={false} disabled={!editable} beforeUpload={(f) => { void upload(kind, f); return false; }}>
        <Button disabled={!editable}>选择文件</Button>
      </Upload>
      {assetUrl(a, kind) ? (
        <Popconfirm title="移除该素材？" okText="移除" cancelText="取消" onConfirm={() => act(() => mediaRemove(kind), '已移除。', changed)}>
          <Button danger disabled={!editable}>移除</Button>
        </Popconfirm>
      ) : <Typography.Text type="secondary">未上传</Typography.Text>}
    </Space>
  );

  const bg = assetUrl(a, 'stage_background');
  return (
    <Card size="small" title="大屏背景图与声音素材">
      <Space direction="vertical" size={16} style={{ width: '100%' }}>
        {!editable && <Alert type="info" showIcon message="背景图和声音属于系统设置，只有管理员能修改；如需更换请联系管理员。" />}
        <div>
          <Typography.Paragraph style={{ marginBottom: 6 }}>背景图（JPG / PNG，建议 1920×1080）</Typography.Paragraph>
          {bg && <img src={bg} alt="当前背景图" style={{ width: 240, height: 135, objectFit: 'cover', borderRadius: 6, display: 'block', marginBottom: 8 }} />}
          {row('stage_background', 'image/png,image/jpeg')}
        </div>
        {AUDIO.map((x) => (
          <div key={x.kind}>
            <Typography.Paragraph style={{ marginBottom: 6 }}>{x.label}<Typography.Text type="secondary">（{x.hint}；≤3MB）</Typography.Text></Typography.Paragraph>
            {assetUrl(a, x.kind) && <audio controls src={assetUrl(a, x.kind)} style={{ display: 'block', marginBottom: 8 }} />}
            {row(x.kind, '.mp3,.wav,.ogg')}
          </div>
        ))}
        <Alert type="info" showIcon message="大屏窗口第一次出声前，可能需要在画面上点一下。音效开关、风格与音量在“大屏显示”设置里；现场也可用右下角按钮静音。" />
      </Space>
    </Card>
  );
}
