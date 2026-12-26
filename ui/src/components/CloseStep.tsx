import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Modal, Space, Typography } from 'antd';
import { activitySetStatus, type ActivityDetail, type StatusAction } from '../api/prep';
import * as ops from '../api/ops';
import * as rd from '../api/round';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';
import { exportFairnessReport, exportLedger } from '../utils/report';

/** 向导最后一步：领奖清点 → 导出存档 → 备份 → 结束并归档（设计 §2.4 收尾）。 */
export default function CloseStep({ d, onChange, onClaim }: { d: ActivityDetail; onChange: () => void; onClaim: () => void }) {
  const [pending, setPending] = useState<number | null>(null);
  const [open, setOpen] = useState(0);

  const load = useCallback(() => {
    if (!can('record:view')) return;
    ops.recordStats(d.id).then((s) => setPending(s.pending)).catch(showError);
    rd.roundList(d.id)
      .then((rs) => setOpen(rs.filter((r) => r.status === rd.ROUND.DRAWING || r.status === rd.ROUND.PENDING).length))
      .catch(showError);
  }, [d.id]);
  useEffect(load, [load]);

  const change = (action: StatusAction, ok: string) => act(() => activitySetStatus(d.id, action), ok, () => { onChange(); load(); });
  const unclaimed = pending ? `还有 ${pending} 个奖没有领取。` : '';

  const next = () => {
    switch (d.status) {
      case 0: return <Alert type="info" showIcon message="这个活动还没有开奖，开奖结束后再来这里收尾。" />;
      case 1: return can('activity:draw') && (
        <Button type="primary" size="large" disabled={open > 0} onClick={() => Modal.confirm({
          title: '结束活动？',
          content: `${unclaimed}结束后不能再抽奖，也不能修改名单池与奖项；领奖核销不受影响。`,
          okText: '结束', cancelText: '取消', onOk: () => change('complete', '活动已结束。'),
        })}>结束活动</Button>
      );
      case 2: return can('activity:draw') && <Button type="primary" size="large" onClick={() => void change('activate', '活动已恢复。')}>恢复活动</Button>;
      case 3: return can('activity:archive') && (
        <Button type="primary" size="large" onClick={() => Modal.confirm({
          title: '归档活动？',
          content: `${unclaimed}归档后活动只读。请确认台账和公平性报告已经导出。`,
          okText: '归档', cancelText: '取消', onOk: () => change('archive', '活动已归档。'),
        })}>归档活动</Button>
      );
      default: return <Alert type="success" showIcon message="这场活动已经归档，收尾完成。" description="个人信息保留期到后，可到“运维与备份”按活动清除。" />;
    }
  };

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Card size="small" title="1. 清点领奖">
        {!can('record:view') ? <Typography.Text type="secondary">当前账号没有查看中奖记录的权限。</Typography.Text> : (
          <Space wrap>
            <Typography.Text>{pending === null ? '正在清点…' : pending === 0 ? '没有待领取的奖。' : unclaimed}</Typography.Text>
            {!!pending && <Button onClick={onClaim}>去核验领奖</Button>}
          </Space>
        )}
      </Card>
      <Card size="small" title="2. 导出存档">
        <Space wrap>
          <Button disabled={!can('record:view')} onClick={() => void exportLedger(d.id, false)}>导出中奖台账</Button>
          <Button disabled={!can('record:view')} onClick={() => void exportLedger(d.id, true)}>导出未领取清单</Button>
          <Button disabled={!can('record:view')} onClick={() => void exportFairnessReport(d.id)}>导出公平性报告</Button>
        </Space>
      </Card>
      <Card size="small" title="3. 备份数据">
        {can('backup:export')
          ? <Button onClick={() => void act(() => ops.backupCreate(false), '备份已创建，可在“运维与备份”查看。')}>立即备份</Button>
          : <Typography.Text type="secondary">当前账号没有备份权限；系统仍会在每轮确认后自动备份。</Typography.Text>}
      </Card>
      <Card size="small" title="4. 结束并归档">
        {open > 0 && <Alert type="warning" showIcon style={{ marginBottom: 8 }} message={`还有 ${open} 个轮次没有公布完毕或确认，请先回到“开始抽奖”处理。`} />}
        {next()}
      </Card>
    </Space>
  );
}
