import { useCallback, useEffect, useState } from 'react';
import { emit, listen } from '@tauri-apps/api/event';
import { Alert, Button, Descriptions, Form, Input, InputNumber, Modal, Popconfirm, Select, Space, Switch, Table, Tag, Tooltip, Typography, message } from 'antd';
import { activityGet, activityPage, activitySetStatus, type Activity, type ActivityDetail } from '../api/prep';
import { drawGuide, type GuideAction } from '../utils/drawGuide';
import * as rd from '../api/round';
import { ROUND, POLICY_LABEL, type DisplayState, type Round, type Winner } from '../api/round';
import { can } from '../api/session';
import Stage, { MODE_LABEL } from '../display/Stage';
import { act, showError } from '../utils/useAsync';
import LiveStage from '../components/LiveStage';
import { displayPresent, stageAssetsGet, stageViewSet, type StageAssets } from '../api/shell';
import { clientPager } from '../utils/pagination';
import { cleanMultiline, cleanText } from '../utils/validators';

// 预览是否收起：只记在内存里，切换页面后保持
let previewHiddenMemo = false;

/** 抽奖控制台：轮次四步（准备→开始→抽取→确认）+ 预览 + 复算验证。预览与大屏共用 Stage（红线 U3）。 */
export default function Lottery({ activityId }: { activityId?: number } = {}) {
  const [acts, setActs] = useState<Activity[]>([]);
  const [aid, setAid] = useState<number | undefined>(activityId);
  const [live, setLive] = useState(false);
  const [assets, setAssets] = useState<StageAssets | null>(null);
  const [detail, setDetail] = useState<ActivityDetail | null>(null);
  const [rounds, setRounds] = useState<Round[]>([]);
  const [state, setState] = useState<DisplayState | null>(null);
  const [reveal, setReveal] = useState<Winner[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState<Partial<rd.RoundInput> | null>(null);
  const [report, setReport] = useState<rd.VerifyReport | null>(null);
  const [unfinished, setUnfinished] = useState<Round[]>([]);
  const [wizard, setWizard] = useState(false);
  const canDraw = can('lottery:draw');
  const [previewHidden, setPreviewHidden] = useState(previewHiddenMemo);
  const showRoundInfo = assets?.showRoundInfo ?? true;
  const showRemaining = assets?.showRemaining ?? true;
  const setView = (info: boolean, remaining: boolean) => act(() => stageViewSet(info, remaining), undefined, async () => {
    setAssets(await stageAssetsGet());
  });
  const spinMs = Math.max(1, assets?.spinSecs ?? 4) * 1000;

  useEffect(() => {
    activityPage(1, undefined, 1, 100).then((p) => {
      setActs(p.items);
      // 只有一个进行中的活动时直接选中，少点一步
      if (p.items.length === 1) setAid((cur) => cur ?? p.items[0]?.id);
    }).catch(showError);
    stageAssetsGet().then(setAssets).catch(() => void message.warning('大屏背景和声音素材没有加载成功，本次使用默认样式；重新进入本页可再试。'));
    rd.roundUnfinished().then((u) => { setUnfinished(u); setWizard(u.length > 0); })
      .catch(() => void message.warning('没能检查是否有中断的轮次，请重新进入本页再看一次。'));
  }, []);

  const reload = useCallback(async () => {
    if (!aid) return;
    try {
      const [rs, st, d] = await Promise.all([rd.roundList(aid), rd.displayStateGet(aid), activityGet(aid)]);
      setRounds(rs);
      setState(st);
      setDetail(d);
      void emit('display://cfg', st); // 推送给大屏窗口
    } catch (e) {
      showError(e);
    }
  }, [aid]);

  useEffect(() => {
    void reload();
  }, [reload]);

  // 预览收起且不在现场模式时没有舞台来结束表演，按同样时长解除“抽取中”状态
  useEffect(() => {
    if (!reveal || live || !previewHidden) return;
    const t = window.setTimeout(() => setReveal(null), spinMs);
    return () => window.clearTimeout(t);
  }, [reveal, live, previewHidden, spinMs]);

  // 大屏窗口就绪后补发一次当前数据
  useEffect(() => {
    const off = listen('display://ready', () => state && void emit('display://cfg', state));
    return () => void off.then((f) => f());
  }, [state]);

  const run = async (fn: () => Promise<unknown>, ok?: string) => {
    setBusy(true);
    await act(fn, ok, reload);
    setBusy(false);
  };

  // 开始开奖后立即进入无标题栏全屏：有大屏窗口就让大屏全屏，否则主窗口进入现场模式
  const start = async (r: Round) => {
    setBusy(true);
    const ok = await act(() => rd.roundStart(r.id), undefined, reload);
    setBusy(false);
    if (!ok) return;
    const presented = await displayPresent().catch(() => false);
    if (presented) message.success('大屏已切换为全屏，可以开始抽取。');
    else setLive(true);
  };

  const doDraw = async (r: Round) => {
    setBusy(true);
    try {
      const out = await rd.roundDraw(r.id);
      setReveal(out.winners); // 事务已提交，表演开始（红线 F2）
      // 画面上已经显示剩余名额时不再弹提示，免得投屏时打扰观众
      if (out.quotaFull && !(showRoundInfo && showRemaining)) message.info('名额已抽满，可以“收束本轮”。');
    } catch (e) {
      showError(e);
    } finally {
      setBusy(false);
      await reload();
    }
  };

  const openWin = async (kind: 'display') => {
    if (!aid) return;
    try {
      await rd.windowOpen(kind, aid);
      setTimeout(() => state && void emit('display://cfg', state), 800);
    } catch (e) {
      showError(e);
      message.info('没能打开投屏窗口：请改用“本屏全屏放映”。');
    }
  };

  const reasonPrompt = (title: string, onOk: (reason: string) => Promise<unknown>) => {
    let reason = '';
    Modal.confirm({
      title,
      content: <Input.TextArea rows={3} maxLength={200} placeholder="请填写理由（必填，200 字以内）" onChange={(e) => (reason = cleanMultiline(e.target.value))} />,
      okText: '确定',
      cancelText: '取消',
      onOk: async () => {
        if (!reason.trim()) {
          message.error('请填写理由后再确定。');
          return Promise.reject(new Error('empty'));
        }
        await run(() => onOk(reason), '已完成。');
      },
    });
  };

  // 切换活动的瞬间旧数据还没刷新，避免按上一个活动给提示
  const current = detail && detail.id === aid ? detail : null;
  const prizes = current?.prizes ?? [];
  const guide = drawGuide(current, rounds);
  const guideAllowed = (a: GuideAction) => (a.kind === 'activate' ? can('activity:draw') : canDraw);

  const follow = (a: GuideAction) => {
    switch (a.kind) {
      case 'activate': return void run(() => activitySetStatus(aid as number, 'activate'), '活动已激活。');
      case 'create': return setEditing({ activityId: aid, apId: a.apId, name: a.name, repeatPolicy: 1, batchSize: a.batchSize });
      case 'edit': return setEditing(a.round);
      case 'freeze': return void run(() => rd.roundFreeze(a.round.id), '名单池已冻结。');
      case 'start': return void start(a.round);
      case 'draw': return void doDraw(a.round);
      case 'finish': return void run(() => rd.roundFinish(a.round.id), '本轮已收束。');
      case 'confirm': return void run(() => rd.roundConfirm(a.round.id), '复算校验通过，结果已生效。');
      case 'redraw': return reasonPrompt('补抽（空出名额时使用）', (x) => rd.roundRedraw(a.round.id, x, a.batchSize));
    }
  };

  // 整场互验：逐轮复算本活动所有已抽取的轮次
  const verifyAll = async () => {
    const list = rounds.filter((r) => r.status === ROUND.PENDING || r.status === ROUND.FINISHED);
    if (list.length === 0) return void message.info('还没有抽出结果的轮次，无需校验。');
    setBusy(true);
    try {
      const bad: string[] = [];
      for (const r of list) if (!(await rd.fairnessVerify(r.id)).ok) bad.push(r.name);
      if (bad.length === 0) Modal.success({ title: '整场复算校验通过', content: `${list.length} 个轮次按种子复算的结果与记录完全一致。` });
      else Modal.error({ title: '整场复算校验未通过', content: `以下轮次不一致：${bad.join('、')}。请不要删除或重置数据，到“运维与备份”导出诊断包并联系审计人员。` });
    } catch (e) {
      showError(e);
    } finally {
      setBusy(false);
    }
  };

  const actions = (r: Round) => {
    if (!canDraw) return <Typography.Text type="secondary">无抽奖权限</Typography.Text>;
    const b = (label: string, fn: () => Promise<unknown>, type: 'primary' | 'default' = 'default') => (
      <Button size="small" type={type} disabled={busy} onClick={() => void run(fn)}>{label}</Button>
    );
    switch (r.status) {
      case ROUND.DRAFT:
        return (
          <Space>
            <Button size="small" onClick={() => setEditing(r)}>编辑</Button>
            {b('冻结名单池', () => rd.roundFreeze(r.id), 'primary')}
            <Popconfirm title="删除此轮次？" onConfirm={() => void run(() => rd.roundDelete(r.id))}><Button size="small" danger>删除</Button></Popconfirm>
          </Space>
        );
      case ROUND.FROZEN:
        return <Space><Button size="small" type="primary" disabled={busy} onClick={() => void start(r)}>开始开奖</Button>{b('解冻', () => rd.roundUnfreeze(r.id))}</Space>;
      case ROUND.DRAWING:
        return (
          <Space>
            <Button size="small" type="primary" disabled={busy || r.remainingQty <= 0 || phaseSpinning(reveal)} onClick={() => void doDraw(r)}>抽取一批（{Math.min(r.batchSize, r.remainingQty)} 人）</Button>
            {b('收束本轮', () => rd.roundFinish(r.id))}
          </Space>
        );
      case ROUND.PENDING:
        return (
          <Space>
            {b('确认有效', () => rd.roundConfirm(r.id), 'primary')}
            <Button size="small" danger disabled={busy} onClick={() => reasonPrompt('作废本轮结果', (x) => rd.roundVoid(r.id, x))}>作废</Button>
          </Space>
        );
      case ROUND.FINISHED:
        return <Button size="small" disabled={busy} onClick={() => reasonPrompt('补抽（空出名额时使用）', (x) => rd.roundRedraw(r.id, x, r.batchSize))}>补抽</Button>;
      default:
        return null;
    }
  };

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      {unfinished.length > 0 && (
        <Alert type="warning" showIcon message={`有 ${unfinished.length} 个轮次停在“开奖中”`} description="可能是上次异常退出，请逐个核对后处理。"
          action={<Button size="small" onClick={() => setWizard(true)}>打开恢复向导</Button>} />
      )}
      <Modal open={wizard && unfinished.length > 0} title="异常中断恢复向导" footer={<Button onClick={() => setWizard(false)}>稍后处理</Button>} onCancel={() => setWizard(false)} width={640}>
        <Typography.Paragraph>以下轮次在上次关闭时仍处于“开奖中”。系统不会自动处理：请先到“中奖核验”页核对已抽出的名单，再逐轮选择——</Typography.Paragraph>
        <Typography.Paragraph type="secondary">「收束本轮」：保留已抽出的结果，进入待确认；「继续抽取」：关闭向导，在下方轮次列表里继续抽。</Typography.Paragraph>
        <Table size="small" rowKey="id" pagination={clientPager('个轮次')} dataSource={unfinished}
          columns={[
            { title: '轮次', dataIndex: 'name' },
            { title: '已抽 / 本批', render: (_: unknown, r: Round) => `${r.drawnCount} / ${r.batchSize}` },
            { title: '操作', render: (_: unknown, r: Round) => canDraw ? (
              <Space>
                <Popconfirm title="确认收束本轮？" description="将按已抽出的结果收束，之后可确认有效或作废。" okText="收束" cancelText="取消"
                  onConfirm={() => act(() => rd.roundFinish(r.id), '已收束。', async () => { setUnfinished(await rd.roundUnfinished()); await reload(); })}><a>收束本轮</a></Popconfirm>
                <a onClick={() => { setAid(r.activityId); setWizard(false); }}>继续抽取</a>
              </Space>) : '无权限' },
          ]} />
      </Modal>
      <Alert
        data-testid="draw-guide"
        type={guide.tone}
        showIcon
        message={<b>{guide.title}</b>}
        description={guide.detail}
        action={guide.action && guide.button && (guideAllowed(guide.action)
          ? <Button type="primary" size="large" disabled={busy || (guide.action.kind === 'draw' && phaseSpinning(reveal))} onClick={() => follow(guide.action as GuideAction)}>{guide.button}</Button>
          : <Typography.Text type="secondary">当前账号没有此操作权限</Typography.Text>)}
      />
      <Space wrap>
        <Select style={{ width: 280 }} placeholder="选择活动" value={aid} onChange={setAid} options={acts.map((a) => ({ value: a.id, label: `${a.name}（${a.status === 1 ? '进行中' : '未激活/已结束'}）` }))} />
        <Tooltip title="接了投影仪或第二块屏幕（扩展模式）时用：单独开一个大屏窗口拖过去，本屏继续操作。">
          <Button disabled={!aid} onClick={() => void openWin('display')}>投屏到第二屏幕</Button>
        </Tooltip>
        <Tooltip title="只有一块屏幕或屏幕复制时用：本窗口全屏放映，空格抽取，Esc 退出，按钮自动隐藏。">
          <Button disabled={!aid || !state} onClick={() => setLive(true)}>本屏全屏放映</Button>
        </Tooltip>
        {canDraw && <Button type="primary" disabled={!aid || prizes.length === 0} onClick={() => setEditing({ activityId: aid, apId: prizes[0]?.apId, name: '', repeatPolicy: 1, batchSize: 1 })}>新建轮次</Button>}
        <Button disabled={!aid || busy} onClick={() => void verifyAll()}>整场复算校验</Button>
      </Space>
      <Space wrap size={16}>
        <Button size="small" onClick={() => { previewHiddenMemo = !previewHidden; setPreviewHidden(!previewHidden); }}>{previewHidden ? '显示预览' : '隐藏预览'}</Button>
        {canDraw && (
          <>
            <Space size={6}><Switch size="small" aria-label="大屏显示轮次信息" checked={showRoundInfo} onChange={(v) => void setView(v, showRemaining)} />大屏显示轮次信息</Space>
            <Space size={6}><Switch size="small" aria-label="大屏显示已抽与剩余名额" checked={showRoundInfo && showRemaining} disabled={!showRoundInfo} onChange={(v) => void setView(showRoundInfo, v)} />显示已抽 / 剩余名额</Space>
          </>
        )}
      </Space>
      {live && state && (
        <LiveStage state={state} reveal={reveal} spinMs={spinMs} assets={assets} busy={busy}
          round={canDraw ? rounds.find((r) => r.status === ROUND.DRAWING) : undefined}
          onDraw={(r) => void doDraw(r)}
          onFinish={(r) => void run(() => rd.roundFinish(r.id), '本轮已收束，请退出现场模式后确认结果。')}
          onDone={() => setReveal(null)} onExit={() => setLive(false)} />
      )}
      {state && !previewHidden && (
        <div>
          <Typography.Text type="secondary">预览（与大屏同一组件，抽奖模式：{MODE_LABEL[state.drawMode] ?? '-'}）</Typography.Text>
          <div style={{ maxWidth: 640 }}>
            {!live && <Stage state={state} reveal={reveal} spinMs={spinMs} assets={assets} onDone={() => setReveal(null)} />}
          </div>
        </div>
      )}
      <Table<Round>
        rowKey="id"
        size="small"
        pagination={clientPager('个轮次')}
        dataSource={rounds}
        columns={[
          { title: '轮次', dataIndex: 'name', render: (v: string, r) => <>{v}{r.kind === 1 && <Tag color="orange" style={{ marginLeft: 6 }}>补抽</Tag>}</> },
          { title: '奖项', dataIndex: 'prizeName' },
          { title: '状态', dataIndex: 'statusLabel', render: (v: string) => <Tag>{v}</Tag> },
          { title: '每批', dataIndex: 'batchSize', width: 60 },
          { title: '已抽/剩余名额', render: (_: unknown, r) => `${r.drawnCount} / ${r.remainingQty}` },
          { title: '重复策略', dataIndex: 'repeatPolicy', render: (v: number) => POLICY_LABEL[v] },
          { title: '池人数', dataIndex: 'poolTotal', render: (v: number | null) => v ?? '-' },
          { title: '操作', render: (_: unknown, r) => <Space>{actions(r)}{r.status >= ROUND.PENDING && r.status !== ROUND.VOIDED && <Button size="small" onClick={() => void rd.fairnessVerify(r.id).then(setReport).catch(showError)}>复算验证</Button>}</Space> },
        ]}
        expandable={{
          rowExpandable: (r) => !!r.seedHash,
          expandedRowRender: (r) => (
            <Descriptions size="small" column={1}>
              <Descriptions.Item label="seed_hash（开奖前公示）">{r.seedHash}</Descriptions.Item>
              <Descriptions.Item label="member_hash（名单池指纹）">{r.memberHash}</Descriptions.Item>
              <Descriptions.Item label="算法">{r.algoVer}</Descriptions.Item>
              {r.voidReason && <Descriptions.Item label="作废理由">{r.voidReason}</Descriptions.Item>}
            </Descriptions>
          ),
        }}
      />
      <Modal open={!!editing} title={editing?.id ? '编辑轮次' : '新建轮次'} onCancel={() => setEditing(null)} destroyOnClose
        onOk={() => editing && void act(() => rd.roundUpsert({ ...(editing as rd.RoundInput), activityId: aid ?? 0 }), '已保存。', async () => { setEditing(null); await reload(); })}>
        <Form layout="vertical">
          <Form.Item label="轮次名称"><Input maxLength={60} value={editing?.name} onChange={(e) => setEditing({ ...editing, name: cleanText(e.target.value) })} /></Form.Item>
          <Form.Item label="奖项"><Select value={editing?.apId} onChange={(v) => setEditing({ ...editing, apId: v })} options={prizes.map((p) => ({ value: p.apId, label: `${p.prizeName}（共 ${p.totalQty} 个）` }))} /></Form.Item>
          <Form.Item label="每批抽取人数（1–100）"><InputNumber min={1} max={100} precision={0} value={editing?.batchSize} onChange={(v) => setEditing({ ...editing, batchSize: v ?? 1 })} /></Form.Item>
          <Form.Item label="重复中奖策略"><Select value={editing?.repeatPolicy} onChange={(v) => setEditing({ ...editing, repeatPolicy: v })} options={POLICY_LABEL.map((l, i) => ({ value: i, label: l }))} /></Form.Item>
        </Form>
      </Modal>
      <Modal open={!!report} title="复算验证" footer={null} onCancel={() => setReport(null)} width={680}>
        {report && (
          <Space direction="vertical" style={{ width: '100%' }}>
            <Alert type={report.ok ? 'success' : 'error'} showIcon message={report.ok ? '验证通过：按种子复算的结果与落库记录完全一致。' : '验证未通过：请保护现场并联系审计人员。'} />
            <Descriptions size="small" column={1} bordered>
              <Descriptions.Item label="seed_hash">{report.seedHash}</Descriptions.Item>
              <Descriptions.Item label="种子（开奖后公开）">{report.seedHex ?? '尚未公开'}</Descriptions.Item>
              <Descriptions.Item label="种子与哈希">{report.seedHashOk === null ? '-' : report.seedHashOk ? '一致' : '不一致'}</Descriptions.Item>
              <Descriptions.Item label="名单池指纹">{report.memberHashOk ? '一致' : '不一致'}</Descriptions.Item>
            </Descriptions>
            <Table size="small" rowKey="drawIndex" pagination={clientPager('次')} dataSource={report.draws}
              columns={[{ title: '第几次抽取', dataIndex: 'drawIndex', render: (v: number) => v + 1 }, { title: '结果', dataIndex: 'ok', render: (v: boolean) => (v ? <Tag color="green">一致</Tag> : <Tag color="red">不一致</Tag>) }, { title: '说明', dataIndex: 'note' }]} />
          </Space>
        )}
      </Modal>
    </Space>
  );
}

function phaseSpinning(reveal: Winner[] | null): boolean {
  return reveal !== null;
}
