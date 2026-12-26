import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Checkbox, Form, Input, Modal, Popconfirm, Select, Space, Table, Tag, Typography, message } from 'antd';
import dayjs from 'dayjs';
import * as ad from '../api/admin';
import { PERMISSIONS, RESERVED_PERMISSIONS, PERMISSION_LABELS } from '../gen/constants';
import { can } from '../api/session';
import { showError } from '../utils/useAsync';
import { clientPager } from '../utils/pagination';
import { RE, cleanCode, cleanText, cleanUsername } from '../utils/validators';

/** 一次性密码展示：只显示这一次。 */
function showCred(title: string, c: ad.Cred, name: string) {
  Modal.info({
    title,
    width: 480,
    content: (
      <Space direction="vertical">
        <Typography.Text>账号「{name}」的初始密码（只显示这一次，请当面交给本人，首次登录必须改密）：</Typography.Text>
        <Typography.Text copyable strong style={{ fontSize: 20 }}>{c.initialPassword}</Typography.Text>
      </Space>
    ),
  });
}

/** 用户与角色管理：创建/停用/重置密码/删除，自定义角色与权限勾选。 */
export default function Users() {
  const [users, setUsers] = useState<ad.UserView[]>([]);
  const [roles, setRoles] = useState<ad.RoleView[]>([]);
  const [uForm, setUForm] = useState<{ id?: number; username: string; displayName: string; roleCode: string; status: number } | null>(null);
  const [rForm, setRForm] = useState<{ id?: number; code: string; name: string; permissions: string[]; remark: string; isSystem?: boolean } | null>(null);

  const load = useCallback(async () => {
    try {
      const [u, r] = await Promise.all([ad.userList(), ad.roleList()]);
      setUsers(u);
      setRoles(r);
    } catch (e) { showError(e); }
  }, []);
  useEffect(() => { void load(); }, [load]);

  const run = async (fn: () => Promise<void>) => { try { await fn(); await load(); } catch (e) { showError(e); } };

  const saveUser = () => run(async () => {
    const f = uForm; if (!f) return;
    if (!RE.username.test(f.username)) throw new Error('账号为 3–32 位字母、数字或下划线，请修改后保存。');
    if (!f.displayName.trim()) throw new Error('请填写姓名后保存。');
    if (f.id) { await ad.userUpdate(f.id, f.displayName, f.roleCode, f.status); message.success('已保存。'); }
    else { const c = await ad.userCreate(f.username, f.displayName, f.roleCode); showCred('用户已创建', c, f.username); }
    setUForm(null);
  });

  const saveRole = () => run(async () => {
    const f = rForm; if (!f) return;
    if (!RE.roleCode.test(f.code)) throw new Error('角色编码为 1–32 位小写字母、数字或下划线，请修改后保存。');
    if (!f.name.trim()) throw new Error('请填写角色名称后保存。');
    await ad.roleUpsert({ id: f.id, code: f.code, name: f.name, permissions: f.permissions, remark: f.remark });
    message.success('角色已保存，持有该角色的用户需重新登录后生效。');
    setRForm(null);
  });

  return (
    <Space direction="vertical" size={16} style={{ width: '100%' }}>
      <Card size="small" title="用户" extra={can('user:create') && <Button type="primary" size="small" onClick={() => setUForm({ username: '', displayName: '', roleCode: 'operator', status: 1 })}>新建用户</Button>}>
        <Table<ad.UserView> rowKey="id" size="small" pagination={clientPager('个账号')} dataSource={users}
          columns={[
            { title: '账号', dataIndex: 'username' },
            { title: '姓名', dataIndex: 'displayName' },
            { title: '角色', dataIndex: 'roleName' },
            { title: '状态', dataIndex: 'status', render: (v: number, r) => <Space><Tag color={v ? 'green' : 'default'}>{v ? '启用' : '停用'}</Tag>{r.mustChangePwd && <Tag color="orange">待改密</Tag>}</Space> },
            { title: '最近登录', dataIndex: 'lastLoginAt', render: (v: number | null) => (v ? dayjs(v).format('YYYY-MM-DD HH:mm') : '从未') },
            { title: '操作', render: (_: unknown, r) => (
              <Space>
                {can('user:edit') && <a onClick={() => setUForm({ id: r.id, username: r.username, displayName: r.displayName, roleCode: r.roleCode, status: r.status })}>编辑</a>}
                {can('user:reset') && <Popconfirm title="重置密码？" description="将生成新的随机初始密码，并使其现有登录失效。" okText="重置" cancelText="取消" onConfirm={() => run(async () => showCred('密码已重置', await ad.userResetPassword(r.id), r.username))}><a>重置密码</a></Popconfirm>}
                {can('user:delete') && <Popconfirm title="删除该账号？" description="仅从未操作过的账号可删除，否则请停用。" okText="删除" cancelText="取消" onConfirm={() => run(async () => { await ad.userDelete(r.id); message.success('已删除。'); })}><a style={{ color: '#cf1322' }}>删除</a></Popconfirm>}
              </Space>) },
          ]} />
      </Card>
      <Card size="small" title="角色" extra={can('role:manage') && <Button size="small" onClick={() => setRForm({ code: '', name: '', permissions: [], remark: '' })}>新建角色</Button>}>
        <Table<ad.RoleView> rowKey="id" size="small" pagination={clientPager('个角色')} dataSource={roles}
          columns={[
            { title: '名称', dataIndex: 'name', render: (v: string, r) => <>{v}{r.isSystem && <Tag style={{ marginLeft: 6 }}>内置</Tag>}</> },
            { title: '编码', dataIndex: 'code' },
            { title: '权限数', render: (_: unknown, r) => r.permissions.length },
            { title: '使用人数', dataIndex: 'userCount' },
            { title: '操作', render: (_: unknown, r) => (
              <Space>
                <a onClick={() => setRForm({ id: r.id, code: r.code, name: r.name, permissions: r.permissions, remark: r.remark, isSystem: r.isSystem })}>{r.isSystem || !can('role:manage') ? '查看' : '编辑'}</a>
                {can('role:manage') && !r.isSystem && <Popconfirm title="删除该角色？" okText="删除" cancelText="取消" onConfirm={() => run(async () => { await ad.roleDelete(r.id); message.success('已删除。'); })}><a style={{ color: '#cf1322' }}>删除</a></Popconfirm>}
              </Space>) },
          ]} />
      </Card>

      <Modal open={!!uForm} title={uForm?.id ? '编辑用户' : '新建用户'} okText="保存" cancelText="取消" onOk={() => void saveUser()} onCancel={() => setUForm(null)}>
        {uForm && (
          <Form layout="vertical">
            <Form.Item label="账号（3–32 位字母数字下划线）"><Input disabled={!!uForm.id} maxLength={32} autoComplete="off" value={uForm.username} onChange={(e) => setUForm({ ...uForm, username: cleanUsername(e.target.value) })} /></Form.Item>
            <Form.Item label="姓名"><Input value={uForm.displayName} maxLength={40} onChange={(e) => setUForm({ ...uForm, displayName: cleanText(e.target.value) })} /></Form.Item>
            <Form.Item label="角色"><Select value={uForm.roleCode} onChange={(v) => setUForm({ ...uForm, roleCode: v })} options={roles.map((r) => ({ value: r.code, label: r.name }))} /></Form.Item>
            {uForm.id && <Form.Item label="状态"><Select value={uForm.status} onChange={(v) => setUForm({ ...uForm, status: v })} options={[{ value: 1, label: '启用' }, { value: 0, label: '停用' }]} /></Form.Item>}
            {!uForm.id && <Alert type="info" showIcon message="创建后会显示一次性初始密码，首次登录必须改密。" />}
          </Form>
        )}
      </Modal>
      <Modal open={!!rForm} width={680} title={rForm?.isSystem ? '查看内置角色' : rForm?.id ? '编辑角色' : '新建角色'} okText="保存" cancelText="取消" okButtonProps={{ disabled: rForm?.isSystem || !can('role:manage') }} onOk={() => void saveRole()} onCancel={() => setRForm(null)}>
        {rForm && (
          <Form layout="vertical">
            <Space>
              <Form.Item label="编码（小写字母数字下划线）"><Input disabled={!!rForm.id} maxLength={32} value={rForm.code} onChange={(e) => setRForm({ ...rForm, code: cleanCode(e.target.value) })} /></Form.Item>
              <Form.Item label="名称"><Input disabled={rForm.isSystem} maxLength={40} value={rForm.name} onChange={(e) => setRForm({ ...rForm, name: cleanText(e.target.value) })} /></Form.Item>
            </Space>
            <Form.Item label="权限（敏感权限不会被页面级权限自动涵盖，需单独勾选）">
              <Checkbox.Group disabled={rForm.isSystem} value={rForm.permissions} onChange={(v) => setRForm({ ...rForm, permissions: v as string[] })} style={{ maxHeight: 320, overflow: 'auto', display: 'block' }}
                options={PERMISSIONS.filter((p) => !RESERVED_PERMISSIONS.includes(p)).map((p) => ({ value: p, label: `${PERMISSION_LABELS[p] ?? p}（${p}）` }))} />
            </Form.Item>
          </Form>
        )}
      </Modal>
    </Space>
  );
}
