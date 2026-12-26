import { useCallback, useEffect, useState } from 'react';
import dayjs from 'dayjs';
import { Alert, Button, Card, Col, Row, Space, Statistic, Tag, Typography } from 'antd';
import * as ops from '../api/ops';
import { can } from '../api/session';

interface Entry { key: string; label: string; icon: JSX.Element }

export const HEALTH_REFRESH_MS = 30_000;
const BUSINESS = ['wizard', 'participants', 'prizes', 'activities', 'lottery', 'records', 'history'];

/** 首页（FR-25）：向导入口、中奖统计、健康红绿灯与快捷入口。 */
export default function Dashboard({ entries, onOpen }: { entries: Entry[]; onOpen: (key: string) => void }) {
  const [stats, setStats] = useState<ops.Stats | null>(null);
  const [health, setHealth] = useState<ops.Check[]>([]);

  const [checkedAt, setCheckedAt] = useState<number | null>(null);
  const [healthFailed, setHealthFailed] = useState(false);

  const refresh = useCallback(() => {
    if (can('record:view')) ops.recordStats().then(setStats).catch(() => undefined);
    if (can('ops:view')) {
      ops.sysHealth()
        .then((h) => { setHealth(h); setCheckedAt(Date.now()); setHealthFailed(false); })
        .catch(() => setHealthFailed(true));
    }
  }, []);

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, HEALTH_REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const business = entries.filter((e) => BUSINESS.includes(e.key));
  const system = entries.filter((e) => !BUSINESS.includes(e.key));
  const tiles = (title: string, list: Entry[]) => list.length > 0 && (
    <Card size="small" title={title}>
      <Row gutter={[12, 12]}>
        {list.map((e) => (
          <Col span={6} key={e.key}><Card hoverable size="small" onClick={() => onOpen(e.key)}><Space>{e.icon}<Typography.Text strong>{e.label}</Typography.Text></Space></Card></Col>
        ))}
      </Row>
    </Card>
  );

  return (
    <Space direction="vertical" style={{ width: '100%' }} size="middle">
      {entries.some((e) => e.key === 'wizard') && (
        <Alert type="info" showIcon message="第一次使用或准备一场抽奖？跟着向导从头做到归档即可，不用在各个菜单间来回切换。"
          action={<Button type="primary" onClick={() => onOpen('wizard')}>开始抽奖配置</Button>} />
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
      {tiles('抽奖业务（向导里都包含，也可单独打开）', business)}
      {tiles('系统与维护', system)}
    </Space>
  );
}
