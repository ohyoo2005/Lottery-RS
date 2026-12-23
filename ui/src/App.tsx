import { Suspense, lazy, useCallback, useEffect, useState } from 'react';
import { Result, Spin } from 'antd';
import { appBootInfo, authLogout, type BootInfo, type LoginResult, type Me } from './api/client';
import { clearSession, getToken, setSession } from './api/session';
import ChangePassword from './pages/ChangePassword';
import FirstRunNotice from './pages/FirstRunNotice';
import Home from './pages/Home';
import Login from './pages/Login';
import Recovery from './pages/Recovery';
import CloseConfirm from './components/CloseConfirm';

const Display = lazy(() => import('./pages/Display'));

/** 启动流程：读取启动信息 → (首次运行凭据) → (恢复码) → 登录 → (强制改密) → 主页。 */
export default function App() {
  // 大屏/预览窗口：不走登录流程，数据由管理端事件推送
  if (window.location.hash.startsWith('#/display') || window.location.hash.startsWith('#/preview')) {
    return <Suspense fallback={<Spin style={{ display: 'block', margin: '30vh auto' }} />}><Display /></Suspense>;
  }
  return (
    <>
      <CloseConfirm />
      <Main />
    </>
  );
}

function Main() {
  const [boot, setBoot] = useState<BootInfo | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const [me, setMe] = useState<Me | null>(null);

  const refreshBoot = useCallback(() => {
    appBootInfo()
      .then(setBoot)
      .catch((e: unknown) =>
        setBootError(e instanceof Error ? e.message : '后端连接失败，请重启应用。'),
      );
  }, []);

  useEffect(refreshBoot, [refreshBoot]);

  const onAuthed = (r: LoginResult) => {
    setSession(r.token, r.permissions);
    setMe({ user: r.user, permissions: r.permissions });
  };

  const logout = async () => {
    const t = getToken();
    clearSession();
    setMe(null);
    if (t) await authLogout(t).catch(() => undefined);
  };

  if (bootError) return <Result status="error" title="后端连接失败" subTitle={bootError} />;
  if (!boot) return <Spin style={{ display: 'block', margin: '30vh auto' }} />;

  if (boot.firstRun) return <FirstRunNotice info={boot.firstRun} onAcked={refreshBoot} />;
  if (boot.needRecovery) return <Recovery onRecovered={refreshBoot} />;

  if (!me) return <Login onLoggedIn={onAuthed} />;
  if (me.user.mustChangePwd) {
    return <ChangePassword token={getToken() ?? ''} onChanged={onAuthed} />;
  }
  return <Home me={me} keyringDegraded={boot.keyringDegraded} onLogout={logout} />;
}
