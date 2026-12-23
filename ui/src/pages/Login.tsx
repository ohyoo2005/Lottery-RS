import { useState } from 'react';
import { Alert, Button, Form, Input, Typography } from 'antd';
import { authLogin, type LoginResult } from '../api/client';
import { cleanUsername } from '../utils/validators';

interface Props {
  onLoggedIn: (r: LoginResult) => void;
}

export default function Login({ onLoggedIn }: Props) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (v: { username: string; password: string }) => {
    setBusy(true);
    setError(null);
    try {
      onLoggedIn(await authLogin(v.username.trim(), v.password));
    } catch (e) {
      // 后端文案已含“下一步怎么办”（红线 U1），直接展示；同一时刻只出现一条（红线 U2）
      setError(e instanceof Error ? e.message : '登录失败，请重试。');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ maxWidth: 360, margin: '12vh auto 0', padding: 24 }}>
      <Typography.Title level={3} style={{ textAlign: 'center' }}>
        企业年会抽奖系统
      </Typography.Title>
      <Form layout="vertical" onFinish={submit} autoComplete="off">
        <Form.Item label="用户名" name="username" rules={[{ required: true, message: '请输入用户名' }]} normalize={cleanUsername}>
          <Input autoFocus maxLength={32} />
        </Form.Item>
        <Form.Item label="密码" name="password" rules={[{ required: true, message: '请输入密码' }]}>
          <Input.Password maxLength={128} />
        </Form.Item>
        {error && <Alert type="error" showIcon message={error} style={{ marginBottom: 16 }} />}
        <Button type="primary" htmlType="submit" block loading={busy}>
          登录
        </Button>
      </Form>
    </div>
  );
}
