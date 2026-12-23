// M3 轮次/抽奖命令封装（对应 crates/ipc/src/round_cmds.rs）。种子永远不会出现在这些 DTO 里（红线 F1）。
import { call } from './client';
import { getToken } from './session';

const t = () => getToken() ?? '';
const c = <T>(cmd: string, args: Record<string, unknown> = {}) => call<T>(cmd, { token: t(), ...args });

export const ROUND = { DRAFT: 0, FROZEN: 1, DRAWING: 2, PENDING: 3, FINISHED: 4, VOIDED: 5 } as const;
export const POLICY_LABEL = ['轮内唯一', '活动内唯一', '允许重复'];

export interface Round {
  id: number;
  activityId: number;
  apId: number;
  name: string;
  kind: number;
  parentRoundId: number | null;
  status: number;
  statusLabel: string;
  repeatPolicy: number;
  batchSize: number;
  drawnCount: number;
  poolTotal: number | null;
  memberHash: string | null;
  seedHash: string | null;
  algoVer: string;
  prizeName: string;
  prizeLevel: number;
  totalQty: number;
  remainingQty: number;
  createdAt: number;
  voidReason: string | null;
}
export interface RoundInput {
  id?: number;
  activityId: number;
  apId: number;
  name: string;
  repeatPolicy: number;
  batchSize: number;
}
export interface Winner {
  id: number;
  seq: number;
  participantId: number;
  staffNo: string;
  name: string;
  department: string;
  prizeName: string;
  claimCode: string;
  claimStatus: number;
  isFixed: boolean;
  drawTime: number;
}
export interface DrawOutcome {
  roundId: number;
  winners: Winner[];
  drawnCount: number;
  remainingQty: number;
  quotaFull: boolean;
}
export interface DisplayState {
  activityId: number;
  activityName: string;
  drawMode: number;
  style: Record<string, unknown>;
  round: Round | null;
  winners: Winner[];
}
export interface VerifyReport {
  roundId: number;
  status: number;
  seedHash: string | null;
  memberHash: string | null;
  revealed: boolean;
  seedHex: string | null;
  seedHashOk: boolean | null;
  memberHashOk: boolean;
  draws: { drawIndex: number; ok: boolean; note: string }[];
  ok: boolean;
}

export const roundList = (activityId: number) => c<Round[]>('round_list', { activityId });
export const roundUpsert = (req: RoundInput) => c<number>('round_upsert', { req });
export const roundDelete = (id: number) => c<null>('round_delete', { id });
export const roundFreeze = (id: number) => c<{ poolTotal: number; memberHash: string; seedHash: string }>('round_freeze', { id });
export const roundUnfreeze = (id: number) => c<null>('round_unfreeze', { id });
export const roundStart = (id: number) => c<null>('round_start', { id });
export const roundDraw = (id: number) => c<DrawOutcome>('round_draw', { id });
export const roundFinish = (id: number) => c<null>('round_finish', { id });
export const roundConfirm = (id: number) => c<null>('round_confirm', { id });
export const roundVoid = (id: number, reason: string) => c<null>('round_void', { id, reason });
export const roundRedraw = (baseRoundId: number, reason: string, batchSize: number) =>
  c<number>('round_redraw', { baseRoundId, reason, batchSize });
export const roundWinners = (id: number) => c<Winner[]>('round_winners', { id });
export const roundUnfinished = () => c<Round[]>('round_unfinished');
export const displayStateGet = (activityId: number) => c<DisplayState>('display_state_get', { activityId });
export const fairnessVerify = (roundId: number) => c<VerifyReport>('fairness_verify', { roundId });
export const windowOpen = (kind: 'display' | 'preview', activityId: number) =>
  c<null>('window_open', { kind, activityId });

export interface DrawEvent {
  id: number;
  roundId: number;
  ts: number;
  actor: string;
  kind: string;
  payload: unknown;
}
export const drawEventList = (roundId: number) => c<DrawEvent[]>('draw_event_list', { roundId });
export const historyActivities = () => c<{ id: number; name: string }[]>('history_activities');
