import { useState } from 'react';
import { Alert, Button, Form, Input, Typography } from 'antd';
import { authChangePassword, type LoginResult } from '../api/client';
import { LIMITS } from '../gen/constants';

interface Props {
  token: string;
  onChanged: (r: LoginResult) => void;
}

/** 首次登录强制改密页；改密成功后后端会重建会话并返回新令牌。 */
export default function ChangePassword({ token, onChanged }: Props) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (v: { old: string; next: string }) => {
    setBusy(true);
    setError(null);
    try {
      onChanged(await authChangePassword(token, v.old, v.next));
    } catch (e) {
      setError(e instanceof Error ? e.message : '修改失败，请重试。');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ maxWidth: 400, margin: '10vh auto 0', padding: 24 }}>
      <Typography.Title level={4}>首次登录，请先修改密码</Typography.Title>
      <Typography.Paragraph type="secondary">
        新密码至少 {LIMITS.pwdMinLength} 位，且需同时包含字母和数字。
      </Typography.Paragraph>
      <Form layout="vertical" onFinish={submit} autoComplete="off">
        <Form.Item label="当前密码（初始密码）" name="old" rules={[{ required: true, message: '请输入当前密码' }]}>
          <Input.Password autoFocus maxLength={128} />
        </Form.Item>
        <Form.Item
          label="新密码"
          name="next"
          rules={[
            { required: true, message: '请输入新密码' },
            { min: LIMITS.pwdMinLength, message: `至少 ${LIMITS.pwdMinLength} 位` },
          ]}
        >
          <Input.Password maxLength={128} />
        </Form.Item>
        <Form.Item
          label="确认新密码"
          name="confirm"
          dependencies={['next']}
          rules={[
            { required: true, message: '请再次输入新密码' },
            ({ getFieldValue }) => ({
              validator: (_, value: string) =>
                !value || getFieldValue('next') === value
                  ? Promise.resolve()
                  : Promise.reject(new Error('两次输入的新密码不一致，请重新输入')),
            }),
          ]}
        >
          <Input.Password maxLength={128} />
        </Form.Item>
        {error && <Alert type="error" showIcon message={error} style={{ marginBottom: 16 }} />}
        <Button type="primary" htmlType="submit" block loading={busy}>
          修改密码并进入系统
        </Button>
      </Form>
    </div>
  );
}
