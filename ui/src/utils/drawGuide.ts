// 开奖引导：根据活动与轮次状态算出“现在该做什么”。纯函数，便于测试。
import type { ActivityDetail } from '../api/prep';
import { ROUND, type Round } from '../api/round';

export type GuideAction =
  | { kind: 'activate' }
  | { kind: 'create'; apId: number; name: string; batchSize: number }
  | { kind: 'freeze' | 'start' | 'draw' | 'finish' | 'confirm' | 'edit'; round: Round }
  | { kind: 'redraw'; round: Round; batchSize: number };

export interface Guide {
  title: string;
  detail: string;
  tone: 'info' | 'warning' | 'success';
  button?: string;
  action?: GuideAction;
}

const info = (title: string, detail: string, button?: string, action?: GuideAction): Guide => ({ tone: 'info', title, detail, button, action });
const warn = (title: string, detail: string): Guide => ({ tone: 'warning', title, detail });

export function drawGuide(activity: ActivityDetail | null, rounds: Round[]): Guide {
  if (!activity) return info('先选择要开奖的活动', '在下方下拉框里选择；还没有活动的话，请到左侧菜单“抽奖配置”按步骤建立。');
  if (activity.status === 3 || activity.status === 4) return warn('这个活动已经结束', '只能查看轮次和复算验证，不能再开奖。');
  if (activity.prizes.length === 0) return warn('还没有给活动绑定奖项', '请到“抽奖配置”第 4 步“奖项名额”绑定奖项并填写数量。');
  if (activity.memberCount === 0) return warn('名单池是空的', '请到“抽奖配置”第 5 步“名单池”把参加抽奖的人员加进来。');
  if (activity.status !== 1) return info('第 1 步：激活活动', '只有“进行中”的活动可以开奖。', '激活活动', { kind: 'activate' });

  // 进行到一半的轮次优先处理
  const by = (s: number) => rounds.find((r) => r.status === s);
  const drawing = by(ROUND.DRAWING);
  if (drawing) {
    return drawing.remainingQty > 0
      ? info(`“${drawing.name}”正在开奖`, `已抽出 ${drawing.drawnCount} 人，还剩 ${drawing.remainingQty} 个名额。想提前结束本轮，可在下方点“收束本轮”。`, `抽取一批（${Math.min(drawing.batchSize, drawing.remainingQty)} 人）`, { kind: 'draw', round: drawing })
      : info(`“${drawing.name}”名额已抽满`, '收束后进入待确认。', '收束本轮', { kind: 'finish', round: drawing });
  }
  const pending = by(ROUND.PENDING);
  if (pending) return info(`“${pending.name}”等待确认`, '核对中奖名单后确认；系统会先自动复算校验。结果有问题请在下方点“作废”并填写理由。', '确认有效', { kind: 'confirm', round: pending });
  const frozen = by(ROUND.FROZEN);
  if (frozen) return info(`“${frozen.name}”名单池已冻结`, `本轮 ${frozen.poolTotal ?? '-'} 人参加。点击后进入全屏，再点“抽取”。`, '开始开奖', { kind: 'start', round: frozen });
  const draft = by(ROUND.DRAFT);
  if (draft) {
    return draft.remainingQty >= draft.batchSize
      ? info(`冻结“${draft.name}”的名单池`, '冻结后本轮参与人员固定下来，并生成公示用的种子哈希。', '冻结名单池', { kind: 'freeze', round: draft })
      : info(`“${draft.name}”每批人数超过剩余名额`, `只剩 ${draft.remainingQty} 个名额，请先修改每批人数（没有名额了就删除本轮）。`, '修改本轮', { kind: 'edit', round: draft });
  }

  const next = activity.prizes.find((p) => p.remainingQty > 0);
  if (next) {
    const n = rounds.filter((r) => r.apId === next.apId && r.status !== ROUND.VOIDED).length + 1;
    return info(`新建一个轮次：抽${next.prizeName}`, `该奖项还剩 ${next.remainingQty} 个名额。轮次名称和每批人数可以在弹窗里修改。`, '新建轮次', { kind: 'create', apId: next.apId, name: `${next.prizeName}第${n}轮`, batchSize: Math.min(next.remainingQty, 10) });
  }
  for (const p of activity.prizes) {
    const slots = p.redrawQty ?? 0;
    const base = slots > 0 ? rounds.find((r) => r.apId === p.apId && r.status === ROUND.FINISHED) : undefined;
    if (base) return info(`${p.prizeName}有 ${slots} 个弃奖名额`, '补抽会新建一个轮次，需要填写理由。', '补抽', { kind: 'redraw', round: base, batchSize: Math.min(slots, 100) });
  }
  return { tone: 'success', title: '所有名额都已抽完', detail: '下一步：到“中奖核验”核销领奖、导出台账；到“抽奖回看”导出公平性报告。' };
}
