import { useCallback, useEffect, useState } from 'react';
import dayjs from 'dayjs';
import { Alert, Button, Card, Col, Row, Space, Statistic, Steps, Tag, Typography } from 'antd';
import { participantPage } from '../api/prep';
import * as ops from '../api/ops';
import { can } from '../api/session';

interface Entry { key: string; label: string; icon: JSX.Element }

export const HEALTH_REFRESH_MS = 30_000;

/** 仪表盘（FR-25）：功能入口、中奖统计、健康红绿灯与首次使用四步引导。 */
export default function Dashboard({ entries, onOpen }: { entries: Entry[]; onOpen: (key: string) => void }) {
  const [stats, setStats] = useState<ops.Stats | null>(null);
  const [health, setHealth] = useState<ops.Check[]>([]);
  const [people, setPeople] = useState<number | null>(null);

  const [checkedAt, setCheckedAt] = useState<number | null>(null);
  const [healthFailed, setHealthFailed] = useState(false);

  const refresh = useCallback(() => {
    if (can('record:view')) ops.recordStats().then(setStats).catch(() => undefined);
    if (can('ops:view')) {
      ops.sysHealth()
        .then((h) => { setHealth(h); setCheckedAt(Date.now()); setHealthFailed(false); })
        .catch(() => setHealthFailed(true));
    }
    if (can('participant:manage')) participantPage({}, 1, 1).then((p) => setPeople(p.total)).catch(() => undefined);
  }, []);

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, HEALTH_REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  // 名单为空视为首次使用，按四步引导（只列出当前账号能打开的步骤）
  const steps = [
    { key: 'participants', title: '导入名单' },
    { key: 'prizes', title: '建立奖项' },
    { key: 'activities', title: '创建活动并绑定奖项' },
    { key: 'ops', title: '设置备份目录并做一次备份' },
  ].filter((s) => entries.some((e) => e.key === s.key));

  return (
    <Space direction="vertical" style={{ width: '100%' }} size="middle">
      {entries.some((e) => e.key === 'wizard') && (
        <Alert type="info" showIcon message="准备一场抽奖？跟着向导按顺序做完即可，不用在各个菜单间来回切换。"
          action={<Button type="primary" onClick={() => onOpen('wizard')}>开始抽奖配置</Button>} />
      )}
      {people === 0 && steps.length > 0 && (
        <Card size="small" title="首次使用：按下面四步准备">
          <Steps direction="vertical" size="small" current={-1} items={steps.map((s) => ({
            title: <Button type="link" style={{ padding: 0 }} onClick={() => onOpen(s.key)}>{s.title}</Button>,
          }))} />
        </Card>
      )}
      {stats && (
        <Row gutter={12}>
          <Col span={6}><Card size="small"><Statistic title="中奖记录" value={stats.total} /></Card></Col>
          <Col span={6}><Card size="small"><Statistic title="已领取" value={stats.claimed} /></Card></Col>
          <Col span={6}><Card size="small"><Statistic title="待领取" value={stats.pending} /></Card></Col>
          <Col span={6}><Card size="small"><Statistic title="已弃奖" value={stats.forfeited} /></Card></Col>
        </Row>
      )}
      {health.length > 0 && (
        <Card size="small" title="健康状态" extra={(
          <Space>
            <Typography.Text type="secondary">每 30 秒自动检查{checkedAt ? ` · 更新于 ${dayjs(checkedAt).format('HH:mm:ss')}` : ''}</Typography.Text>
            <Button size="small" onClick={refresh}>立即检查</Button>
          </Space>
        )}>
          {healthFailed && <Alert type="warning" showIcon style={{ marginBottom: 8 }} message="本次检查没有成功，下面是上一次的结果；稍后会自动重试。" />}
          <Space wrap>{health.map((h) => <Tag key={h.key} title={h.detail} color={h.level === 'ok' ? 'green' : h.level === 'warn' ? 'orange' : 'red'}>{h.label}{h.level !== 'ok' && `：${h.detail}`}</Tag>)}</Space>
        </Card>
      )}
      <Card size="small" title="功能入口">
        <Row gutter={[12, 12]}>
          {entries.map((e) => (
            <Col span={6} key={e.key}><Card hoverable size="small" onClick={() => onOpen(e.key)}><Space>{e.icon}<Typography.Text strong>{e.label}</Typography.Text></Space></Card></Col>
          ))}
        </Row>
      </Card>
    </Space>
  );
}
