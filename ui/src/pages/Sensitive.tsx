import { useState } from 'react';
import { Alert, Button, Form, Input, Modal, Popconfirm, Select, Space, Switch, Table, Tag, message } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { swDelete, swImport, swPage, swUpsert, type SensitiveWord } from '../api/prep';
import { can } from '../api/session';
import { act, usePagedList } from '../utils/useAsync';
import SearchBox from '../components/SearchBox';
import { serverPager } from '../utils/pagination';
import { cleanMultiline, cleanText, required } from '../utils/validators';

const CATS = ['政治敏感', '色情低俗', '侮辱谩骂', '自定义'];

export default function Sensitive() {
  const [f, setF] = useState<{ keyword?: string; category?: number }>({});
  const list = usePagedList(
    (x: typeof f, p, s) => swPage(x.keyword, x.category, p, s), f);
  const { data, loading, setPage, reload } = list;
  const [editing, setEditing] = useState<SensitiveWord | 'new' | null>(null);
  const [importing, setImporting] = useState(false);
  const edit = can('sensitive:edit');

  const cols: ColumnsType<SensitiveWord> = [
    { title: '敏感词', dataIndex: 'word' },
    { title: '分类', dataIndex: 'category', width: 110, render: (c: number) => CATS[c] ?? c },
    { title: '状态', dataIndex: 'isEnabled', width: 80, render: (v: boolean) => <Tag color={v ? 'green' : 'default'}>{v ? '启用' : '停用'}</Tag> },
    { title: '操作', width: 110, render: (_, r) => edit && (
      <Space>
        <a onClick={() => setEditing(r)}>编辑</a>
        <Popconfirm title="删除该敏感词？" okText="删除" cancelText="取消" onConfirm={() => act(() => swDelete(r.id as number), '已删除。', reload)}><a>删除</a></Popconfirm>
      </Space>) },
  ];
  return (
    <div>
      <Alert type="info" showIcon style={{ marginBottom: 12 }} message="名单中的姓名、部门、标签命中已启用的敏感词时，将无法保存或导入。系统不内置词库，请按需自行添加或批量导入。" />
      <Space style={{ marginBottom: 12 }} wrap>
        <SearchBox placeholder="搜索敏感词" style={{ width: 200 }} onSearch={(v) => { setPage(1); setF({ ...f, keyword: v }); }} />
        <Select allowClear placeholder="全部分类" style={{ width: 130 }} value={f.category} onChange={(v) => { setPage(1); setF({ ...f, category: v }); }} options={CATS.map((c, i) => ({ value: i, label: c }))} />
        {edit && <Button type="primary" onClick={() => setEditing('new')}>新增</Button>}
        {edit && <Button onClick={() => setImporting(true)}>批量导入</Button>}
      </Space>
      <Table<SensitiveWord> rowKey="id" loading={loading} columns={cols} dataSource={data.items}
        pagination={serverPager(list)} />
      {editing && <WordModal target={editing} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); void reload(); }} />}
      {importing && <ImportWords onClose={() => { setImporting(false); void reload(); }} />}
    </div>
  );
}

function WordModal({ target, onClose, onSaved }: { target: SensitiveWord | 'new'; onClose: () => void; onSaved: () => void }) {
  const [form] = Form.useForm();
  const isNew = target === 'new';
  return (
    <Modal open title={isNew ? '新增敏感词' : '编辑敏感词'} okText="保存" cancelText="取消" onCancel={onClose} destroyOnClose
      onOk={async () => { const v = await form.validateFields(); if (await act(() => swUpsert({ id: isNew ? undefined : target.id, word: v.word, category: v.category, isEnabled: v.isEnabled }), '已保存。')) onSaved(); }}>
      <Form form={form} layout="vertical" initialValues={isNew ? { category: 3, isEnabled: true } : target}>
        <Form.Item name="word" label="敏感词" rules={[required('敏感词')]} normalize={cleanText}><Input maxLength={30} /></Form.Item>
        <Form.Item name="category" label="分类"><Select options={CATS.map((c, i) => ({ value: i, label: c }))} /></Form.Item>
        <Form.Item name="isEnabled" label="启用" valuePropName="checked"><Switch /></Form.Item>
      </Form>
    </Modal>
  );
}

function ImportWords({ onClose }: { onClose: () => void }) {
  const [text, setText] = useState('');
  const [cat, setCat] = useState(3);
  return (
    <Modal open title="批量导入敏感词" okText="导入" cancelText="关闭" onCancel={onClose} destroyOnClose okButtonProps={{ disabled: !text.trim() }}
      onOk={() => act(async () => { const r = await swImport(text, cat); message.success(`新增 ${r.inserted} 条，已存在跳过 ${r.skipped} 条，无效 ${r.invalid} 条。`); setText(''); })}>
      <Space direction="vertical" style={{ width: '100%' }}>
        <Select value={cat} onChange={setCat} style={{ width: 160 }} options={CATS.map((c, i) => ({ value: i, label: c }))} />
        <Input.TextArea rows={8} maxLength={20000} showCount placeholder="每行一个敏感词（每个不超过 30 字）" value={text} onChange={(e) => setText(cleanMultiline(e.target.value))} />
      </Space>
    </Modal>
  );
}
