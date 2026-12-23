import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Descriptions, Form, Input, InputNumber, Modal, Space, Switch, Table, Tag, message } from 'antd';
import dayjs from 'dayjs';
import * as ops from '../api/ops';
import * as m5 from '../api/m5';
import { activityPage, type Activity } from '../api/prep';
import { Select } from 'antd';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';
import DataResetModal from '../components/DataResetModal';
import { diagExport } from '../api/shell';
import { dateStamp, downloadBase64 } from '../utils/files';
import { clientPager, PAGE_SIZES } from '../utils/pagination';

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
  const [resetting, setResetting] = useState(false);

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
          {encrypted && <Input.Password maxLength={128} placeholder="备份口令" onChange={(e) => (p = e.target.value)} />}
          <Input maxLength={7} placeholder="请输入 RESTORE 以确认" onChange={(e) => (confirm = e.target.value)} />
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

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      {note && (note.restoredFrom
        ? <Alert type="warning" showIcon message={`数据库已从 ${dayjs(note.backupCreatedAt).format('YYYY-MM-DD HH:mm')} 的备份自动恢复`} description={`损坏文件已隔离为 ${note.quarantined}。该备份之后的数据可能缺失，请人工核对。`} />
        : <Alert type="error" showIcon message="数据库损坏且没有可用备份：当前使用的是全新的空数据库" description={`损坏文件已隔离保留为 ${note.quarantined}，请勿删除并联系维护人员尝试恢复。现在可以重新导入名单继续使用；若有旧备份，可在下方“备份列表”恢复。`} />)}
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
            {enc && <Input.Password style={{ width: 200 }} placeholder="备份口令（至少 8 位，务必牢记）" maxLength={128} value={pass} onChange={(e) => setPass(e.target.value)} />}
            <Input style={{ width: 260 }} placeholder="备份到其他目录/U 盘（可空，默认本机备份目录）" maxLength={260} value={target} onChange={(e) => setTarget(e.target.value.replace(/[<>"|?*]/g, ''))} />
            <Button onClick={() => void ops.pickFolder().then((d) => d && setTarget(d)).catch(showError)}>选择目录…</Button>
            <Button type="primary" loading={busy} onClick={() => void run(() => ops.backupCreate(enc, pass || undefined, target || undefined), '备份已创建。')}>立即备份</Button>
          </Space>
        </Card>
      )}
      {can('backup:manage') && (
        <Card size="small" title="备份列表" extra={<Button size="small" onClick={() => void run(async () => { const n = await ops.backupPrune(); message.info(`已清理 ${n} 份过期备份。`); }, '')}>按保留策略清理</Button>}>
          <Table<ops.BackupRecord> rowKey="id" size="small" pagination={clientPager('份')} dataSource={list}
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
                      Modal.confirm({ title: '校验加密备份', content: <Input.Password maxLength={128} placeholder="备份口令" onChange={(e) => (p = e.target.value)} />, onOk: async () => { try { const v = await ops.backupVerify(r.id, undefined, p); message.success(v.integrityOk ? '校验通过。' : '校验未通过。'); } catch (e) { showError(e); return Promise.reject(e); } } });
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
      {can('ops:view') && <DataBrowse />}
      {can('participant:delete') && <Retention />}
      {can('ops:view') && (
        <Card size="small" title="故障排查">
          <Space wrap>
            <Button onClick={() => void act(async () => { const f = await diagExport(); downloadBase64(f.dataBase64, f.mime, `诊断包-${dateStamp()}.json`); }, '诊断包已导出，可直接交给维护人员。')}>导出诊断包</Button>
            <span>包含版本、健康检查、各表行数与运行日志；不包含名单、手机号和口令。</span>
          </Space>
        </Card>
      )}
      <AboutCard />
      {resetting && <DataResetModal onClose={() => setResetting(false)} onDone={() => { setResetting(false); void load(); }} />}
      {can('system:reset') && (
        <Card size="small" title="危险操作">
          <Form layout="inline"><Form.Item><Button danger onClick={() => setResetting(true)}>数据重置…</Button></Form.Item></Form>
        </Card>
      )}
    </Space>
  );
}

/** 数据浏览：只读、白名单表、手机号/头像/种子等敏感列不展示。 */
function DataBrowse() {
  const [stats, setStats] = useState<m5.TableStat[]>([]);
  const [table, setTable] = useState<string>();
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [data, setData] = useState<{ cols: string[]; rows: unknown[][]; total: number }>({ cols: [], rows: [], total: 0 });
  useEffect(() => { m5.dbStats().then(setStats).catch(showError); }, []);
  useEffect(() => {
    if (!table) return;
    m5.dataBrowse(table, page, size).then((p) => setData({ cols: (p.items[0] ?? []) as string[], rows: p.items.slice(1), total: p.total })).catch(showError);
  }, [table, page, size]);
  return (
    <Card size="small" title="数据浏览（只读）">
      <Select style={{ width: 280 }} placeholder="选择数据表" value={table} onChange={(v) => { setTable(v); setPage(1); }}
        options={stats.map((s) => ({ value: s.name, label: `${s.name}（${s.rows} 行）` }))} />
      {table && (
        <Table size="small" style={{ marginTop: 12 }} rowKey={(_, i) => String(i)} scroll={{ x: true }}
          dataSource={data.rows}
          pagination={{ current: page, pageSize: size, total: data.total, showSizeChanger: true, pageSizeOptions: PAGE_SIZES, showTotal: (n) => `共 ${n} 行`, onChange: (p, s) => { setPage(s !== size ? 1 : p); setSize(s); } }}
          columns={data.cols.map((c, i) => ({ title: c, render: (_: unknown, r: unknown[]) => (r[i] == null ? '-' : String(r[i])) }))} />
      )}
    </Card>
  );
}

/** 保留期清除：对已归档活动，到期后一键清除其名单池成员的个人信息。 */
function Retention() {
  const [acts, setActs] = useState<Activity[]>([]);
  const [aid, setAid] = useState<number>();
  const [days, setDays] = useState(90);
  const [n, setN] = useState<number | null>(null);
  useEffect(() => { activityPage(4, undefined, 1, 100).then((p) => setActs(p.items)).catch(showError); }, []);
  const purge = () => {
    let confirm = '';
    Modal.confirm({
      title: '保留期清除个人信息',
      content: (<Space direction="vertical" style={{ width: '100%' }}>
        <Alert type="error" showIcon message={`将永久清除 ${n ?? 0} 人的姓名、手机号、头像（中奖统计保留），无法恢复。建议先备份。`} />
        <Input maxLength={5} placeholder="请输入 PURGE 以确认" onChange={(e) => (confirm = e.target.value)} />
      </Space>),
      okText: '清除', okButtonProps: { danger: true }, cancelText: '取消',
      onOk: async () => { try { const c = await m5.piiRetentionPurge(aid as number, days, confirm); message.success(`已清除 ${c} 人。`); setN(null); } catch (e) { showError(e); return Promise.reject(e); } },
    });
  };
  return (
    <Card size="small" title="个人信息保留期清除（已归档活动）">
      <Space wrap>
        <Select style={{ width: 240 }} placeholder="选择已归档活动" value={aid} onChange={(v) => { setAid(v); setN(null); }} options={acts.map((a) => ({ value: a.id, label: a.name }))} />
        <InputNumber style={{ width: 140 }} min={0} max={3650} precision={0} addonAfter="天" value={days} onChange={(v) => { setDays(v ?? 90); setN(null); }} />
        <Button disabled={!aid} onClick={() => void act(async () => setN(await m5.piiRetentionPreview(aid as number)))}>预览人数</Button>
        <Button danger disabled={!aid || !n} onClick={purge}>清除{n != null ? `（${n} 人）` : ''}</Button>
      </Space>
    </Card>
  );
}

/** 关于：版本与主程序 sha256，用于与发布页 SHA256SUMS.txt 比对（自校验）。 */
function AboutCard() {
  const [a, setA] = useState<m5.About | null>(null);
  useEffect(() => { m5.appAbout().then(setA).catch(() => undefined); }, []);
  if (!a) return null;
  return (
    <Card size="small" title="关于">
      <Descriptions size="small" column={1}>
        <Descriptions.Item label="版本">{a.version}</Descriptions.Item>
        <Descriptions.Item label="主程序 SHA-256">{a.exeSha256 ?? '无法读取'}</Descriptions.Item>
      </Descriptions>
    </Card>
  );
}
