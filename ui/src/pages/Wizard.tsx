import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Select, Space, Spin, Steps, Typography } from 'antd';
import { activityGet, activityPage, activitySetStatus, participantPage, prizePage, type Activity, type ActivityDetail } from '../api/prep';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';
import MediaSettings from '../components/MediaSettings';
import { ActivityModal, PoolTab, PrizesTab, RulesTab } from './Activities';
import Lottery from './Lottery';
import Participants from './Participants';
import Prizes from './Prizes';
import StyleTab from './StyleTab';

const STEPS = ['导入名单', '建立奖项', '创建活动', '奖项名额', '名单池', '中奖规则（可选）', '大屏与声音', '轮次与开奖'];

/** 抽奖配置向导：把一场抽奖需要的全部配置按顺序放在一页里完成。 */
export default function Wizard() {
  const [step, setStep] = useState(0);
  const [acts, setActs] = useState<Activity[]>([]);
  const [aid, setAid] = useState<number>();
  const [detail, setDetail] = useState<ActivityDetail | null>(null);
  const [counts, setCounts] = useState({ people: 0, prizes: 0 });
  const [creating, setCreating] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const [p, z, a] = await Promise.all([
        can('participant:manage') ? participantPage({}, 1, 1) : null,
        can('prize:manage') ? prizePage(undefined, true, 1, 1) : null,
        activityPage(undefined, undefined, 1, 100),
      ]);
      setCounts({ people: p?.total ?? 0, prizes: z?.total ?? 0 });
      // 已结束/归档的活动不能再配置
      setActs(a.items.filter((x) => x.status <= 2));
      setDetail(aid ? await activityGet(aid) : null);
    } catch (e) {
      showError(e);
    }
  }, [aid]);
  useEffect(() => { void refresh(); }, [refresh, step]);

  const editable = detail ? detail.status <= 2 : false;
  const done = [
    counts.people > 0,
    counts.prizes > 0,
    !!aid,
    (detail?.prizes.length ?? 0) > 0,
    (detail?.memberCount ?? 0) > 0,
    false,
    false,
    detail?.status === 1,
  ];

  const needActivity = step >= 3 && !detail;
  const body = () => {
    if (needActivity) return aid ? <Spin /> : <Alert type="warning" showIcon message="请先在第 3 步选择或新建一个活动。" action={<Button onClick={() => setStep(2)}>去选择</Button>} />;
    switch (step) {
      case 0: return can('participant:manage') ? <Participants /> : <Alert type="info" message="当前账号没有名单管理权限，请让管理员完成这一步。" />;
      case 1: return can('prize:manage') ? <Prizes /> : <Alert type="info" message="当前账号没有奖项管理权限，请让管理员完成这一步。" />;
      case 2: return (
        <Space direction="vertical" size={12}>
          <Typography.Text>选择一个尚未结束的活动继续配置，或新建一个。</Typography.Text>
          <Space wrap>
            <Select style={{ width: 320 }} placeholder="选择活动" value={aid} onChange={setAid} options={acts.map((a) => ({ value: a.id, label: a.name }))} />
            {can('activity:create') && <Button type="primary" onClick={() => setCreating(true)}>新建活动</Button>}
          </Space>
        </Space>
      );
      case 3: return detail && <PrizesTab d={detail} editable={editable} onChange={() => void refresh()} />;
      case 4: return detail && <PoolTab d={detail} editable={editable} onChange={() => void refresh()} />;
      case 5: return detail && <RulesTab d={detail} editable={editable && can('activity:edit')} />;
      case 6: return detail && (
        <Space direction="vertical" size={16} style={{ width: '100%' }}>
          <StyleTab id={detail.id} editable={editable && can('activity:edit')} />
          <MediaSettings />
        </Space>
      );
      default: return detail && (
        <Space direction="vertical" size={12} style={{ width: '100%' }}>
          {detail.status !== 1 && (
            <Alert type="warning" showIcon message="活动还没有激活，激活后才能开奖。"
              action={can('activity:draw') && <Button type="primary" onClick={() => void act(() => activitySetStatus(detail.id, 'activate'), '活动已激活。', refresh)}>激活活动</Button>} />
          )}
          <Lottery key={detail.id} activityId={detail.id} />
        </Space>
      );
    }
  };

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Steps labelPlacement="vertical" size="small" current={step} onChange={setStep}
        items={STEPS.map((title, i) => ({ title, status: i === step ? 'process' : done[i] ? 'finish' : 'wait' }))} />
      <Card title={`第 ${step + 1} 步：${STEPS[step]}`} extra={(
        <Space>
          <Button disabled={step === 0} onClick={() => setStep(step - 1)}>上一步</Button>
          <Button type="primary" disabled={step === STEPS.length - 1} onClick={() => setStep(step + 1)}>下一步</Button>
        </Space>
      )}>
        {body()}
      </Card>
      {creating && <ActivityModal target="new" onClose={() => setCreating(false)} onSaved={(id) => { setCreating(false); if (id) setAid(id); else void refresh(); }} />}
    </Space>
  );
}
