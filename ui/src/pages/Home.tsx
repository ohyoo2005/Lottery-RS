import { Suspense, lazy, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { privacyAccept, privacyStatus } from '../api/m5';
import { sysAlerts, sysAlertsClear, sysRecoverNote, type RecoverNote } from '../api/ops';
import { Alert, Button, Form, Input, Layout, Menu, Modal, message, Result, Space, Spin, Typography } from 'antd';
import { authLogin, authLogout, type Me } from '../api/client';
import { settingGet } from '../api/prep';
import { getToken, can, setSession } from '../api/session';
import { useIdle } from '../api/idle';
import { toggleFullscreen, windowMinimize } from '../api/shell';
import ErrorBoundary from '../components/ErrorBoundary';
import { showError } from '../utils/useAsync';
import AuditOutlined from '@ant-design/icons/es/icons/AuditOutlined';
import BookOutlined from '@ant-design/icons/es/icons/BookOutlined';
import CompassOutlined from '@ant-design/icons/es/icons/CompassOutlined';
import ControlOutlined from '@ant-design/icons/es/icons/ControlOutlined';
import DashboardOutlined from '@ant-design/icons/es/icons/DashboardOutlined';
import FullscreenOutlined from '@ant-design/icons/es/icons/FullscreenOutlined';
import GiftOutlined from '@ant-design/icons/es/icons/GiftOutlined';
import HistoryOutlined from '@ant-design/icons/es/icons/HistoryOutlined';
import ImportOutlined from '@ant-design/icons/es/icons/ImportOutlined';
import LogoutOutlined from '@ant-design/icons/es/icons/LogoutOutlined';
import MenuFoldOutlined from '@ant-design/icons/es/icons/MenuFoldOutlined';
import MenuUnfoldOutlined from '@ant-design/icons/es/icons/MenuUnfoldOutlined';
import MinusOutlined from '@ant-design/icons/es/icons/MinusOutlined';
import QuestionCircleOutlined from '@ant-design/icons/es/icons/QuestionCircleOutlined';
import SettingOutlined from '@ant-design/icons/es/icons/SettingOutlined';
import StopOutlined from '@ant-design/icons/es/icons/StopOutlined';
import TeamOutlined from '@ant-design/icons/es/icons/TeamOutlined';
import ToolOutlined from '@ant-design/icons/es/icons/ToolOutlined';
import TrophyOutlined from '@ant-design/icons/es/icons/TrophyOutlined';
import UserAddOutlined from '@ant-design/icons/es/icons/UserAddOutlined';
import UserSwitchOutlined from '@ant-design/icons/es/icons/UserSwitchOutlined';
import CalendarOutlined from '@ant-design/icons/es/icons/CalendarOutlined';
import { applyTheme } from '../api/theme';
const Wizard = lazy(() => import('./Wizard'));
const Dashboard = lazy(() => import('./Dashboard'));
const History = lazy(() => import('./History'));
const QuickRegister = lazy(() => import('./QuickRegister'));
const Activities = lazy(() => import('./Activities'));
const Dicts = lazy(() => import('./Dicts'));
const Audit = lazy(() => import('./Audit'));
const OpsPage = lazy(() => import('./Ops'));
const Records = lazy(() => import('./Records'));
const Users = lazy(() => import('./Users'));
const Migrate = lazy(() => import('./Migrate'));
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
  icon: JSX.Element;
  /** 进入页面所需权限；空表示登录即可。 */
  perm?: string;
  render: () => JSX.Element;
}

const PAGES: Page[] = [
  { key: 'wizard', icon: <CompassOutlined />, label: '抽奖配置', perm: 'lottery:control', render: () => <Wizard /> },
  { key: 'participants', icon: <TeamOutlined />, label: '名单管理', perm: 'participant:manage', render: () => <Participants /> },
  { key: 'quick', icon: <UserAddOutlined />, label: '现场登记', perm: 'participant:manage', render: () => <QuickRegister /> },
  { key: 'prizes', icon: <GiftOutlined />, label: '奖项管理', perm: 'prize:manage', render: () => <Prizes /> },
  { key: 'activities', icon: <CalendarOutlined />, label: '活动管理', perm: 'lottery:control', render: () => <Activities /> },
  { key: 'lottery', icon: <ControlOutlined />, label: '抽奖控制台', perm: 'lottery:control', render: () => <Lottery /> },
  { key: 'records', icon: <TrophyOutlined />, label: '中奖核验', perm: 'record:view', render: () => <Records /> },
  { key: 'history', icon: <HistoryOutlined />, label: '抽奖回看', perm: 'record:view', render: () => <History /> },
  { key: 'audit', icon: <AuditOutlined />, label: '审计日志', perm: 'log:view', render: () => <Audit /> },
  { key: 'ops', icon: <ToolOutlined />, label: '运维与备份', perm: 'ops:view', render: () => <OpsPage /> },
  { key: 'users', icon: <UserSwitchOutlined />, label: '用户与角色', perm: 'user:manage', render: () => <Users /> },
  { key: 'migrate', icon: <ImportOutlined />, label: '旧系统迁移', perm: 'migrate:run', render: () => <Migrate /> },
  { key: 'dicts', icon: <BookOutlined />, label: '字典管理', render: () => <Dicts /> },
  { key: 'sensitive', icon: <StopOutlined />, label: '敏感词', perm: 'sensitive:manage', render: () => <Sensitive /> },
  { key: 'settings', icon: <SettingOutlined />, label: '系统设置', render: () => <Settings /> },
  { key: 'help', icon: <QuestionCircleOutlined />, label: '使用说明', render: () => <Help /> },
];

/** 管理端外壳：按有效权限过滤菜单；空闲锁屏（PV-13）。 */
export default function Home({ me, keyringDegraded, onLogout }: Props) {
  const pages = PAGES.filter((p) => !p.perm || can(p.perm));
  const [key, setKey] = useState('home');
  const [collapsed, setCollapsed] = useState(false);
  const [idleMinutes, setIdleMinutes] = useState(30);
  const [locked, setLocked] = useState(false);
  const [needPrivacy, setNeedPrivacy] = useState(false);
  const [degraded, setDegraded] = useState<string | null>(null);
  const [recovered, setRecovered] = useState<RecoverNote | null>(null);

  useEffect(() => {
    sysAlerts().then((a) => a.length > 0 && setDegraded(a.join('；')))
      .catch(() => setDegraded('没能读取系统状态提醒，请到“运维与备份”点“重新检查”确认数据与备份是否正常。'));
    // 数据库损坏后自动恢复过：必须让使用者知道现在看到的是哪份数据
    if (can('ops:view')) sysRecoverNote().then(setRecovered).catch(showError);
    privacyStatus().then((t) => setNeedPrivacy(t == null)).catch(() => undefined);
    // D10：后台自动备份失败等降级事件
    const off = listen<{ msg: string }>('system://degraded', (e) => setDegraded(e.payload.msg));
    return () => void off.then((f) => f());
  }, []);

  useEffect(() => {
    settingGet()
      .then((s) => {
        applyTheme(String(s['appearance.theme'] ?? 'festive'), String(s['appearance.primary_color'] ?? ''));
        setIdleMinutes(Number(s['security.idle_lock_minutes'] ?? 30));
      })
      .catch(() => void message.warning('系统设置没有读取成功，主题和锁屏时间暂用默认值。'));
  }, []);

  useIdle(idleMinutes, () => setLocked(true), !locked);
  useEffect(() => {
    const f11 = (e: KeyboardEvent) => {
      if (e.key !== 'F11') return;
      e.preventDefault();
      void toggleFullscreen().catch(showError);
    };
    window.addEventListener('keydown', f11);
    return () => window.removeEventListener('keydown', f11);
  }, []);
  const home: Page = { key: 'home', icon: <DashboardOutlined />, label: '首页', render: () => <Dashboard entries={pages} onOpen={setKey} /> };
  const menu = [home, ...pages];
  const cur = menu.find((p) => p.key === key);

  return (
    <Layout style={{ minHeight: '100vh' }}>
      <Layout.Sider theme="light" width={188} collapsedWidth={0} collapsed={collapsed} trigger={null} style={{ borderRight: collapsed ? undefined : '1px solid #f0f0f0', overflow: 'hidden' }}>
        <Typography.Title level={5} style={{ padding: '16px 16px 8px', margin: 0 }}>年会抽奖系统</Typography.Title>
        <Menu mode="inline" selectedKeys={[key]} onClick={(e) => setKey(e.key)} items={menu.map((p) => ({ key: p.key, label: p.label, icon: p.icon }))} />
      </Layout.Sider>
      <Layout>
        <Layout.Header style={{ background: 'transparent', padding: '0 24px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', borderBottom: '1px solid #f0f0f0' }}>
          <Space>
            <Button size="small" aria-label={collapsed ? '展开菜单' : '收起菜单'} icon={collapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />} onClick={() => setCollapsed(!collapsed)}>{collapsed ? '展开菜单' : '收起菜单'}</Button>
            <Typography.Text strong>{cur?.label}</Typography.Text>
          </Space>
          <Space>
            <Typography.Text type="secondary">{me.user.displayName}（{me.user.roleCode}）</Typography.Text>
            <Button size="small" icon={<MinusOutlined />} onClick={() => void windowMinimize().catch(showError)}>最小化</Button>
            <Button size="small" icon={<FullscreenOutlined />} onClick={() => void toggleFullscreen().catch(showError)}>全屏</Button>
            <Button size="small" icon={<LogoutOutlined />} onClick={onLogout}>退出登录</Button>
          </Space>
        </Layout.Header>
        {keyringDegraded && (
          <Alert banner type="warning" message="密钥保护已降级，请尽快修复系统凭据库，并确认已妥善保管恢复码。" />
        )}
        {degraded && <Alert banner closable type="error" message={degraded} onClose={() => { setDegraded(null); void sysAlertsClear().catch(showError); }} />}
        <Layout.Content style={{ padding: 24 }}>
          {cur ? (
            <ErrorBoundary key={cur.key} onHome={() => setKey('home')}>
              <Suspense fallback={<Spin style={{ display: 'block', margin: '20vh auto' }} />}>{cur.render()}</Suspense>
            </ErrorBoundary>
          ) : <Result status="403" title="没有可用的页面" subTitle="当前账号没有任何页面权限，请联系管理员开通。" />}
        </Layout.Content>
      </Layout>
      {needPrivacy && !locked && (
        <Modal open closable={false} maskClosable={false} keyboard={false} title="隐私声明" okText="我已阅读并知晓" cancelButtonProps={{ style: { display: 'none' } }}
          onOk={() => privacyAccept().then(() => setNeedPrivacy(false)).catch(showError)}>
          <Typography.Paragraph>本系统仅收集抽奖必需的信息（姓名、部门、工号、手机号、头像），手机号可不填。</Typography.Paragraph>
          <Typography.Paragraph>所有数据只保存在本机，不会上传到任何服务器；手机号加密存储，界面与日志只显示掩码。</Typography.Paragraph>
          <Typography.Paragraph>如需删除个人信息，可在“名单管理”中对人员执行“清除个人信息”，或在“运维与备份”中按活动保留期批量清除。</Typography.Paragraph>
        </Modal>
      )}
      {recovered && !needPrivacy && !locked && (
        <Modal open closable={false} maskClosable={false} keyboard={false} title="数据库曾损坏，请先核对数据" okText="我已知晓" cancelButtonProps={{ style: { display: 'none' } }} onOk={() => setRecovered(null)}>
          <Typography.Paragraph>损坏的文件已另存为 {recovered.quarantined || '（文件缺失）'}，没有删除。</Typography.Paragraph>
          <Typography.Paragraph strong>{recovered.restoredFrom
            ? `现在使用的是备份 ${recovered.restoredFrom} 的数据，备份之后的改动不在其中。开奖前请到“名单管理”“中奖核验”核对。`
            : '没有可用的备份，现在是一个全新的空数据库。请到“运维与备份”从其他位置的备份恢复，再继续使用。'}</Typography.Paragraph>
        </Modal>
      )}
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
        <Form.Item name="password" rules={[{ required: true, message: '请输入密码' }]}><Input.Password autoFocus maxLength={128} autoComplete="current-password" /></Form.Item>
        <Space>
          <Button type="primary" htmlType="submit" loading={busy}>解锁</Button>
          <Button onClick={onLogout}>退出登录</Button>
        </Space>
      </Form>
    </Modal>
  );
}
