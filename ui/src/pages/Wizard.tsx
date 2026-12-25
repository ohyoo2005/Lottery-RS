import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Select, Space, Spin, Steps, Typography, message } from 'antd';
import { activityGet, activityPage, participantPage, prizePage, type Activity, type ActivityDetail } from '../api/prep';
import { can } from '../api/session';
import { showError } from '../utils/useAsync';
import MediaSettings from '../components/MediaSettings';
import { ActivityModal, PoolTab, PrizesTab, RulesTab } from './Activities';
import Lottery from './Lottery';
import Participants from './Participants';
import Prizes from './Prizes';
import StyleTab from './StyleTab';

const STEPS = ['导入名单', '建立奖项', '创建活动', '奖项名额', '名单池', '中奖规则（可选）', '大屏与声音（可选）', '开始抽奖'];

/** 前五步必须完成才能往后走；其余步骤有默认设置，可以直接跳过。 */
const REQUIRED = [
  '请先新增或导入至少一名人员。',
  '请先建立至少一个已启用的奖项。',
  '请先选择一个活动，或新建一个。',
  '请先把奖项绑定到活动，并让每个奖项的名额都大于 0。',
  '请先把参加抽奖的人员加入名单池。',
];

interface Facts { people: number | null; prizes: number | null; detail: ActivityDetail | null }

/** 各必填步骤是否完成；没有权限查看的项（null）不拦人，由后面的步骤兜底。 */
function requiredDone(f: Facts, aid?: number): boolean[] {
  const bound = f.detail?.prizes ?? [];
  return [
    f.people === null || f.people > 0,
    f.prizes === null || f.prizes > 0,
    !!aid,
    bound.length > 0 && bound.every((p) => p.totalQty > 0),
    (f.detail?.memberCount ?? 0) > 0,
  ];
}

/** 抽奖配置向导：把一场抽奖需要的全部配置按顺序放在一页里完成。 */
export default function Wizard() {
  const [step, setStep] = useState(0);
  const [acts, setActs] = useState<Activity[]>([]);
  const [aid, setAid] = useState<number>();
  const [facts, setFacts] = useState<Facts>({ people: 0, prizes: 0, detail: null });
  const [creating, setCreating] = useState(false);
  const detail = facts.detail;

  const refresh = useCallback(async (): Promise<Facts | null> => {
    try {
      const [p, z, a] = await Promise.all([
        can('participant:manage') ? participantPage({}, 1, 1) : null,
        can('prize:manage') ? prizePage(undefined, true, 1, 1) : null,
        activityPage(undefined, undefined, 1, 100),
      ]);
      // 已结束/归档的活动不能再配置
      setActs(a.items.filter((x) => x.status <= 2));
      const next = { people: p ? p.total : null, prizes: z ? z.total : null, detail: aid ? await activityGet(aid) : null };
      setFacts(next);
      return next;
    } catch (e) {
      showError(e);
      return null;
    }
  }, [aid]);
  useEffect(() => { void refresh(); }, [refresh, step]);

  // 前面步骤里的增删改不会通知向导，所以跳转前重新读一次再判断
  const go = async (target: number) => {
    if (target <= step) return setStep(target);
    const fresh = await refresh();
    if (!fresh) return;
    const missing = requiredDone(fresh, aid).findIndex((ok) => !ok);
    if (missing >= 0 && missing < target) {
      void message.warning(REQUIRED[missing]);
      return setStep(missing);
    }
    setStep(target);
  };

  const editable = detail ? detail.status <= 2 : false;
  const done = [...requiredDone(facts, aid), false, false, detail?.status === 1];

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
          <Lottery key={detail.id} activityId={detail.id} />
        </Space>
      );
    }
  };

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Steps labelPlacement="vertical" size="small" current={step} onChange={(v) => void go(v)}
        items={STEPS.map((title, i) => ({ title, status: i === step ? 'process' : done[i] ? 'finish' : 'wait' }))} />
      <Card title={`第 ${step + 1} 步：${STEPS[step]}`} extra={(
        <Space>
          <Button disabled={step === 0} onClick={() => setStep(step - 1)}>上一步</Button>
          <Button type="primary" disabled={step === STEPS.length - 1} onClick={() => void go(step + 1)}>下一步</Button>
        </Space>
      )}>
        {body()}
      </Card>
      {creating && <ActivityModal target="new" onClose={() => setCreating(false)} onSaved={(id) => { setCreating(false); if (id) setAid(id); else void refresh(); }} />}
    </Space>
  );
}
