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

export function drawGuide(activity: ActivityDetail | null, rounds: Round[], gameOpen = false): Guide {
  if (!activity) return info('先选择要开奖的活动', '在下方下拉框里选择；还没有活动的话，请到左侧菜单“抽奖配置”按步骤建立。');
  if (activity.status === 3 || activity.status === 4) return warn('这个活动已经结束', '只能查看轮次和复算验证，不能再开奖。');
  if (activity.prizes.length === 0) return warn('还没有给活动绑定奖项', '请到“抽奖配置”第 4 步“奖项名额”绑定奖项并填写数量。');
  if (activity.memberCount === 0) return warn('名单池是空的', '请到“抽奖配置”第 5 步“名单池”把参加抽奖的人员加进来。');
  if (activity.status === 2) return info('活动已暂停', '恢复后可以继续开奖。', '恢复活动', { kind: 'activate' });
  if (activity.status !== 1) return info('第 1 步：激活活动', '只有“进行中”的活动可以开奖。', '激活活动', { kind: 'activate' });

  if (gameOpen) return info('“抽奖品”进行中', '在下方选择上场的人，点“让他抽奖”；全部抽完或要停止时点“结束本场”。');
  // 进行到一半的轮次优先处理
  const by = (s: number) => rounds.find((r) => r.status === s);
  const drawing = by(ROUND.DRAWING);
  if (drawing) {
    return drawing.remainingQty > 0
      ? info(`“${drawing.name}”正在开奖`, `已抽出 ${drawing.drawnCount} 人，还剩 ${drawing.remainingQty} 个名额。想提前结束本轮，可在下方点“收束本轮”。`, `抽取一批（${Math.min(drawing.batchSize, drawing.remainingQty)} 人）`, { kind: 'draw', round: drawing })
      : info(`“${drawing.name}”名额已抽满`, '公布完毕后结果生效（系统先自动复算校验）。要作废请在下方先点“收束本轮”。', '公布完毕', { kind: 'finish', round: drawing });
  }
  const pending = by(ROUND.PENDING);
  if (pending) return info(`“${pending.name}”等待确认`, '核对中奖名单后确认；系统会先自动复算校验。结果有问题请在下方点“作废”并填写理由。', '确认结果', { kind: 'confirm', round: pending });
  const frozen = by(ROUND.FROZEN);
  if (frozen) return info(`“${frozen.name}”名单池已冻结`, `本轮 ${frozen.poolTotal ?? '-'} 人参加。点击后进入全屏，再点“抽取”。`, '开始开奖', { kind: 'start', round: frozen });
  const draft = by(ROUND.DRAFT);
  if (draft) {
    return draft.remainingQty >= draft.batchSize
      ? info(`开始“${draft.name}”`, '点击后固定参与名单、公示公平码并投屏，然后即可抽取。', '开始本轮', { kind: 'freeze', round: draft })
      : info(`“${draft.name}”每批人数超过剩余名额`, `只剩 ${draft.remainingQty} 个名额，请先修改每批人数（没有名额了就删除本轮）。`, '修改本轮', { kind: 'edit', round: draft });
  }

  // 一个奖项只建一个轮次（含抽奖品场次）；剩余或弃奖名额走补抽
  const used = new Set(rounds.filter((r) => r.status !== ROUND.VOIDED).map((r) => r.apId));
  const next = activity.prizes.find((p) => p.remainingQty > 0 && !used.has(p.apId));
  if (next) {
    return info(`新建一个轮次：抽${next.prizeName}`, `该奖项还剩 ${next.remainingQty} 个名额。轮次名称和每批人数可以在弹窗里修改。`, '新建轮次', { kind: 'create', apId: next.apId, name: `${next.prizeName}抽奖`, batchSize: Math.min(next.remainingQty, 10) });
  }
  for (const p of activity.prizes) {
    const slots = p.remainingQty + (p.redrawQty ?? 0);
    const base = slots > 0 ? rounds.find((r) => r.apId === p.apId && r.status === ROUND.FINISHED) : undefined;
    if (base) return info(`${p.prizeName}还有 ${slots} 个名额`, '弃奖或提前结束留下的名额用“补抽”完成，需要填写理由。', '补抽', { kind: 'redraw', round: base, batchSize: Math.min(slots, 100) });
  }
  return { tone: 'success', title: '所有名额都已抽完', detail: '下一步：到“中奖核验”核销领奖、导出台账；到“收尾归档”导出公平性报告、备份并归档。' };
}
