import { useRef, useState } from 'react';
import {
  Alert, Button, Checkbox, Form, Input, InputNumber, Modal, Popconfirm, Select, Space, Switch, Table, Tag, Typography, Upload, message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  participantExport, participantPage, participantPhotoGet, participantPhotoSet, participantPurge, participantRestore,
  participantSoftDelete, participantSort, participantTemplate, participantUpsert, participantImport, dictList,
  type DictItem, type ImportReport, type Participant, type ParticipantFilter, type ParticipantInput,
} from '../api/prep';
import { piiAnonymize } from '../api/m5';
import { can } from '../api/session';
import { act, showError, usePagedList } from '../utils/useAsync';
import { dateStamp, downloadBase64, fileToBase64 } from '../utils/files';
import { compressImage } from '../utils/image';
import { useRowDrag } from '../components/useRowDrag';
import SearchBox from '../components/SearchBox';
import { serverPager } from '../utils/pagination';
import { cleanMultiline, cleanPhone, cleanStaffNo, cleanText, phoneRules, required, staffNoRules, tagRules } from '../utils/validators';
import { bytesToBase64 } from '../utils/files';
import { useEffect } from 'react';

const STATUS_TAG: Record<number, { text: string; color: string }> = {
  0: { text: '正常', color: 'green' },
  1: { text: '禁抽', color: 'orange' },
  2: { text: '已删除', color: 'default' },
};

export default function Participants() {
  const [filter, setFilter] = useState<ParticipantFilter>({});
  const [bin, setBin] = useState(false);
  const eff = { ...filter, status: bin ? 2 : filter.status };
  const list = usePagedList(
    (f: ParticipantFilter, p, s) => participantPage(f, p, s), eff);
  const { data, loading, setPage, reload } = list;
  const canSort = !bin && can('participant:edit');
  const drag = useRowDrag(data.items, (r: Participant) => r.id,
    (ids) => void act(() => participantSort(ids), '顺序已保存。', reload), canSort);
  const [sel, setSel] = useState<number[]>([]);
  const [types, setTypes] = useState<DictItem[]>([]);
  const [editing, setEditing] = useState<Participant | 'new' | null>(null);
  const [importing, setImporting] = useState(false);
  const [purging, setPurging] = useState(false);

  useEffect(() => { dictList('ptype').then(setTypes).catch(showError); }, []);
  const typeName = (c: number) => types.find((t) => t.code === String(c))?.name ?? String(c);

  const doExport = async (plain: boolean) => {
    await act(async () => {
      const f = await participantExport(eff, true, plain);
      downloadBase64(f.dataBase64, f.mime, `名单${plain ? '(明文)' : ''}-${dateStamp()}.xlsx`);
    }, plain ? '已导出明文手机号，该操作已写入审计日志。' : '已导出。');
  };

  const cols: ColumnsType<Participant> = [
    { title: '工号', dataIndex: 'staffNo', width: 110 },
    { title: '姓名', dataIndex: 'name', width: 120 },
    { title: '部门', dataIndex: 'department' },
    { title: '类型', dataIndex: 'ptype', width: 80, render: typeName },
    { title: '手机号', dataIndex: 'phoneMask', width: 130, render: (v: string | null) => v ?? '—' },
    { title: '权重', dataIndex: 'weight', width: 70 },
    { title: '标签', dataIndex: 'tags', render: (t: string[]) => t.map((x) => <Tag key={x}>{x}</Tag>) },
    { title: '状态', dataIndex: 'status', width: 80, render: (s: number) => <Tag color={STATUS_TAG[s]?.color}>{STATUS_TAG[s]?.text}</Tag> },
    {
      title: '操作', width: 150,
      render: (_, r) => bin ? (
        can('participant:delete') && <a onClick={() => act(() => participantRestore([r.id]), '已恢复。', reload)}>恢复</a>
      ) : (
        <Space>
          {can('participant:edit') && <a onClick={() => setEditing(r)}>编辑</a>}
          {can('participant:delete') && (
            <Popconfirm title="移入回收站？" description="可在回收站恢复。" okText="移入" cancelText="取消"
              onConfirm={() => act(() => participantSoftDelete([r.id]), '已移入回收站。', reload)}>
              <a>删除</a>
            </Popconfirm>
          )}
        </Space>
      ),
    },
  ];

  return (
    <div>
      <Space wrap style={{ marginBottom: 12 }}>
        <SearchBox placeholder="姓名 / 工号 / 部门"
          onSearch={(v) => { setPage(1); setFilter({ ...filter, keyword: v }); }} />
        <Select allowClear placeholder="人员类型" style={{ width: 120 }} value={filter.ptype}
          options={types.map((t) => ({ value: Number(t.code), label: t.name }))}
          onChange={(v) => { setPage(1); setFilter({ ...filter, ptype: v }); }} />
        <Switch checked={bin} onChange={(v) => { setBin(v); setPage(1); setSel([]); }} checkedChildren="回收站" unCheckedChildren="回收站" />
        {!bin && can('participant:create') && <Button type="primary" onClick={() => setEditing('new')}>新增人员</Button>}
        {!bin && can('participant:import') && <Button onClick={() => setImporting(true)}>导入名单</Button>}
        {can('participant:export') && <Button onClick={() => doExport(false)}>导出（手机号掩码）</Button>}
        {can('participant:export') && can('export:plain_phone') && (
          <Popconfirm title="导出明文手机号？" description="该操作会写入审计日志，请妥善保管导出文件。" okText="确认导出" cancelText="取消"
            onConfirm={() => doExport(true)}><Button danger>导出明文</Button></Popconfirm>
        )}
        {sel.length > 0 && !bin && can('participant:delete') && (
          <Popconfirm title={`将 ${sel.length} 人移入回收站？`} okText="移入" cancelText="取消"
            onConfirm={() => act(() => participantSoftDelete(sel), '已移入回收站。', async () => { setSel([]); await reload(); })}>
            <Button>批量删除（{sel.length}）</Button>
          </Popconfirm>
        )}
        {sel.length > 0 && can('participant:delete') && (
          <Popconfirm title={`清除 ${sel.length} 人的个人信息？`} description="姓名、手机号、头像将被永久清除并标记为禁抽，中奖统计保留，无法恢复。" okText="清除" cancelText="取消"
            onConfirm={() => act(() => piiAnonymize(sel), '已清除个人信息。', async () => { setSel([]); await reload(); })}>
            <Button danger>清除个人信息（{sel.length}）</Button>
          </Popconfirm>
        )}
        {sel.length > 0 && bin && can('participant:delete') && (
          <>
            <Button onClick={() => act(() => participantRestore(sel), '已恢复。', async () => { setSel([]); await reload(); })}>批量恢复（{sel.length}）</Button>
            <Button danger onClick={() => setPurging(true)}>彻底删除（{sel.length}）</Button>
          </>
        )}
      </Space>
      {bin && <Alert style={{ marginBottom: 12 }} type="info" showIcon message="回收站：已删除的人员可恢复；曾有中奖、名单快照或策略记录的人员不能彻底删除。" />}
      <Table<Participant> rowKey="id" size="middle" loading={loading} columns={[...drag.column, ...cols]} dataSource={data.items} onRow={drag.onRow} scroll={{ x: 'max-content' }}
        rowSelection={{ selectedRowKeys: sel, onChange: (k) => setSel(k as number[]) }}
        pagination={serverPager(list, '人')} />
      {editing && <EditModal target={editing} types={types} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); void reload(); }} />}
      {importing && <ImportModal onClose={() => { setImporting(false); void reload(); }} />}
      <PurgeModal open={purging} ids={sel} onClose={() => setPurging(false)} onDone={() => { setPurging(false); setSel([]); void reload(); }} />
    </div>
  );
}

function EditModal({ target, types, onClose, onSaved }: {
  target: Participant | 'new'; types: DictItem[]; onClose: () => void; onSaved: () => void;
}) {
  const [form] = Form.useForm();
  const isNew = target === 'new';
  const [photo, setPhoto] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const id = isNew ? undefined : target.id;

  useEffect(() => {
    if (id && !isNew && target.hasPhoto) {
      participantPhotoGet(id).then((p) => setPhoto(p ? `data:${p.mime};base64,${p.dataBase64}` : null)).catch(showError);
    }
  }, [id, isNew, target]);

  const submit = async () => {
    const v = await form.validateFields();
    const body: ParticipantInput = {
      id, staffNo: v.staffNo, name: v.name, department: v.department ?? '', ptype: v.ptype ?? 0,
      weight: v.weight ?? 1, tags: v.tags ?? [], status: v.banned ? 1 : 0,
      // 编辑时手机号留空 = 保持不变；要清空请点“清除手机号”
      phone: v.phone ? v.phone : v.clearPhone ? '' : undefined,
    };
    if (await act(() => participantUpsert(body), '已保存。')) onSaved();
  };

  const pickPhoto = async (f: File | undefined) => {
    if (!f || !id) return;
    await act(async () => {
      const buf = await compressImage(f);
      await participantPhotoSet(id, bytesToBase64(buf));
      setPhoto(`data:image/jpeg;base64,${bytesToBase64(buf)}`);
    }, '头像已更新。');
  };

  return (
    <Modal open title={isNew ? '新增人员' : '编辑人员'} okText="保存" cancelText="取消" onOk={submit} onCancel={onClose} destroyOnClose>
      <Form form={form} layout="vertical" initialValues={isNew ? { ptype: 0, weight: 1, tags: [] } : {
        staffNo: target.staffNo, name: target.name, department: target.department, ptype: target.ptype,
        weight: target.weight, tags: target.tags, banned: target.status === 1 }}>
        <Form.Item name="staffNo" label="工号" rules={staffNoRules} normalize={cleanStaffNo}><Input maxLength={32} autoComplete="off" /></Form.Item>
        <Form.Item name="name" label="姓名" rules={[required('姓名')]} normalize={cleanText}><Input maxLength={50} autoComplete="off" /></Form.Item>
        <Form.Item name="department" label="部门" normalize={cleanText}><Input maxLength={50} autoComplete="off" /></Form.Item>
        <Form.Item name="ptype" label="人员类型">
          <Select options={types.filter((t) => t.isEnabled).map((t) => ({ value: Number(t.code), label: t.name }))} />
        </Form.Item>
        <Form.Item name="phone" label="手机号" rules={phoneRules} normalize={cleanPhone} extra={isNew ? '选填，加密保存，界面仅显示掩码' : `当前：${target.phoneMask ?? '未填写'}；留空则保持不变`}>
          <Input type="tel" inputMode="numeric" placeholder="11 位大陆手机号" autoComplete="off" />
        </Form.Item>
        {!isNew && target.phoneMask && <Form.Item name="clearPhone" valuePropName="checked"><Checkbox>清除已保存的手机号</Checkbox></Form.Item>}
        <Form.Item name="weight" label="权重（1–10）"><InputNumber min={1} max={10} precision={0} /></Form.Item>
        <Form.Item name="tags" label="标签" rules={tagRules}><Select mode="tags" maxCount={10} tokenSeparators={[',', '，']} open={false} placeholder="输入后回车" /></Form.Item>
        <Form.Item name="banned" valuePropName="checked"><Checkbox>禁抽（不参与任何抽奖）</Checkbox></Form.Item>
        {!isNew && (
          <Form.Item label="头像">
            <Space>
              {photo ? <img src={photo} alt="头像" style={{ width: 64, height: 64, objectFit: 'cover', borderRadius: 6 }} /> : <Typography.Text type="secondary">未设置</Typography.Text>}
              <Button onClick={() => fileRef.current?.click()}>选择图片</Button>
              <input ref={fileRef} type="file" accept="image/png,image/jpeg" hidden
                onChange={(e) => { void pickPhoto(e.target.files?.[0]); e.target.value = ''; }} />
            </Space>
          </Form.Item>
        )}
      </Form>
    </Modal>
  );
}

function ImportModal({ onClose }: { onClose: () => void }) {
  const [dedupe, setDedupe] = useState(true);
  const [upd, setUpd] = useState(false);
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<ImportReport | null>(null);

  const run = async (file: File) => {
    if (!file.name.toLowerCase().endsWith('.xlsx')) { message.error('仅支持 .xlsx 文件，请将文件另存为 .xlsx 后重试。'); return; }
    setBusy(true);
    try { setReport(await participantImport(await fileToBase64(file), { dedupe, updateOnConflict: upd })); }
    catch (e) { showError(e); } finally { setBusy(false); }
  };

  return (
    <Modal open title="导入名单" footer={<Button onClick={onClose}>关闭</Button>} onCancel={onClose} destroyOnClose width={640}>
      <Space direction="vertical" style={{ width: '100%' }}>
        <Typography.Text>仅支持 .xlsx，工号、姓名必填，单次最多 2 万行。</Typography.Text>
        <Button onClick={() => act(async () => { const f = await participantTemplate(); downloadBase64(f.dataBase64, f.mime, '名单导入模板.xlsx'); })}>下载模板</Button>
        <Checkbox checked={dedupe} onChange={(e) => setDedupe(e.target.checked)}>文件内工号重复时，保留第一行、其余跳过（否则视为错误行）</Checkbox>
        <Checkbox checked={upd} onChange={(e) => setUpd(e.target.checked)}>库内已有相同工号时覆盖更新（否则视为错误行）</Checkbox>
        <Upload.Dragger accept=".xlsx" showUploadList={false} disabled={busy} beforeUpload={(f) => { void run(f); return false; }}>
          <p>{busy ? '正在导入，请稍候…' : '点击或拖拽 .xlsx 文件到此处'}</p>
        </Upload.Dragger>
        {report && (
          <Alert type={report.errorCount ? 'warning' : 'success'} showIcon
            message={`新增 ${report.inserted} 人，更新 ${report.updated} 人，跳过 ${report.skipped} 行，错误 ${report.errorCount} 行。`}
            description={report.errorCount > 0 && (
              <div>
                {report.errorRows.slice(0, 5).map((r) => <div key={r.line}>第 {r.line} 行（{r.staffNo || '无工号'}）：{r.reason}</div>)}
                {report.errorCount > 5 && <div>… 其余见错误行文件</div>}
                {report.errFile && <Button size="small" style={{ marginTop: 8 }} onClick={() => downloadBase64(report.errFile as string, 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', `错误行-${dateStamp()}.xlsx`)}>下载错误行文件</Button>}
              </div>
            )} />
        )}
      </Space>
    </Modal>
  );
}

function PurgeModal({ open, ids, onClose, onDone }: { open: boolean; ids: number[]; onClose: () => void; onDone: () => void }) {
  const [form] = Form.useForm();
  return (
    <Modal open={open} title="彻底删除（不可恢复）" okText="确认删除" okButtonProps={{ danger: true }} cancelText="取消" destroyOnClose
      onCancel={onClose} onOk={async () => {
        const v = await form.validateFields();
        if (await act(() => participantPurge(ids, v.confirm, v.reason), '已彻底删除。')) onDone();
      }}>
      <Alert type="warning" showIcon style={{ marginBottom: 12 }} message={`将永久删除 ${ids.length} 人，操作会写入审计日志。`} />
      <Form form={form} layout="vertical">
        <Form.Item name="reason" label="删除理由" rules={[required('理由')]} normalize={cleanMultiline}><Input.TextArea rows={2} maxLength={200} showCount /></Form.Item>
        <Form.Item name="confirm" label="请输入 DELETE 以确认" rules={[{ required: true, message: '请输入 DELETE' }, { pattern: /^DELETE$/, message: '请输入大写的 DELETE' }]}><Input maxLength={6} autoComplete="off" /></Form.Item>
      </Form>
    </Modal>
  );
}
