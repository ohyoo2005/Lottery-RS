import { useState } from 'react';
import { Alert, Button, Card, Input, Popconfirm, Space, Table, Typography, Upload, message } from 'antd';
import * as m from '../api/m5';
import { fileToBase64 } from '../utils/files';
import { showError } from '../utils/useAsync';
import { clientPager } from '../utils/pagination';
import { RE, cleanDigits } from '../utils/validators';

const NAME: Record<string, string> = { prizes: '奖项', participants: '人员', records: '中奖记录', staff_prize_rule: '内定/禁奖规则' };

/** 旧系统（v1.4.1）数据迁移：先预检出报告，确认无误后再正式导入（预检不改库）。 */
export default function Migrate() {
  const [data, setData] = useState<string | null>(null);
  const [fileName, setFileName] = useState('');
  const [pass, setPass] = useState('');
  const [rep, setRep] = useState<m.MigrationReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [salt, setSalt] = useState('');
  const [iters, setIters] = useState('');

  const run = async (commit: boolean) => {
    if (!data) return message.warning('请先选择旧系统导出的 JSON 备份文件。');
    if (salt && !RE.base64.test(salt)) return message.warning('盐应为 base64 文本（字母、数字、+ /），请核对后重试或留空。');
    setBusy(true);
    try {
      const r = await m.migrateFromV1(data, pass || undefined, { saltB64: salt || undefined, iterations: iters ? Number(iters) : undefined }, commit);
      setRep(r);
      if (commit) message.success('迁移完成。请在“名单管理/奖项管理/中奖核验”中核对数据；旧系统用户需由管理员重新创建。');
    } catch (e) {
      showError(e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Alert type="info" showIcon message="迁移说明" description="选择旧系统「数据备份」导出的 JSON 文件；若手机号带备份口令请填写。先点“预检”查看报告（不会改动数据），确认后再点“正式迁移”。旧系统的账号密码不会迁移，请在用户管理中重新创建账号。" />
      <Card size="small">
        <Space wrap>
          <Upload accept=".json" maxCount={1} showUploadList={false} beforeUpload={async (f) => { setData(await fileToBase64(f)); setFileName(f.name); setRep(null); return false; }}>
            <Button>选择备份文件</Button>
          </Upload>
          <Typography.Text>{fileName || '尚未选择文件'}</Typography.Text>
          <Input.Password style={{ width: 220 }} placeholder="备份口令（没有可留空）" maxLength={128} value={pass} onChange={(e) => setPass(e.target.value)} />
          <Input style={{ width: 200 }} placeholder="高级：盐（base64，可空）" maxLength={130} value={salt} onChange={(e) => setSalt(e.target.value.replace(/[^A-Za-z0-9+/=]/g, ''))} />
          <Input style={{ width: 150 }} placeholder="高级：迭代次数" inputMode="numeric" value={iters} onChange={(e) => setIters(cleanDigits(e.target.value, 7))} />
          <Button loading={busy} onClick={() => void run(false)}>预检</Button>
          <Popconfirm title="确认正式迁移？" description="迁移会新增一个“旧系统迁移活动”及相关数据，并写入审计。建议先做一次手动备份。" okText="正式迁移" cancelText="取消" onConfirm={() => void run(true)} disabled={!rep || rep.committed}>
            <Button type="primary" danger disabled={!rep || rep.committed} loading={busy}>正式迁移</Button>
          </Popconfirm>
        </Space>
      </Card>
      {rep && (
        <Card size="small" title={rep.committed ? '迁移报告（已落库）' : '预检报告（未改动数据）'}>
          <Table size="small" rowKey="table" pagination={clientPager()} dataSource={rep.counts}
            columns={[{ title: '项目', dataIndex: 'table', render: (v: string) => NAME[v] ?? v }, { title: '旧系统行数', dataIndex: 'old' }, { title: '导入', dataIndex: 'new' }, { title: '跳过', dataIndex: 'skipped' }]} />
          {rep.detected.length > 0 && <Alert style={{ marginBottom: 12 }} type="info" message="识别到的备份内容" description={rep.detected.join('；')} />}
          {rep.keyMismatch.length > 0 && <Alert style={{ marginTop: 12 }} type="warning" showIcon message={`${rep.keyMismatch.length} 人手机号无法解密（口令错误或格式不符），已留空：${rep.keyMismatch.slice(0, 20).join('、')}`} description="可在名单管理中补录手机号，或核对口令后重新预检。" />}
          {rep.warnings.length > 0 && <Alert style={{ marginTop: 12 }} type="warning" message="提示" description={<div style={{ maxHeight: 160, overflow: 'auto' }}>{rep.warnings.map((w, i) => <div key={i}>{w}</div>)}</div>} />}
          <Typography.Title level={5} style={{ marginTop: 16 }}>抽样（前 20 人，手机号已掩码）</Typography.Title>
          <Table size="small" rowKey="staffNo" pagination={clientPager('人')} dataSource={rep.samples}
            columns={[{ title: '工号', dataIndex: 'staffNo' }, { title: '姓名', dataIndex: 'name' }, { title: '手机号', dataIndex: 'phone', render: (v: string | null) => v ?? '-' }]} />
        </Card>
      )}
    </Space>
  );
}
