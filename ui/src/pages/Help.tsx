import { useCallback, useEffect, useState } from 'react';
import SearchBox from '../components/SearchBox';
import { cleanText, required } from '../utils/validators';
import { Button, Card, Empty, Form, Input, InputNumber, Menu, Modal, Popconfirm, Space, Typography } from 'antd';
import { helpDelete, helpPage, helpUpsert, type HelpArticle } from '../api/prep';
import { can } from '../api/session';
import { act, showError } from '../utils/useAsync';

export default function Help() {
  const [items, setItems] = useState<HelpArticle[]>([]);
  const [keyword, setKeyword] = useState<string>();
  const [selId, setSelId] = useState<number>();
  const [editing, setEditing] = useState<HelpArticle | 'new' | null>(null);
  const load = useCallback(() => { helpPage(undefined, keyword).then((r) => { setItems(r); setSelId((p) => (r.some((a) => a.id === p) ? p : r[0]?.id)); }).catch(showError); }, [keyword]);
  useEffect(load, [load]);
  const cur = items.find((a) => a.id === selId);
  const cats = [...new Set(items.map((a) => a.category))];
  const edit = can('help:edit');

  return (
    <div style={{ display: 'flex', gap: 16 }}>
      <Card style={{ width: 280, alignSelf: 'flex-start', minHeight: 360 }} styles={{ body: { padding: 12 } }}>
        <SearchBox placeholder="搜索使用说明" style={{ width: '100%', marginBottom: 8 }} onSearch={setKeyword} />
        <Menu mode="inline" style={{ borderInlineEnd: 'none' }} selectedKeys={selId ? [String(selId)] : []} onClick={(e) => setSelId(Number(e.key))}
          items={cats.map((c) => ({ key: `c-${c}`, label: c, type: 'group' as const, children: items.filter((a) => a.category === c).map((a) => ({ key: String(a.id), label: a.title })) }))} />
        {edit && <Button block style={{ marginTop: 8 }} onClick={() => setEditing('new')}>新增文章</Button>}
      </Card>
      <Card style={{ flex: 1, minWidth: 0, alignSelf: 'flex-start', minHeight: 360 }}>
        {cur ? (
          <>
            <Space style={{ float: 'right' }}>
              {edit && <a onClick={() => setEditing(cur)}>编辑</a>}
              {edit && <Popconfirm title="删除该文章？" okText="删除" cancelText="取消" onConfirm={() => act(() => helpDelete(cur.id as number), '已删除。', load)}><a>删除</a></Popconfirm>}
            </Space>
            <Typography.Title level={4}>{cur.title}</Typography.Title>
            {/* 内容在后端入库前已用白名单清洗（防 XSS），此处只渲染清洗后的 HTML */}
            <div className="help-content" dangerouslySetInnerHTML={{ __html: cur.content }} />
          </>
        ) : <Empty description="暂无使用说明" />}
      </Card>
      {editing && <ArticleModal target={editing} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); load(); }} />}
    </div>
  );
}

function ArticleModal({ target, onClose, onSaved }: { target: HelpArticle | 'new'; onClose: () => void; onSaved: () => void }) {
  const [form] = Form.useForm();
  const isNew = target === 'new';
  return (
    <Modal open width={720} title={isNew ? '新增文章' : '编辑文章'} okText="保存" cancelText="取消" onCancel={onClose} destroyOnClose
      onOk={async () => { const v = await form.validateFields(); if (await act(() => helpUpsert({ id: isNew ? undefined : target.id, category: v.category, title: v.title, content: v.content ?? '', sortOrder: v.sortOrder ?? 0 }), '已保存。')) onSaved(); }}>
      <Form form={form} layout="vertical" initialValues={isNew ? { sortOrder: 0 } : target}>
        <Form.Item name="category" label="分类" rules={[required('分类')]} normalize={cleanText}><Input maxLength={30} /></Form.Item>
        <Form.Item name="title" label="标题" rules={[required('标题')]} normalize={cleanText}><Input maxLength={100} /></Form.Item>
        <Form.Item name="content" label="正文（支持 p / h2 / ul / ol / b / a / table 等基础 HTML，保存时自动清洗）"><Input.TextArea rows={10} maxLength={50000} showCount /></Form.Item>
        <Form.Item name="sortOrder" label="排序"><InputNumber min={0} max={9999} precision={0} /></Form.Item>
      </Form>
    </Modal>
  );
}
