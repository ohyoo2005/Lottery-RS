import { useRef, useState } from 'react';
import { Button, Form, Input, InputNumber, Modal, Popconfirm, Space, Switch, Table, Tag, Typography } from 'antd';
import type { ColumnsType } from 'antd/es/table';
import { prizeDelete, prizeIconGet, prizeIconSet, prizePage, prizeUpsert, type Prize } from '../api/prep';
import { can } from '../api/session';
import { act, showError, usePagedList } from '../utils/useAsync';
import { bytesToBase64 } from '../utils/files';
import { compressImage } from '../utils/image';
import SearchBox from '../components/SearchBox';
import { serverPager } from '../utils/pagination';
import { cleanMultiline, cleanText, required } from '../utils/validators';
import { useEffect } from 'react';

export default function Prizes() {
  const [keyword, setKeyword] = useState<string>();
  const list = usePagedList(
    (k: string | undefined, p, s) => prizePage(k, undefined, p, s), keyword);
  const { data, loading, setPage, reload } = list;
  const [editing, setEditing] = useState<Prize | 'new' | null>(null);

  const cols: ColumnsType<Prize> = [
    { title: '奖项名称', dataIndex: 'name' },
    { title: '等级', dataIndex: 'level', width: 80 },
    { title: '备注', dataIndex: 'remark' },
    { title: '已用于活动', dataIndex: 'boundActivities', width: 110, render: (n: number) => `${n} 个` },
    { title: '状态', dataIndex: 'isEnabled', width: 80, render: (v: boolean) => <Tag color={v ? 'green' : 'default'}>{v ? '启用' : '停用'}</Tag> },
    {
      title: '操作', width: 130,
      render: (_, r) => (
        <Space>
          {can('prize:edit') && <a onClick={() => setEditing(r)}>编辑</a>}
          {can('prize:delete') && (
            <Popconfirm title="删除该奖项？" description="已被活动使用的奖项不能删除，请改为“停用”。" okText="删除" cancelText="取消"
              onConfirm={() => act(() => prizeDelete(r.id), '已删除。', reload)}><a>删除</a></Popconfirm>
          )}
        </Space>
      ),
    },
  ];

  return (
    <div>
      <Space style={{ marginBottom: 12 }}>
        <SearchBox placeholder="奖项名称" onSearch={(v) => { setPage(1); setKeyword(v); }} />
        {can('prize:create') && <Button type="primary" onClick={() => setEditing('new')}>新增奖项</Button>}
      </Space>
      <Table<Prize> rowKey="id" loading={loading} columns={cols} dataSource={data.items}
        pagination={serverPager(list, '项')} />
      {editing && <PrizeModal target={editing} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); void reload(); }} />}
    </div>
  );
}

function PrizeModal({ target, onClose, onSaved }: { target: Prize | 'new'; onClose: () => void; onSaved: () => void }) {
  const [form] = Form.useForm();
  const isNew = target === 'new';
  const id = isNew ? undefined : target.id;
  const [icon, setIcon] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (id && !isNew && target.hasIcon) {
      prizeIconGet(id).then((p) => setIcon(p ? `data:${p.mime};base64,${p.dataBase64}` : null)).catch(showError);
    }
  }, [id, isNew, target]);

  const submit = async () => {
    const v = await form.validateFields();
    if (await act(() => prizeUpsert({ id, name: v.name, level: v.level ?? 0, remark: v.remark ?? '', isEnabled: v.isEnabled }), '已保存。')) onSaved();
  };

  return (
    <Modal open title={isNew ? '新增奖项' : '编辑奖项'} okText="保存" cancelText="取消" onOk={submit} onCancel={onClose} destroyOnClose>
      <Form form={form} layout="vertical" initialValues={isNew ? { level: 1, isEnabled: true } : { name: target.name, level: target.level, remark: target.remark, isEnabled: target.isEnabled }}>
        <Form.Item name="name" label="奖项名称" rules={[required('奖项名称')]} normalize={cleanText}><Input maxLength={60} /></Form.Item>
        <Form.Item name="level" label="等级（数字越小越靠前）"><InputNumber min={0} max={99} precision={0} /></Form.Item>
        <Form.Item name="remark" label="备注" normalize={cleanMultiline}><Input.TextArea rows={2} maxLength={500} showCount /></Form.Item>
        <Form.Item name="isEnabled" label="启用" valuePropName="checked"><Switch /></Form.Item>
        {!isNew && (
          <Form.Item label="图标">
            <Space>
              {icon ? <img src={icon} alt="图标" style={{ width: 48, height: 48, objectFit: 'cover', borderRadius: 6 }} /> : <Typography.Text type="secondary">未设置</Typography.Text>}
              <Button onClick={() => fileRef.current?.click()}>选择图片</Button>
              <input ref={fileRef} type="file" accept="image/png,image/jpeg" hidden onChange={(e) => {
                const f = e.target.files?.[0]; e.target.value = '';
                if (!f || !id) return;
                void act(async () => { const b = await compressImage(f); await prizeIconSet(id, bytesToBase64(b)); setIcon(`data:image/jpeg;base64,${bytesToBase64(b)}`); }, '图标已更新。');
              }} />
            </Space>
          </Form.Item>
        )}
      </Form>
    </Modal>
  );
}
