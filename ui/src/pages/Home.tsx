import { Suspense, lazy, useEffect, useState } from 'react';
import { Alert, Button, Form, Input, Layout, Menu, Modal, Result, Space, Spin, Typography } from 'antd';
import { authLogin, authLogout, type Me } from '../api/client';
import { settingGet } from '../api/prep';
import { getToken, can, setSession } from '../api/session';
import { useIdle } from '../api/idle';
import { applyTheme } from '../api/theme';
const Activities = lazy(() => import('./Activities'));
const Dicts = lazy(() => import('./Dicts'));
const Audit = lazy(() => import('./Audit'));
const OpsPage = lazy(() => import('./Ops'));
const Records = lazy(() => import('./Records'));
const Lottery = lazy(() => import('./Lottery'));
const Help = lazy(() => import('./Help'));
const Participants = lazy(() => import('./Participants'));
const Prizes = lazy(() => import('./Prizes'));
const Sensitive = lazy(() => import('./Sensitive'));
const Settings = lazy(() => import('./Settings'));

interface Props {
  me: Me;
  keyringDegraded: boolean;
  onLogout: () => void;
}

interface Page {
  key: string;
  label: string;
  /** 进入页面所需权限；空表示登录即可。 */
  perm?: string;
  render: () => JSX.Element;
}

const PAGES: Page[] = [
  { key: 'participants', label: '名单管理', perm: 'participant:manage', render: () => <Participants /> },
  { key: 'prizes', label: '奖项管理', perm: 'prize:manage', render: () => <Prizes /> },
  { key: 'activities', label: '活动管理', perm: 'lottery:control', render: () => <Activities /> },
  { key: 'lottery', label: '抽奖控制台', perm: 'lottery:control', render: () => <Lottery /> },
  { key: 'records', label: '中奖核验', perm: 'record:view', render: () => <Records /> },
  { key: 'audit', label: '审计日志', perm: 'log:view', render: () => <Audit /> },
  { key: 'ops', label: '运维与备份', perm: 'ops:view', render: () => <OpsPage /> },
  { key: 'dicts', label: '字典管理', render: () => <Dicts /> },
  { key: 'sensitive', label: '敏感词', perm: 'sensitive:manage', render: () => <Sensitive /> },
  { key: 'settings', label: '系统设置', render: () => <Settings /> },
  { key: 'help', label: '使用说明', render: () => <Help /> },
];

/** 管理端外壳：按有效权限过滤菜单；空闲锁屏（PV-13）。 */
export default function Home({ me, keyringDegraded, onLogout }: Props) {
  const pages = PAGES.filter((p) => !p.perm || can(p.perm));
  const [key, setKey] = useState(pages[0]?.key ?? 'help');
  const [idleMinutes, setIdleMinutes] = useState(30);
  const [locked, setLocked] = useState(false);

  useEffect(() => {
    settingGet()
      .then((s) => {
        applyTheme(String(s['appearance.theme'] ?? 'festive'), String(s['appearance.primary_color'] ?? ''));
        setIdleMinutes(Number(s['security.idle_lock_minutes'] ?? 30));
      })
      .catch(() => undefined);
  }, []);

  useIdle(idleMinutes, () => setLocked(true), !locked);
  const cur = pages.find((p) => p.key === key);

  return (
    <Layout style={{ minHeight: '100vh' }}>
      <Layout.Sider theme="light" width={188} style={{ borderRight: '1px solid #f0f0f0' }}>
        <Typography.Title level={5} style={{ padding: '16px 16px 8px', margin: 0 }}>年会抽奖系统</Typography.Title>
        <Menu mode="inline" selectedKeys={[key]} onClick={(e) => setKey(e.key)} items={pages.map((p) => ({ key: p.key, label: p.label }))} />
      </Layout.Sider>
      <Layout>
        <Layout.Header style={{ background: 'transparent', padding: '0 24px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', borderBottom: '1px solid #f0f0f0' }}>
          <Typography.Text strong>{cur?.label}</Typography.Text>
          <Space>
            <Typography.Text type="secondary">{me.user.displayName}（{me.user.roleCode}）</Typography.Text>
            <Button size="small" onClick={onLogout}>退出登录</Button>
          </Space>
        </Layout.Header>
        {keyringDegraded && (
          <Alert banner type="warning" message="密钥保护已降级，请尽快修复系统凭据库，并确认已妥善保管恢复码。" />
        )}
        <Layout.Content style={{ padding: 24 }}>
          {cur ? <Suspense fallback={<Spin style={{ display: 'block', margin: '20vh auto' }} />}>{cur.render()}</Suspense> : <Result status="403" title="没有可用的页面" subTitle="当前账号没有任何页面权限，请联系管理员开通。" />}
        </Layout.Content>
      </Layout>
      {locked && <LockScreen username={me.user.username} onUnlocked={() => setLocked(false)} onLogout={onLogout} />}
    </Layout>
  );
}

/** 空闲锁屏：覆盖界面但保留页面状态；输入当前账号密码后换发新会话并登出旧会话。 */
function LockScreen({ username, onUnlocked, onLogout }: { username: string; onUnlocked: () => void; onLogout: () => void }) {
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async (v: { password: string }) => {
    setBusy(true);
    setErr(null);
    try {
      const old = getToken();
      const r = await authLogin(username, v.password);
      setSession(r.token, r.permissions);
      if (old) await authLogout(old).catch(() => undefined);
      onUnlocked();
    } catch (e) {
      setErr(e instanceof Error ? e.message : '解锁失败，请重试。');
    } finally { setBusy(false); }
  };
  return (
    <Modal open closable={false} maskClosable={false} keyboard={false} footer={null} title="已锁屏" zIndex={2000}
      styles={{ mask: { backdropFilter: 'blur(8px)', background: 'rgba(255,255,255,0.9)' } }}>
      <Typography.Paragraph>因长时间未操作，界面已锁定。请输入账号「{username}」的密码解锁。</Typography.Paragraph>
      {err && <Alert type="error" showIcon message={err} style={{ marginBottom: 12 }} />}
      <Form layout="vertical" onFinish={submit}>
        <Form.Item name="password" rules={[{ required: true, message: '请输入密码' }]}><Input.Password autoFocus autoComplete="current-password" /></Form.Item>
        <Space>
          <Button type="primary" htmlType="submit" loading={busy}>解锁</Button>
          <Button onClick={onLogout}>退出登录</Button>
        </Space>
      </Form>
    </Modal>
  );
}
