import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Descriptions, Form, Input, Modal, Radio, Space, Switch, Table, Tag, message } from 'antd';
import dayjs from 'dayjs';
import * as ops from '../api/ops';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';

const LAMP = { ok: 'green', warn: 'gold', error: 'red' } as const;
const KIND = ['手动', '启动自动', '轮后自动', '每日自动', '保护性备份'];
const fmtSize = (n: number) => (n > 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);

/** 运维与数据资产：健康红绿灯、备份/校验/恢复/清理、数据重置。 */
export default function OpsPage() {
  const [health, setHealth] = useState<ops.Check[]>([]);
  const [info, setInfo] = useState<ops.SysInfo | null>(null);
  const [list, setList] = useState<ops.BackupRecord[]>([]);
  const [note, setNote] = useState<ops.RecoverNote | null>(null);
  const [enc, setEnc] = useState(false);
  const [pass, setPass] = useState('');
  const [target, setTarget] = useState('');
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      const [h, i, l, n] = await Promise.all([
        can('ops:view') ? ops.sysHealth() : Promise.resolve([]),
        ops.sysInfo(),
        can('backup:manage') ? ops.backupList() : Promise.resolve([]),
        can('ops:view') ? ops.sysRecoverNote() : Promise.resolve(null),
      ]);
      setHealth(h);
      setInfo(i);
      setList(l);
      setNote(n);
    } catch (e) {
      showError(e);
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  const run = async (fn: () => Promise<unknown>, ok: string) => {
    setBusy(true);
    await act(fn, ok, load);
    setBusy(false);
  };

  const restore = (path: string, encrypted: boolean) => {
    let confirm = '';
    let p = '';
    Modal.confirm({
      title: '恢复备份',
      width: 520,
      content: (
        <Space direction="vertical" style={{ width: '100%' }}>
          <Alert type="warning" showIcon message="恢复会用备份覆盖当前全部数据。系统会先自动做一份“恢复前备份”，恢复失败会自动回滚。恢复成功后请重新登录。" />
          {encrypted && <Input.Password placeholder="备份口令" onChange={(e) => (p = e.target.value)} />}
          <Input placeholder="请输入 RESTORE 以确认" onChange={(e) => (confirm = e.target.value)} />
        </Space>
      ),
      okText: '恢复',
      okButtonProps: { danger: true },
      cancelText: '取消',
      onOk: async () => {
        try {
          await ops.backupRestore(path, encrypted ? p : undefined, confirm);
          message.success('恢复完成，请重新登录。');
          setTimeout(() => window.location.reload(), 1200);
        } catch (e) {
          showError(e);
          return Promise.reject(e);
        }
      },
    });
  };

  const reset = () => {
    let scope: 'business' | 'all' = 'business';
    let confirm = '';
    let reason = '';
    Modal.confirm({
      title: '数据重置',
      width: 520,
      content: (
        <Space direction="vertical" style={{ width: '100%' }}>
          <Alert type="error" showIcon message="重置会清空数据（审计日志不会被清除）。系统会先自动备份。" />
          <Radio.Group defaultValue="business" onChange={(e) => (scope = e.target.value)}>
            <Radio value="business">仅业务数据（活动/轮次/中奖记录，保留名单与奖项库）</Radio>
            <Radio value="all">全部（含名单库与奖项库）</Radio>
          </Radio.Group>
          <Input.TextArea rows={2} maxLength={200} placeholder="重置理由（必填）" onChange={(e) => (reason = e.target.value)} />
          <Input placeholder="请输入 RESET 以确认" onChange={(e) => (confirm = e.target.value)} />
        </Space>
      ),
      okText: '重置',
      okButtonProps: { danger: true },
      cancelText: '取消',
      onOk: async () => {
        try {
          await ops.dataReset(scope, confirm, reason);
          message.success('已重置。');
          await load();
        } catch (e) {
          showError(e);
          return Promise.reject(e);
        }
      },
    });
  };

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      {note && <Alert type="warning" showIcon message={`数据库已从 ${dayjs(note.backupCreatedAt).format('YYYY-MM-DD HH:mm')} 的备份自动恢复`} description={`损坏文件已隔离为 ${note.quarantined}。该备份之后的数据可能缺失，请人工核对。`} />}
      <Card size="small" title="健康检查" extra={<Button size="small" onClick={() => void load()}>重新检查</Button>}>
        <Space wrap size={[16, 8]}>
          {health.map((h) => <Tag key={h.key} color={LAMP[h.level]} title={h.detail}>{h.label}：{h.detail}</Tag>)}
          {health.length === 0 && <span>当前账号没有查看健康检查的权限。</span>}
        </Space>
        {info && (
          <Descriptions size="small" style={{ marginTop: 12 }} column={4}>
            <Descriptions.Item label="版本">{info.version}</Descriptions.Item>
            <Descriptions.Item label="库结构版本">{info.schemaVersion}</Descriptions.Item>
            <Descriptions.Item label="数据库大小">{fmtSize(info.dbBytes)}</Descriptions.Item>
            <Descriptions.Item label="剩余磁盘">{info.freeBytes == null ? '未知' : fmtSize(info.freeBytes)}</Descriptions.Item>
          </Descriptions>
        )}
      </Card>
      {can('backup:export') && (
        <Card size="small" title="创建备份">
          <Space wrap>
            <Switch checked={enc} onChange={setEnc} checkedChildren="加密" unCheckedChildren="不加密" />
            {enc && <Input.Password style={{ width: 200 }} placeholder="备份口令（至少 8 位，务必牢记）" value={pass} onChange={(e) => setPass(e.target.value)} />}
            <Input style={{ width: 260 }} placeholder="备份到其他目录/U 盘（可空，默认本机备份目录）" value={target} onChange={(e) => setTarget(e.target.value)} />
            <Button type="primary" loading={busy} onClick={() => void run(() => ops.backupCreate(enc, pass || undefined, target || undefined), '备份已创建。')}>立即备份</Button>
          </Space>
        </Card>
      )}
      {can('backup:manage') && (
        <Card size="small" title="备份列表" extra={<Button size="small" onClick={() => void run(async () => { const n = await ops.backupPrune(); message.info(`已清理 ${n} 份过期备份。`); }, '')}>按保留策略清理</Button>}>
          <Table<ops.BackupRecord> rowKey="id" size="small" pagination={{ pageSize: 10 }} dataSource={list}
            columns={[
              { title: '时间', dataIndex: 'createdAt', render: (v: number) => dayjs(v).format('YYYY-MM-DD HH:mm:ss') },
              { title: '类型', dataIndex: 'kind', render: (v: number) => KIND[v] },
              { title: '大小', dataIndex: 'fileSize', render: fmtSize },
              { title: '加密', dataIndex: 'isEncrypted', render: (v: boolean) => (v ? '是' : '否') },
              { title: '文件', dataIndex: 'fileExists', render: (v: boolean) => (v ? <Tag color="green">存在</Tag> : <Tag color="red">已丢失</Tag>) },
              { title: '数据概况', dataIndex: 'rowsSummary', render: (v: Record<string, number>) => `名单 ${v.participant ?? 0} · 中奖 ${v.win_record ?? 0}` },
              { title: '操作', render: (_: unknown, r) => (
                <Space>
                  <a onClick={() => {
                    if (r.isEncrypted) {
                      let p = '';
                      Modal.confirm({ title: '校验加密备份', content: <Input.Password placeholder="备份口令" onChange={(e) => (p = e.target.value)} />, onOk: async () => { try { const v = await ops.backupVerify(r.id, undefined, p); message.success(v.integrityOk ? '校验通过。' : '校验未通过。'); } catch (e) { showError(e); return Promise.reject(e); } } });
                    } else {
                      void act(async () => { const v = await ops.backupVerify(r.id); message[v.integrityOk && v.shaOk ? 'success' : 'error'](v.integrityOk && v.shaOk ? '校验通过：哈希一致，数据库完整。' : '校验未通过。'); });
                    }
                  }}>校验</a>
                  {can('backup:restore') && <a style={{ color: '#cf1322' }} onClick={() => restore(r.filePath, r.isEncrypted)}>恢复</a>}
                </Space>
              ) },
            ]}
          />
        </Card>
      )}
      {can('system:reset') && (
        <Card size="small" title="危险操作">
          <Form layout="inline"><Form.Item><Button danger onClick={reset}>数据重置…</Button></Form.Item></Form>
        </Card>
      )}
    </Space>
  );
}
