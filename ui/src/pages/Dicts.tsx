import { useCallback, useEffect, useState } from 'react';
import { Button, Form, Input, InputNumber, Modal, Popconfirm, Select, Space, Switch, Table, Tag } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { dictDelete, dictList, dictUpsert, type DictItem } from '../api/prep';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';
import { clientPager } from '../utils/pagination';
import { cleanCode, cleanDictCode, cleanText, required } from '../utils/validators';

export default function Dicts() {
  const [items, setItems] = useState<DictItem[]>([]);
  const [dtype, setDtype] = useState<string>();
  const [editing, setEditing] = useState<DictItem | 'new' | null>(null);
  const load = useCallback(() => { dictList().then(setItems).catch(showError); }, []);
  useEffect(load, [load]);
  const types = [...new Set(items.map((i) => i.dtype))];
  const rows = dtype ? items.filter((i) => i.dtype === dtype) : items;
  const edit = can('dict:edit');

  const cols: ColumnsType<DictItem> = [
    { title: '类型', dataIndex: 'dtype', width: 140 }, { title: '编码', dataIndex: 'code', width: 100 }, { title: '名称', dataIndex: 'name' },
    { title: '排序', dataIndex: 'sortOrder', width: 70 },
    { title: '状态', dataIndex: 'isEnabled', width: 80, render: (v: boolean) => <Tag color={v ? 'green' : 'default'}>{v ? '启用' : '停用'}</Tag> },
    { title: '操作', width: 110, render: (_, r) => edit && (
      <Space>
        <a onClick={() => setEditing(r)}>编辑</a>
        <Popconfirm title="删除该字典项？" description="正在使用的人员类型不能删除，可改为“停用”。" okText="删除" cancelText="取消"
          onConfirm={() => act(() => dictDelete(r.id as number), '已删除。', load)}><a>删除</a></Popconfirm>
      </Space>) },
  ];
  return (
    <div>
      <Space style={{ marginBottom: 12 }}>
        <Select allowClear placeholder="全部类型" style={{ width: 180 }} value={dtype} onChange={setDtype} options={types.map((t) => ({ value: t, label: t }))} />
        {edit && <Button type="primary" onClick={() => setEditing('new')}>新增字典项</Button>}
      </Space>
      <Table<DictItem> rowKey="id" size="middle" pagination={clientPager()} columns={cols} dataSource={rows} />
      {editing && <DictModal target={editing} defaultType={dtype} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); load(); }} />}
    </div>
  );
}

function DictModal({ target, defaultType, onClose, onSaved }: { target: DictItem | 'new'; defaultType?: string; onClose: () => void; onSaved: () => void }) {
  const [form] = Form.useForm();
  const isNew = target === 'new';
  return (
    <Modal open title={isNew ? '新增字典项' : '编辑字典项'} okText="保存" cancelText="取消" onCancel={onClose} destroyOnClose
      onOk={async () => { const v = await form.validateFields(); if (await act(() => dictUpsert({ id: isNew ? undefined : target.id, dtype: v.dtype, code: v.code, name: v.name, sortOrder: v.sortOrder ?? 0, isEnabled: v.isEnabled }), '已保存。')) onSaved(); }}>
      <Form form={form} layout="vertical" initialValues={isNew ? { dtype: defaultType, sortOrder: 0, isEnabled: true } : target}>
        <Form.Item name="dtype" label="类型（小写字母/数字/下划线）" rules={[required('类型')]} normalize={cleanCode}><Input maxLength={32} /></Form.Item>
        <Form.Item name="code" label="编码" rules={[required('编码')]} normalize={cleanDictCode}><Input maxLength={32} /></Form.Item>
        <Form.Item name="name" label="名称" rules={[required('名称')]} normalize={cleanText}><Input maxLength={50} /></Form.Item>
        <Form.Item name="sortOrder" label="排序"><InputNumber min={0} max={9999} precision={0} /></Form.Item>
        <Form.Item name="isEnabled" label="启用" valuePropName="checked"><Switch /></Form.Item>
      </Form>
    </Modal>
  );
}
