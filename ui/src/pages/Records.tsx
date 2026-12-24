import { useEffect, useRef, useState } from 'react';
import { Button, Card, Input, Modal, Popconfirm, Select, Space, Statistic, Table, Tag, message } from 'antd';
import { activityPage, type Activity } from '../api/prep';
import * as ops from '../api/ops';
import { CLAIM_LABEL, type RecordFilter, type Stats, type WinRecord } from '../api/ops';
import { can } from '../api/session';
import { dateStamp, downloadBase64 } from '../utils/files';
import { act, showError, usePagedList } from '../utils/useAsync';
import SearchBox from '../components/SearchBox';
import { serverPager } from '../utils/pagination';
import { cleanClaimCode, cleanMultiline, cleanText } from '../utils/validators';

const COLOR = ['gold', 'green', 'default', 'red'];

/** 中奖核验与台账：扫码枪（确认码精确查询）→ 核销；弃奖/作废需理由；导出台账与未领取清单。 */
export default function Records() {
  const [acts, setActs] = useState<Activity[]>([]);
  const [filter, setFilter] = useState<RecordFilter>({});
  const [stats, setStats] = useState<Stats | null>(null);
  const [scan, setScan] = useState('');
  const [hit, setHit] = useState<WinRecord[] | null>(null);
  const [operator, setOperator] = useState('');
  const scanRef = useRef<HTMLInputElement>(null);
  const list = usePagedList((f: RecordFilter, p, s) => ops.recordPage(f, p, s), filter);

  const refresh = async () => {
    await list.reload();
    setStats(await ops.recordStats(filter.activityId));
  };
  useEffect(() => {
    activityPage(undefined, undefined, 1, 100).then((p) => setActs(p.items)).catch(showError);
  }, []);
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
      await refresh();
    } catch (e) {
      showError(e);
    }
  };

  const ask = (title: string, fn: (reason: string) => Promise<unknown>) => {
    let reason = '';
    Modal.confirm({
      title,
      content: <Input.TextArea rows={3} maxLength={200} placeholder="请填写理由（必填，200 字以内）" onChange={(e) => (reason = cleanMultiline(e.target.value))} />,
      okText: '确定',
      cancelText: '取消',
      onOk: async () => {
        if (!reason.trim()) {
          message.error('请填写理由后再确定。');
          return Promise.reject(new Error('empty'));
        }
        await act(() => fn(reason), '已完成。', refresh);
      },
    });
  };

  const exportLedger = async (unclaimed: boolean) => {
    if (!filter.activityId) return message.warning('请先选择活动。');
    await act(async () => {
      const f = await ops.winExportLedger(filter.activityId as number, unclaimed);
      downloadBase64(f.dataBase64, f.mime, `${unclaimed ? '未领取清单' : '中奖台账'}-${dateStamp()}.xlsx`);
    });
  };

  const exportReport = async () => {
    if (!filter.activityId) return message.warning('请先选择活动。');
    await act(async () => {
      const f = await ops.fairnessReport(filter.activityId as number);
      downloadBase64(f.dataBase64, f.mime, `公平性报告-${dateStamp()}.html`);
    });
  };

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
        <Select allowClear style={{ width: 240 }} placeholder="全部活动" value={filter.activityId} onChange={(v) => setFilter({ ...filter, activityId: v })} options={acts.map((a) => ({ value: a.id, label: a.name }))} />
        <Select allowClear style={{ width: 140 }} placeholder="全部状态" value={filter.claimStatus} onChange={(v) => setFilter({ ...filter, claimStatus: v })} options={CLAIM_LABEL.map((l, i) => ({ value: i, label: l }))} />
        <SearchBox style={{ width: 240 }} placeholder="姓名 / 工号 / 确认码" onSearch={(v) => { list.setPage(1); setFilter({ ...filter, keyword: v }); }} />
        <Button onClick={() => void exportLedger(false)}>导出台账</Button>
        <Button onClick={() => void exportLedger(true)}>导出未领取清单</Button>
        <Button onClick={() => void exportReport()}>导出公平性报告</Button>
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
                  {r.claimStatus === 1 && <span>已于核销，核验人：{r.claimOperator}</span>}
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
        pagination={serverPager(list)}
        columns={[
          { title: '轮次', dataIndex: 'roundName' },
          { title: '奖项', dataIndex: 'prizeName' },
          { title: '姓名', dataIndex: 'name', render: (v: string, r) => <>{v}{r.isFixed && <Tag color="purple" style={{ marginLeft: 6 }}>内定</Tag>}</> },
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
