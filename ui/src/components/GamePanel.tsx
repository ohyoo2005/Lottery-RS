import { useEffect, useRef, useState } from 'react';
import { Button, Checkbox, Form, Input, InputNumber, Modal, Select, Space, Switch, Table, Typography, message } from 'antd';
import * as rd from '../api/round';
import { act, showError } from '../utils/useAsync';
import { cleanMultiline, cleanText } from '../utils/validators';
import { clientPager } from '../utils/pagination';

/** 进行中场次的操作区：选人 → 让他抽奖。也用于本屏全屏放映时的悬浮条。 */
export function GameControls({ game, spinMs, onChanged, inline = false }: { game: rd.Game; spinMs: number; onChanged: () => Promise<void> | void; inline?: boolean }) {
  const [options, setOptions] = useState<rd.Candidate[]>([]);
  const [pid, setPid] = useState<number>();
  const [busy, setBusy] = useState(false);
  const latest = useRef('');
  const timer = useRef<number>();
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const search = (keyword: string) => {
    latest.current = keyword;
    rd.gameCandidates(game.id, cleanText(keyword))
      .then((c) => { if (latest.current === keyword) setOptions(c ?? []); })
      .catch(showError);
  };
  const draw = async () => {
    if (pid === undefined) return;
    setBusy(true);
    try {
      await rd.gameTurn(game.id, pid);
      setPid(undefined);
      setOptions([]);
      await onChanged();
      // 大屏表演完再允许下一位
      timer.current = window.setTimeout(() => setBusy(false), spinMs);
    } catch (e) {
      showError(e);
      setBusy(false);
      await onChanged();
    }
  };

  return (
    <Space wrap>
      <Select showSearch style={{ width: 280 }} placeholder="输入工号或姓名，选择上场的人" aria-label="上场的人" value={pid} filterOption={false}
        notFoundContent="没有可抽的人（已抽过或已中奖的不再出现）" getPopupContainer={inline ? (n) => n.parentElement as HTMLElement : undefined} placement={inline ? 'topLeft' : undefined}
        onSearch={search} onFocus={() => search('')} onChange={setPid}
        options={options.map((c) => ({ value: c.id, label: `${c.name}（${c.staffNo}${c.department ? ` · ${c.department}` : ''}）` }))} />
      <Button type="primary" disabled={busy || pid === undefined || game.ticketsLeft <= 0} onClick={() => void draw()}>让他抽奖</Button>
    </Space>
  );
}

interface PanelProps {
  game: rd.Game;
  spinMs: number;
  canDraw: boolean;
  onChanged: () => Promise<void> | void;
}

export function GamePanel({ game, spinMs, canDraw, onChanged }: PanelProps) {
  const close = () => Modal.confirm({
    title: '结束本场？',
    content: game.ticketsLeft > 0 ? `还有 ${game.ticketsLeft} 张签没抽。结束后结果生效，剩下的名额可用“补抽”完成。` : '签已全部抽完。结束后结果生效，可以领奖。',
    okText: '结束本场', cancelText: '继续抽',
    onOk: async () => { await act(() => rd.gameClose(game.id), '本场已结束，结果已生效。', async () => { await onChanged(); }); },
  });
  const voidGame = () => {
    let reason = '';
    Modal.confirm({
      title: '作废本场（已抽出的结果全部作废）',
      content: <Input.TextArea rows={3} maxLength={200} placeholder="请填写理由（必填，200 字以内）" onChange={(e) => (reason = cleanMultiline(e.target.value))} />,
      okText: '作废本场', cancelText: '取消', okButtonProps: { danger: true },
      onOk: async () => {
        if (!reason.trim()) {
          message.error('请填写理由后再确定。');
          return Promise.reject(new Error('empty'));
        }
        await act(() => rd.gameVoid(game.id, reason), '本场已作废。', async () => { await onChanged(); });
      },
    });
  };

  return (
    <div data-testid="game-panel">
      <Typography.Title level={5}>抽奖品：{game.name}</Typography.Title>
      <Typography.Paragraph type="secondary">
        剩余签：{game.items.map((i) => `${i.prizeName} ${i.left}`).join('、')}{game.blankCount > 0 ? `、空签 ${game.blankLeft}` : ''}（共 {game.ticketsLeft} 张）；已抽 {game.turns.length} 人。
      </Typography.Paragraph>
      {canDraw && (
        <Space wrap>
          <GameControls game={game} spinMs={spinMs} onChanged={onChanged} />
          <Button onClick={close}>结束本场</Button>
          <Button danger onClick={voidGame}>作废本场</Button>
        </Space>
      )}
      <Table<rd.GameTurn> size="small" rowKey="seq" style={{ marginTop: 12 }} pagination={clientPager('人次')} dataSource={[...game.turns].reverse()}
        columns={[
          { title: '序号', dataIndex: 'seq', width: 70 },
          { title: '姓名', dataIndex: 'name' },
          { title: '工号', dataIndex: 'staffNo' },
          { title: '结果', dataIndex: 'prizeName', render: (v: string | null) => v ?? '谢谢参与' },
        ]} />
    </div>
  );
}

/** 开场弹窗：先把规则讲清楚，再生成签。 */
export function GameOpenModal({ open, activityId, prizes, onClose, onOpened }: {
  open: boolean;
  activityId: number;
  prizes: { apId: number; prizeName: string; remainingQty: number }[];
  onClose: () => void;
  onOpened: () => Promise<void>;
}) {
  const [name, setName] = useState('幸运抽奖');
  const [aps, setAps] = useState<number[]>([]);
  const [blank, setBlank] = useState(0);
  const [allow, setAllow] = useState(false);
  useEffect(() => {
    if (open) { setName('幸运抽奖'); setAps(prizes.map((p) => p.apId)); setBlank(0); setAllow(false); }
    // 仅在打开时按当时可选奖项初始化
  }, [open]);
  const tickets = prizes.filter((p) => aps.includes(p.apId)).reduce((a, p) => a + p.remainingQty, 0);
  const total = tickets + blank;

  return (
    <Modal open={open} title="开始“抽奖品”" okText="开始本场" cancelText="取消" destroyOnClose onCancel={onClose}
      okButtonProps={{ disabled: aps.length === 0 || !name.trim() }}
      onOk={() => act(() => rd.gameOpen({ activityId, name, apIds: aps, blankCount: blank, allowWinners: allow }), '本场已开始。', onOpened)}>
      <Form layout="vertical">
        <Form.Item label="场次名称"><Input maxLength={30} value={name} onChange={(e) => setName(cleanText(e.target.value))} /></Form.Item>
        <Form.Item label="放入哪些奖项（已建过轮次的不在这里）">
          <Checkbox.Group value={aps} onChange={(v) => setAps(v as number[])} options={prizes.map((p) => ({ value: p.apId, label: `${p.prizeName}（${p.remainingQty} 个）` }))} />
        </Form.Item>
        <Form.Item label="空签数量（谢谢参与）" extra="例如 50 人上场、10 个奖品，填 40；填 0 则人人有奖（直到抽完）。">
          <InputNumber aria-label="空签数量" min={0} max={5000} precision={0} value={blank} onChange={(v) => setBlank(v ?? 0)} />
        </Form.Item>
        <Form.Item label="已经中过奖的人也可以参加"><Switch aria-label="已经中过奖的人也可以参加" checked={allow} onChange={setAllow} /></Form.Item>
      </Form>
      <Typography.Paragraph type="secondary">
        共 {total} 张签，其中有奖 {tickets} 张{total > 0 ? `（开场时中奖率 ${Math.round((tickets / total) * 100)}%）` : ''}。每人抽一次，抽走的签不放回；本玩法不支持指定中奖人。请在开始前向现场说明规则。
      </Typography.Paragraph>
    </Modal>
  );
}
