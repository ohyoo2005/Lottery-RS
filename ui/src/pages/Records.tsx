import { useEffect, useRef, useState } from 'react';
import dayjs from 'dayjs';
import { Button, Card, Input, Popconfirm, Select, Space, Statistic, Table, Tag, message } from 'antd';
import { activityPage, type Activity } from '../api/prep';
import * as ops from '../api/ops';
import { CLAIM_LABEL, type RecordFilter, type Stats, type WinRecord } from '../api/ops';
import { can } from '../api/session';
import { act, showError, usePagedList } from '../utils/useAsync';
import SearchBox from '../components/SearchBox';
import { serverPager } from '../utils/pagination';
import { cleanClaimCode, cleanText } from '../utils/validators';
import { askReason } from '../utils/askReason';
import { exportLedger } from '../utils/report';

const COLOR = ['gold', 'green', 'default', 'red'];

/** 中奖核验与台账：扫码枪（确认码精确查询）→ 核销；弃奖/作废需理由；导出台账与未领取清单。 */
export default function Records({ activityId }: { activityId?: number } = {}) {
  const [acts, setActs] = useState<Activity[]>([]);
  const [filter, setFilter] = useState<RecordFilter>({ activityId });
  const [stats, setStats] = useState<Stats | null>(null);
  const [scan, setScan] = useState('');
  const [hit, setHit] = useState<WinRecord[] | null>(null);
  const [operator, setOperator] = useState('');
  const scanRef = useRef<HTMLInputElement>(null);
  const [sel, setSel] = useState<number[]>([]);
  const list = usePagedList((f: RecordFilter, p, s) => ops.recordPage(f, p, s), filter);

  const refresh = async () => {
    await list.reload();
    setStats(await ops.recordStats(filter.activityId));
  };
  useEffect(() => {
    if (activityId === undefined) activityPage(undefined, undefined, 1, 100).then((p) => setActs(p.items)).catch(showError);
  }, [activityId]);
  useEffect(() => {
    ops.recordStats(filter.activityId).then(setStats).catch(showError);
  }, [filter.activityId]);

  const doScan = async () => {
    if (!scan.trim()) return;
    try {
      const r = await ops.winSearch(scan, true, filter.activityId);
      setHit(r);
      if (r.length === 0) message.warning('没有找到该确认码，请核对后重新扫描。');
    } catch (e) {
      showError(e);
    }
    setScan('');
    scanRef.current?.focus();
  };

  const claim = async (ids: number[]) => {
    try {
      const r = await ops.winClaim(ids, operator);
      if (r.failed.length > 0) message.error(r.failed.map((f) => `${f.code} ${f.msg}`).join('；'));
      else message.success('核销成功。');
      setHit(null);
      setSel([]);
      await refresh();
    } catch (e) {
      showError(e);
    }
  };

  const ask = (title: string, fn: (reason: string) => Promise<unknown>) =>
    askReason({ title, onOk: (reason) => act(() => fn(reason), '已完成。', refresh) });

  const ledger = (unclaimed: boolean) => filter.activityId ? void exportLedger(filter.activityId, unclaimed) : void message.warning('请先选择活动。');

  const rowActions = (r: WinRecord) => (
    <Space>
      {can('record:claim') && r.claimStatus === 0 && <a onClick={() => void claim([r.id])}>核销</a>}
      {can('record:forfeit') && r.claimStatus === 0 && <a onClick={() => ask('登记弃奖', (x) => ops.winForfeit(r.id, x))}>弃奖</a>}
      {can('record:void') && r.claimStatus !== 3 && <a style={{ color: '#cf1322' }} onClick={() => ask('作废中奖记录（释放名额）', (x) => ops.winVoid(r.id, x))}>作废</a>}
    </Space>
  );

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Space wrap>
        {activityId === undefined && <Select allowClear style={{ width: 240 }} placeholder="全部活动" value={filter.activityId} onChange={(v) => setFilter({ ...filter, activityId: v })} options={acts.map((a) => ({ value: a.id, label: a.name }))} />}
        <Select allowClear style={{ width: 140 }} placeholder="全部状态" value={filter.claimStatus} onChange={(v) => setFilter({ ...filter, claimStatus: v })} options={CLAIM_LABEL.map((l, i) => ({ value: i, label: l }))} />
        <SearchBox style={{ width: 240 }} placeholder="姓名 / 工号 / 确认码" onSearch={(v) => { list.setPage(1); setFilter({ ...filter, keyword: v }); }} />
        <Button onClick={() => ledger(false)}>导出台账</Button>
        <Button onClick={() => ledger(true)}>导出未领取清单</Button>
        {sel.length > 0 && (
          <Popconfirm title={`确认核销这 ${sel.length} 条？`} description="请先当面核对奖品已发到本人。" okText="核销" cancelText="取消" onConfirm={() => void claim(sel)}>
            <Button type="primary">批量核销（{sel.length}）</Button>
          </Popconfirm>
        )}
      </Space>
      {stats && (
        <Space size={32}>
          <Statistic title="有效中奖" value={stats.pending + stats.claimed + stats.forfeited} />
          <Statistic title="已领取" value={stats.claimed} />
          <Statistic title="待领取" value={stats.pending} />
          <Statistic title="已弃奖" value={stats.forfeited} />
          <Statistic title="已作废" value={stats.voided} />
          <Statistic title="领取率" value={Math.round(stats.claimRate * 100)} suffix="%" />
        </Space>
      )}
      {can('record:claim') && (
        <Card size="small" title="扫码核验（扫码枪：光标在输入框内，扫描后自动回车）">
          <Space wrap>
            <Input ref={scanRef as never} autoFocus style={{ width: 260 }} placeholder="确认码" maxLength={32} autoComplete="off" value={scan} onChange={(e) => setScan(cleanClaimCode(e.target.value))} onPressEnter={() => void doScan()} />
            <Input style={{ width: 160 }} maxLength={40} placeholder="核验人（默认当前账号）" value={operator} onChange={(e) => setOperator(cleanText(e.target.value))} />
            <Button type="primary" onClick={() => void doScan()}>查询</Button>
          </Space>
          {hit && hit.length > 0 && (
            <div style={{ marginTop: 12 }}>
              {hit.slice(0, 10).map((r) => (
                <Space key={r.id} size={16}>
                  <b>{r.name}</b><span>{r.department} · {r.staffNo}</span><span>{r.prizeName}</span>
                  <Tag color={COLOR[r.claimStatus]}>{CLAIM_LABEL[r.claimStatus]}</Tag>
                  {r.claimStatus === 0 && <Popconfirm title="确认核销？" onConfirm={() => void claim([r.id])}><Button type="primary" size="small">核销</Button></Popconfirm>}
                  {r.claimStatus === 1 && <span>已于 {dayjs(r.claimedAt).format('MM-DD HH:mm')} 核销，核验人：{r.claimOperator}</span>}
                </Space>
              ))}
            </div>
          )}
        </Card>
      )}
      <Table<WinRecord>
        rowKey="id"
        size="small"
        loading={list.loading}
        dataSource={list.data.items}
        rowSelection={can('record:claim') ? { selectedRowKeys: sel, onChange: (k) => setSel(k as number[]), getCheckboxProps: (r) => ({ disabled: r.claimStatus !== 0 }) } : undefined}
        pagination={serverPager(list)}
        columns={[
          { title: '轮次', dataIndex: 'roundName' },
          { title: '奖项', dataIndex: 'prizeName' },
          { title: '姓名', dataIndex: 'name' },
          { title: '部门', dataIndex: 'department' },
          { title: '工号', dataIndex: 'staffNo' },
          { title: '确认码', dataIndex: 'claimCode' },
          { title: '状态', dataIndex: 'claimStatus', render: (v: number) => <Tag color={COLOR[v]}>{CLAIM_LABEL[v]}</Tag> },
          { title: '核验人', dataIndex: 'claimOperator', render: (v: string | null) => v ?? '-' },
          { title: '备注', render: (_: unknown, r) => r.forfeitReason ?? r.voidReason ?? '' },
          { title: '操作', render: (_: unknown, r) => rowActions(r) },
        ]}
      />
    </Space>
  );
}
