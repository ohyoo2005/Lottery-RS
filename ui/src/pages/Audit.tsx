import { useEffect, useState } from 'react';
import { Alert, Button, DatePicker, Input, Select, Space, Table, Typography } from 'antd';
import dayjs from 'dayjs';
import * as ops from '../api/ops';
import { can } from '../api/session';
import { dateStamp, downloadBase64 } from '../utils/files';
import { act, showError, usePagedList } from '../utils/useAsync';
import { actionLabel, detailLabel, targetLabel } from '../utils/auditLabels';
import { serverPager } from '../utils/pagination';
import { cleanUsername } from '../utils/validators';

/** 审计日志：筛选、导出、哈希链校验（链校验结果可视化，A1）。 */
export default function Audit() {
  const [filter, setFilter] = useState<ops.AuditFilter>({});
  const [actions, setActions] = useState<string[]>([]);
  const [who, setWho] = useState('');
  const [chain, setChain] = useState<{ checked: number; brokenAt: number | null; ok: boolean } | null>(null);
  const list = usePagedList((f: ops.AuditFilter, p, s) => ops.auditPage(f, p, s), filter, 50);
  useEffect(() => {
    ops.auditActions().then(setActions).catch(showError);
  }, []);

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Space wrap>
        <Select allowClear showSearch style={{ width: 220 }} placeholder="全部动作" onChange={(v) => setFilter({ ...filter, action: v })} optionFilterProp="label" options={actions.map((a) => ({ value: a, label: actionLabel(a) }))} />
        <Input allowClear maxLength={32} style={{ width: 160 }} placeholder="操作人账号" value={who}
          onChange={(e) => { const v = cleanUsername(e.target.value); setWho(v); list.setPage(1); setFilter({ ...filter, username: v || undefined }); }} />
        <DatePicker.RangePicker showTime onChange={(v) => setFilter({ ...filter, from: v?.[0]?.valueOf(), to: v?.[1]?.valueOf() })} />
        <Button onClick={() => void act(async () => { const f = await ops.auditExport(filter); downloadBase64(f.dataBase64, f.mime, `审计日志-${dateStamp()}.xlsx`); })}>导出</Button>
        {can('audit:verify') && <Button type="primary" onClick={() => void act(async () => setChain(await ops.auditVerifyChain()), undefined, list.reload)}>校验哈希链</Button>}
      </Space>
      {chain && (
        <Alert showIcon type={chain.ok ? 'success' : 'error'} message={chain.ok ? `哈希链完整：已校验 ${chain.checked} 条。` : `哈希链在第 ${chain.brokenAt} 条处断裂：请保护现场并联系审计人员。`} />
      )}
      <Table<ops.AuditItem>
        rowKey="seq" size="small" loading={list.loading} dataSource={list.data.items}
        pagination={serverPager(list)}
        columns={[
          { title: '序号', dataIndex: 'seq', width: 80 },
          { title: '时间', dataIndex: 'ts', width: 170, render: (v: number) => dayjs(v).format('YYYY-MM-DD HH:mm:ss') },
          { title: '操作人', dataIndex: 'username', width: 100 },
          { title: '动作', dataIndex: 'action', width: 160, render: (v: string) => <span title={v}>{actionLabel(v)}</span> },
          { title: '对象', width: 160, render: (_: unknown, r) => targetLabel(r.targetKind, r.targetId) },
          { title: '详情', dataIndex: 'detail', render: (v: unknown, r) => (
            <Typography.Paragraph type="secondary" style={{ margin: 0, maxWidth: 460 }} ellipsis={{ rows: 2, expandable: true, symbol: '展开' }}>
              {detailLabel(r.action, v)}
            </Typography.Paragraph>) },
        ]}
      />
    </Space>
  );
}
