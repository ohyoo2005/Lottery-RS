import { useCallback, useEffect, useState } from 'react';
import { Dropdown,
  Alert, Button, DatePicker, Drawer, Form, Input, InputNumber, Modal, Popconfirm, Radio, Select, Space, Table, Tabs, Tag, Typography, message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import dayjs from 'dayjs';
import {
  ACTIVITY_STATUS, activityDelete, activityGet, activityPage, activityPoolAdd, activityPoolCopy, activityPoolPage, activityPoolRemove,
  activityPrizeBind, activityPrizeUnbind, activityPrizeUpdate, activityPrizeSort, activityPoolAddType, dictList, type DictItem, activitySetStatus, activityUpsert, participantPage,
  prizePage, ruleList, ruleRemove, ruleSet,
  type Activity, type ActivityDetail, type ActivityPrize, type Participant, type PoolMember, type Prize, type Rule, type StatusAction,
} from '../api/prep';
import StyleTab from './StyleTab';
import { MODE_LABEL } from '../display/Stage';
import { useRowDrag } from '../components/useRowDrag';
import RegisterModal from '../components/RegisterModal';
import { can } from '../api/session';
import { act, showError, usePagedList } from '../utils/useAsync';
import SearchBox from '../components/SearchBox';
import { clientPager, serverPager } from '../utils/pagination';
import { cleanMultiline, cleanText, required } from '../utils/validators';

const STATUS_COLOR = ['default', 'green', 'orange', 'blue', 'purple'];
const EDITABLE = (s: number) => s <= 2;

export default function Activities() {
  const [keyword, setKeyword] = useState<string>();
  const list = usePagedList(
    (k: string | undefined, p, s) => activityPage(undefined, k, p, s), keyword);
  const { data, loading, setPage, reload } = list;
  const [editing, setEditing] = useState<Activity | 'new' | null>(null);
  const [detail, setDetail] = useState<number | null>(null);

  const status = async (id: number, action: StatusAction, ok: string) => {
    try {
      const r = await activitySetStatus(id, action);
      message.success(ok);
      if (r.poolEmpty) message.warning('提示：本活动的名单池还是空的，请在“名单池”页加入参与人员。');
      await reload();
    } catch (e) { showError(e); }
  };

  const cols: ColumnsType<Activity> = [
    { title: '活动名称', dataIndex: 'name', render: (v: string, r) => <a onClick={() => setDetail(r.id)}>{v}</a> },
    { title: '抽奖模式', dataIndex: 'drawMode', width: 100, render: (m: number) => MODE_LABEL[m] ?? m },
    { title: '奖项数', dataIndex: 'prizeCount', width: 80 },
    { title: '名单池人数', dataIndex: 'memberCount', width: 100 },
    { title: '状态', dataIndex: 'status', width: 90, render: (s: number) => <Tag color={STATUS_COLOR[s]}>{ACTIVITY_STATUS[s]}</Tag> },
    {
      title: '操作', width: 280,
      render: (_, r) => (
        <Space wrap>
          <a onClick={() => setDetail(r.id)}>配置</a>
          {EDITABLE(r.status) && can('activity:edit') && <a onClick={() => setEditing(r)}>编辑</a>}
          {(r.status === 0 || r.status === 2) && can('activity:draw') && <a onClick={() => status(r.id, 'activate', r.status === 0 ? '活动已激活。' : '活动已恢复。')}>{r.status === 0 ? '激活' : '恢复'}</a>}
          {r.status === 1 && can('activity:draw') && <a onClick={() => status(r.id, 'pause', '活动已暂停。')}>暂停</a>}
          {r.status === 1 && can('activity:draw') && (
            <Popconfirm title="结束活动？" description="结束后不能再修改名单池与奖项。" okText="结束" cancelText="取消" onConfirm={() => status(r.id, 'complete', '活动已结束。')}><a>结束</a></Popconfirm>
          )}
          {r.status === 3 && can('activity:archive') && (
            <Popconfirm title="归档活动？" description="归档后只读。建议先导出中奖台账。" okText="归档" cancelText="取消" onConfirm={() => status(r.id, 'archive', '活动已归档。')}><a>归档</a></Popconfirm>
          )}
          {r.status === 0 && can('activity:delete') && <DeleteLink a={r} onDone={reload} />}
        </Space>
      ),
    },
  ];

  return (
    <div>
      <Space style={{ marginBottom: 12 }}>
        <SearchBox placeholder="活动名称" onSearch={(v) => { setPage(1); setKeyword(v); }} />
        {can('activity:create') && <Button type="primary" onClick={() => setEditing('new')}>新建活动</Button>}
      </Space>
      <Table<Activity> rowKey="id" loading={loading} columns={cols} dataSource={data.items}
        pagination={serverPager(list, '个活动')} />
      {editing && <ActivityModal target={editing} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); void reload(); }} />}
      {detail !== null && <ActivityDrawer id={detail} onClose={() => { setDetail(null); void reload(); }} />}
    </div>
  );
}

function DeleteLink({ a, onDone }: { a: Activity; onDone: () => void }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState('');
  return (
    <>
      <a onClick={() => setOpen(true)}>删除</a>
      <Modal open={open} title="删除活动" okText="确认删除" okButtonProps={{ danger: true }} cancelText="取消" onCancel={() => setOpen(false)}
        onOk={async () => { if (await act(() => activityDelete(a.id, text), '已删除。')) { setOpen(false); onDone(); } }}>
        <Alert type="warning" showIcon style={{ marginBottom: 12 }} message="只有草稿且尚无轮次的活动可以删除。请输入活动名称确认：" />
        <Typography.Text strong>{a.name}</Typography.Text>
        <Input style={{ marginTop: 8 }} maxLength={60} value={text} onChange={(e) => setText(cleanText(e.target.value))} autoComplete="off" />
      </Modal>
    </>
  );
}

export function ActivityModal({ target, onClose, onSaved }: { target: Activity | 'new'; onClose: () => void; onSaved: (id?: number) => void }) {
  const [form] = Form.useForm();
  const isNew = target === 'new';
  const id = isNew ? undefined : target.id;
  const submit = async () => {
    const v = await form.validateFields();
    const [s, e] = (v.range ?? []) as (dayjs.Dayjs | undefined)[];
    let saved: number | undefined;
    if (await act(async () => { saved = Number(await activityUpsert({ id, name: v.name, description: v.description ?? '', drawMode: v.drawMode,
      planStart: s ? s.valueOf() : null, planEnd: e ? e.valueOf() : null })); }, '已保存。')) onSaved(saved);
  };
  return (
    <Modal open title={isNew ? '新建活动' : '编辑活动'} okText="保存" cancelText="取消" onOk={submit} onCancel={onClose} destroyOnClose>
      <Form form={form} layout="vertical" initialValues={isNew ? { drawMode: 1 } : {
        name: target.name, description: target.description, drawMode: target.drawMode,
        range: target.planStart && target.planEnd ? [dayjs(target.planStart), dayjs(target.planEnd)] : undefined }}>
        <Form.Item name="name" label="活动名称" rules={[required('活动名称')]} normalize={cleanText}><Input maxLength={60} /></Form.Item>
        <Form.Item name="description" label="活动说明" normalize={cleanMultiline}><Input.TextArea rows={3} maxLength={500} showCount /></Form.Item>
        <Form.Item name="drawMode" label="抽奖模式"><Radio.Group options={MODE_LABEL.map((m, i) => ({ value: i, label: m }))} /></Form.Item>
        <Form.Item name="range" label="计划时间"><DatePicker.RangePicker showTime /></Form.Item>
      </Form>
    </Modal>
  );
}

function ActivityDrawer({ id, onClose }: { id: number; onClose: () => void }) {
  const [d, setD] = useState<ActivityDetail | null>(null);
  const refresh = useCallback(() => { activityGet(id).then(setD).catch(showError); }, [id]);
  useEffect(refresh, [refresh]);
  const editable = d ? EDITABLE(d.status) : false;
  return (
    <Drawer open width={860} title={d ? `${d.name}（${ACTIVITY_STATUS[d.status]}）` : '活动配置'} onClose={onClose} destroyOnClose>
      {d && !editable && <Alert type="info" showIcon style={{ marginBottom: 12 }} message="活动已结束或归档，配置为只读。" />}
      {d && (
        <Tabs items={[
          { key: 'prizes', label: `奖项（${d.prizes.length}）`, children: <PrizesTab d={d} editable={editable} onChange={refresh} /> },
          { key: 'pool', label: `名单池（${d.memberCount}）`, children: <PoolTab d={d} editable={editable} onChange={refresh} /> },
          { key: 'rules', label: '策略', children: <RulesTab d={d} editable={editable && can('activity:edit')} /> },
          { key: 'style', label: '大屏样式', children: <StyleTab id={d.id} editable={editable && can('activity:edit')} /> },
        ]} />
      )}
    </Drawer>
  );
}

export function PrizesTab({ d, editable, onChange }: { d: ActivityDetail; editable: boolean; onChange: () => void }) {
  const [open, setOpen] = useState(false);
  const [prizes, setPrizes] = useState<Prize[]>([]);
  const [form] = Form.useForm();
  useEffect(() => { if (open) prizePage(undefined, true, 1, 200).then((p) => setPrizes(p.items)).catch(showError); }, [open]);
  const bound = new Set(d.prizes.map((p) => p.prizeId));
  const canSort = editable && can('activity:edit') && d.prizes.length > 1;
  const drag = useRowDrag(d.prizes, (p: ActivityPrize) => p.apId,
    (ids) => void act(() => activityPrizeSort(d.id, ids), '顺序已保存。', onChange), canSort);

  const cols: ColumnsType<ActivityPrize> = [
    { title: '奖项', dataIndex: 'prizeName' },
    { title: '总数', dataIndex: 'totalQty', width: 90, render: (v: number, r) => editable && can('activity:edit') ? (
      <InputNumber min={Math.max(1, r.drawnQty)} max={100000} precision={0} defaultValue={v} size="small"
        onBlur={(e) => { const n = Number(e.target.value); if (n !== v && Number.isFinite(n)) void act(() => activityPrizeUpdate(r.apId, n), '数量已更新。', onChange); }} />) : v },
    { title: '已占用', dataIndex: 'drawnQty', width: 80 },
    { title: '剩余', dataIndex: 'remainingQty', width: 80 },
    { title: '操作', width: 80, render: (_, r) => editable && can('activity:edit') && (
      <Popconfirm title="解绑该奖项？" description="同时会清除该奖项在本活动下的策略规则（审计留痕）。" okText="解绑" cancelText="取消"
        onConfirm={() => act(() => activityPrizeUnbind(r.apId), '已解绑。', onChange)}><a>解绑</a></Popconfirm>) },
  ];
  return (
    <div>
      {editable && can('activity:edit') && <Button type="primary" style={{ marginBottom: 12 }} onClick={() => setOpen(true)}>绑定奖项</Button>}
      {canSort && <Typography.Paragraph type="secondary">拖动左侧手柄按开奖先后排序（如三等奖在最上面），开奖引导会按这个顺序提示下一个奖项。</Typography.Paragraph>}
      <Table<ActivityPrize> rowKey="apId" size="small" pagination={false} columns={[...drag.column, ...cols]} dataSource={d.prizes} onRow={drag.onRow} />
      <Modal open={open} title="绑定奖项" okText="绑定" cancelText="取消" onCancel={() => setOpen(false)} destroyOnClose
        onOk={async () => { const v = await form.validateFields(); if (await act(() => activityPrizeBind(d.id, v.prizeId, v.qty), '已绑定。', onChange)) setOpen(false); }}>
        <Form form={form} layout="vertical" initialValues={{ qty: 1 }}>
          <Form.Item name="prizeId" label="奖项" rules={[{ required: true, message: '请选择奖项' }]}>
            <Select options={prizes.filter((p) => !bound.has(p.id)).map((p) => ({ value: p.id, label: p.name }))} placeholder="仅显示已启用且未绑定的奖项" />
          </Form.Item>
          <Form.Item name="qty" label="名额"><InputNumber min={1} max={100000} precision={0} /></Form.Item>
        </Form>
      </Modal>
    </div>
  );
}

export function PoolTab({ d, editable, onChange }: { d: ActivityDetail; editable: boolean; onChange: () => void }) {
  const [keyword, setKeyword] = useState<string>();
  const list = usePagedList(
    (k: string | undefined, p, s) => activityPoolPage(d.id, k, p, s), keyword);
  const { data, loading, setPage, reload } = list;
  const [sel, setSel] = useState<number[]>([]);
  const [picking, setPicking] = useState(false);
  const [copying, setCopying] = useState(false);
  const [registering, setRegistering] = useState(false);
  const done = () => { setSel([]); void reload(); onChange(); };
  const [types, setTypes] = useState<DictItem[]>([]);
  useEffect(() => { dictList('ptype').then((t) => setTypes(t.filter((x) => x.isEnabled))).catch(showError); }, []);
  const addType = (t: DictItem) => Modal.confirm({
    title: `把全部“${t.name}”人员加入名单池？`,
    content: '已在池内的不会重复。', okText: '加入', cancelText: '取消',
    onOk: () => act(async () => { const n = await activityPoolAddType(d.id, Number(t.code)); message.success(`新增 ${n} 人。`); }, undefined, done),
  });
  const cols: ColumnsType<PoolMember> = [
    { title: '工号', dataIndex: 'staffNo', width: 110 }, { title: '姓名', dataIndex: 'name' }, { title: '部门', dataIndex: 'department' },
    { title: '权重', dataIndex: 'weight', width: 70 },
    { title: '状态', dataIndex: 'status', width: 80, render: (s: number) => s === 1 ? <Tag color="orange">禁抽</Tag> : <Tag color="green">正常</Tag> },
  ];
  const canEdit = editable && can('activity:edit');
  return (
    <div>
      <Space wrap style={{ marginBottom: 12 }}>
        <SearchBox placeholder="姓名 / 工号 / 部门" style={{ width: 200 }} onSearch={(v) => { setPage(1); setKeyword(v); }} />
        {canEdit && (
          <Popconfirm title="加入名单库全部人员？" description="已在池内的不会重复，回收站人员不会加入；“禁抽”人员加入后，开奖时会自动排除。" okText="加入" cancelText="取消"
            onConfirm={() => act(async () => { const n = await activityPoolAdd(d.id); message.success(`新增 ${n} 人。`); }, undefined, done)}>
            <Button>加入全部人员</Button>
          </Popconfirm>
        )}
        {canEdit && types.length > 1 && (
          <Dropdown menu={{ items: types.map((t) => ({ key: t.code, label: t.name, onClick: () => addType(t) })) }}>
            <Button>按人员类型加入</Button>
          </Dropdown>
        )}
        {canEdit && can('participant:manage') && <Button onClick={() => setPicking(true)}>选择人员加入</Button>}
        {canEdit && can('participant:manage') && <Button onClick={() => setRegistering(true)}>临时来人登记</Button>}
        {canEdit && <Button onClick={() => setCopying(true)}>从其他活动复制</Button>}
        {canEdit && sel.length > 0 && (
          <Popconfirm title={`将 ${sel.length} 人移出名单池？`} okText="移出" cancelText="取消" onConfirm={() => act(() => activityPoolRemove(d.id, sel), '已移出。', done)}>
            <Button danger>移出（{sel.length}）</Button>
          </Popconfirm>
        )}
      </Space>
      <Table<PoolMember> rowKey="id" size="small" loading={loading} columns={cols} dataSource={data.items}
        rowSelection={canEdit ? { selectedRowKeys: sel, onChange: (k) => setSel(k as number[]) } : undefined}
        pagination={serverPager(list, '人')} />
      {picking && <PickModal onClose={() => setPicking(false)} onPick={(ids) => act(async () => { const n = await activityPoolAdd(d.id, ids); message.success(`新增 ${n} 人。`); }, undefined, () => { setPicking(false); done(); })} />}
      {registering && <RegisterModal activityId={d.id} onClose={() => setRegistering(false)} onAdded={done} />}
      {copying && <CopyModal toId={d.id} onClose={() => setCopying(false)} onDone={() => { setCopying(false); done(); }} />}
    </div>
  );
}

function PickModal({ onClose, onPick }: { onClose: () => void; onPick: (ids: number[]) => void }) {
  const [keyword, setKeyword] = useState<string>();
  const list = usePagedList(
    (k: string | undefined, p, s) => participantPage({ keyword: k }, p, s), keyword, 10);
  const { data, loading, setPage } = list;
  const [sel, setSel] = useState<number[]>([]);
  return (
    <Modal open title="选择人员加入名单池" width={720} okText={`加入（${sel.length}）`} cancelText="取消" okButtonProps={{ disabled: sel.length === 0 }}
      onCancel={onClose} onOk={() => onPick(sel)} destroyOnClose>
      <SearchBox placeholder="姓名 / 工号 / 部门" style={{ width: '100%', marginBottom: 8 }} onSearch={(v) => { setPage(1); setKeyword(v); }} />
      <Table<Participant> rowKey="id" size="small" loading={loading} dataSource={data.items}
        columns={[{ title: '工号', dataIndex: 'staffNo' }, { title: '姓名', dataIndex: 'name' }, { title: '部门', dataIndex: 'department' }]}
        rowSelection={{ selectedRowKeys: sel, preserveSelectedRowKeys: true, onChange: (k) => setSel(k as number[]) }}
        pagination={serverPager(list, '人')} />
    </Modal>
  );
}

function CopyModal({ toId, onClose, onDone }: { toId: number; onClose: () => void; onDone: () => void }) {
  const [list, setList] = useState<Activity[]>([]);
  const [from, setFrom] = useState<number>();
  useEffect(() => { activityPage(undefined, undefined, 1, 200).then((p) => setList(p.items.filter((a) => a.id !== toId))).catch(showError); }, [toId]);
  return (
    <Modal open title="从其他活动复制名单池" okText="复制" cancelText="取消" okButtonProps={{ disabled: !from }} onCancel={onClose} destroyOnClose
      onOk={async () => { if (from && await act(async () => { const n = await activityPoolCopy(from, toId); message.success(`新增 ${n} 人（已在池内的不重复）。`); })) onDone(); }}>
      <Select style={{ width: '100%' }} placeholder="选择来源活动" value={from} onChange={setFrom}
        options={list.map((a) => ({ value: a.id, label: `${a.name}（${a.memberCount} 人）` }))} />
    </Modal>
  );
}

export function RulesTab({ d, editable }: { d: ActivityDetail; editable: boolean }) {
  const [rules, setRules] = useState<Rule[]>([]);
  const [open, setOpen] = useState<1 | 2 | null>(null);
  // 内定名单默认不显示：这页可能被观众看到，操作员主动打开才列出
  const [secret, setSecret] = useState(false);
  const reload = useCallback(() => { ruleList(d.id).then(setRules).catch(showError); }, [d.id]);
  useEffect(reload, [reload]);
  const canFixed = can('strategy:fixed');
  const canBan = can('strategy:config');
  const cols: ColumnsType<Rule> = [
    { title: '奖项', dataIndex: 'prizeName' },
    { title: '人员', render: (_, r) => `${r.name}（${r.staffNo}）` },
    { title: '理由', dataIndex: 'reason' },
    { title: '设置人', dataIndex: 'createdBy', width: 90 },
    { title: '操作', width: 70, render: (_, r) => editable && ((r.ruleType === 1 && canFixed) || (r.ruleType === 2 && canBan)) && <RemoveRule r={r} onDone={reload} /> },
  ];
  return (
    <div>
      <Space style={{ marginBottom: 12 }}>
        {editable && canBan && <Button onClick={() => setOpen(2)}>设置“禁止中此奖”</Button>}
        {canFixed && <Button type="text" onClick={() => setSecret(true)}>高级设置</Button>}
      </Space>
      <Table<Rule> rowKey="id" size="small" pagination={clientPager()} columns={cols} dataSource={rules.filter((r) => r.ruleType === 2)}
        locale={{ emptyText: '没有禁奖规则，这一步可以直接跳过' }} />
      <Modal open={secret} title="高级设置：内定（请勿投屏）" width={760} footer={null} onCancel={() => setSecret(false)} destroyOnClose>
        <Alert type="warning" showIcon style={{ marginBottom: 12 }} message="内定必须填写理由，所有内定都会写入审计日志，并在公平性报告中向公众披露，无法隐藏。" />
        {editable && <Button danger style={{ marginBottom: 12 }} onClick={() => setOpen(1)}>设置内定</Button>}
        <Table<Rule> rowKey="id" size="small" pagination={clientPager()} columns={cols} dataSource={rules.filter((r) => r.ruleType === 1)} />
      </Modal>
      {open && <RuleModal d={d} type={open} onClose={() => setOpen(null)} onDone={() => { setOpen(null); reload(); }} />}
    </div>
  );
}

function RemoveRule({ r, onDone }: { r: Rule; onDone: () => void }) {
  const [open, setOpen] = useState(false);
  const [reason, setReason] = useState('');
  return (
    <>
      <a onClick={() => setOpen(true)}>移除</a>
      <Modal open={open} title="移除规则" okText="移除" cancelText="取消" onCancel={() => setOpen(false)}
        onOk={async () => { if (await act(() => ruleRemove(r.ruleType, [r.id], reason), '已移除。')) { setOpen(false); onDone(); } }}>
        {r.ruleType === 1 && <Input.TextArea rows={2} placeholder="移除内定需要填写理由" value={reason} onChange={(e) => setReason(cleanMultiline(e.target.value))} maxLength={200} />}
        {r.ruleType === 2 && <Typography.Text>确认移除该禁奖规则？</Typography.Text>}
      </Modal>
    </>
  );
}

function RuleModal({ d, type, onClose, onDone }: { d: ActivityDetail; type: 1 | 2; onClose: () => void; onDone: () => void }) {
  const [form] = Form.useForm();
  const [opts, setOpts] = useState<{ id: number; name: string; staffNo: string }[]>([]);
  // 内定只能从本活动名单池里选，否则开奖时抽不到
  const search = (k: string) => {
    const q = cleanText(k).slice(0, 50) || undefined;
    const list = type === 1 ? activityPoolPage(d.id, q, 1, 20) : participantPage({ keyword: q }, 1, 20);
    list.then((p) => setOpts(p.items)).catch(showError);
  };
  useEffect(() => search(''), []);
  return (
    <Modal open title={type === 1 ? '设置内定（将公开披露）' : '设置禁止中此奖'} okText="保存" cancelText="取消" onCancel={onClose} destroyOnClose
      okButtonProps={type === 1 ? { danger: true } : undefined}
      onOk={async () => { const v = await form.validateFields(); if (await act(() => ruleSet(d.id, v.prizeId, v.ids, type, v.reason ?? ''), '已保存。')) onDone(); }}>
      <Form form={form} layout="vertical">
        <Form.Item name="prizeId" label="奖项" rules={[{ required: true, message: '请选择奖项' }]}>
          <Select options={d.prizes.map((p) => ({ value: p.prizeId, label: `${p.prizeName}（${p.totalQty} 个）` }))} />
        </Form.Item>
        <Form.Item name="ids" label="人员" rules={[{ required: true, message: '请选择人员' }]}>
          <Select mode="multiple" maxCount={100} showSearch filterOption={false} onSearch={search} placeholder={type === 1 ? '从本活动名单池中搜索姓名或工号' : '输入姓名或工号搜索'}
            options={opts.map((p) => ({ value: p.id, label: `${p.name}（${p.staffNo}）` }))} />
        </Form.Item>
        <Form.Item name="reason" label={type === 1 ? '内定理由（必填，将公开披露）' : '理由（选填）'} rules={type === 1 ? [required('内定理由')] : []} normalize={cleanMultiline}>
          <Input.TextArea rows={2} maxLength={200} showCount />
        </Form.Item>
      </Form>
    </Modal>
  );
}
