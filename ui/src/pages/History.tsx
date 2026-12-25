import { useEffect, useState } from 'react';
import dayjs from 'dayjs';
import { Alert, Button, Card, Empty, Select, Space, Table, Tag, Typography } from 'antd';
import * as rd from '../api/round';
import { fairnessReport } from '../api/ops';
import { dateStamp, downloadBase64 } from '../utils/files';
import { act, showError } from '../utils/useAsync';
import { clientPager } from '../utils/pagination';

const EVENT_LABEL: Record<string, string> = {
  freeze: '冻结名单池', unfreeze: '解除冻结', start: '开始', draw: '抽取', finish: '结束抽取', game_open: '抽奖品开场',
  confirm: '确认结果', void: '作废本轮', redraw: '补抽建轮',
};

/** 抽奖回看（§16.1）：按轮次展示事件时间线、中奖名单与公平性复算。只读。 */
export default function History() {
  const [acts, setActs] = useState<{ id: number; name: string }[]>([]);
  const [aid, setAid] = useState<number>();
  const [rounds, setRounds] = useState<rd.Round[]>([]);
  const [round, setRound] = useState<rd.Round>();
  const [events, setEvents] = useState<rd.DrawEvent[]>([]);
  const [winners, setWinners] = useState<rd.Winner[]>([]);
  const [report, setReport] = useState<rd.VerifyReport | null>(null);

  useEffect(() => {
    rd.historyActivities().then(setActs).catch(showError);
  }, []);

  const pickActivity = (id: number) => {
    setAid(id);
    setRound(undefined);
    setReport(null);
    rd.roundList(id).then(setRounds).catch(showError);
  };
  const pickRound = (id: number) => {
    setRound(rounds.find((r) => r.id === id));
    setReport(null);
    Promise.all([rd.drawEventList(id), rd.roundWinners(id)])
      .then(([e, w]) => { setEvents(e); setWinners(w); })
      .catch(showError);
  };

  return (
    <Space direction="vertical" style={{ width: '100%' }} size="middle">
      <Space wrap>
        <Select placeholder="选择活动" style={{ width: 260 }} options={acts.map((a) => ({ value: a.id, label: a.name }))} onChange={pickActivity} />
        <Select placeholder="选择轮次" style={{ width: 320 }} value={round?.id} onChange={pickRound}
          options={rounds.map((r) => ({ value: r.id, label: `${r.prizeName} · ${r.name}（${r.statusLabel}）` }))} />
        {round && <Button onClick={() => rd.fairnessVerify(round.id).then(setReport).catch(showError)}>复算验证</Button>}
        {aid !== undefined && <Button onClick={() => void act(async () => { const f = await fairnessReport(aid); downloadBase64(f.dataBase64, f.mime, `公平性报告-${dateStamp()}.html`); })}>导出公平性报告</Button>}
      </Space>
      {!round && <Empty description="请先选择活动和轮次" />}
      {report && (
        <Alert showIcon type={report.ok ? 'success' : 'error'}
          message={report.ok ? (report.revealed ? '复算通过：结果与公示哈希一致' : '名单池哈希一致（种子尚未公开）') : '复算未通过，请立即停止发奖并联系维护人员'}
          description={<Typography.Text style={{ wordBreak: 'break-all' }}>种子哈希：{report.seedHash ?? '—'} · 名单池哈希：{report.memberHash ?? '—'}</Typography.Text>} />
      )}
      {round && (
        <>
          <Card size="small" title="中奖名单">
            <Table<rd.Winner> size="small" rowKey="id" dataSource={winners} pagination={clientPager('人')}
              columns={[
                { title: '序号', dataIndex: 'seq', width: 70 },
                { title: '工号', dataIndex: 'staffNo' },
                { title: '姓名', dataIndex: 'name' },
                { title: '部门', dataIndex: 'department' },
                { title: '内定', dataIndex: 'isFixed', render: (v: boolean) => (v ? <Tag color="orange">内定</Tag> : '—') },
              ]} />
          </Card>
          <Card size="small" title="过程时间线">
            <Table<rd.DrawEvent> size="small" rowKey="id" dataSource={events} pagination={clientPager('条')}
              columns={[
                { title: '时间', dataIndex: 'ts', render: (v: number) => dayjs(v).format('YYYY-MM-DD HH:mm:ss') },
                { title: '操作人', dataIndex: 'actor' },
                { title: '事件', dataIndex: 'kind', render: (v: string) => EVENT_LABEL[v] ?? v },
              ]} />
          </Card>
        </>
      )}
    </Space>
  );
}
