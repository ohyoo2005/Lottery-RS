import { useState } from 'react';
import { Alert, Button, Form, Input, Typography } from 'antd';
import { keyRecover } from '../api/client';

interface Props {
  onRecovered: () => void;
}

/** 系统凭据库里找不到主密钥（换电脑/重装/凭据被清）时，用恢复码找回（E5003 流程）。 */
export default function Recovery({ onRecovered }: Props) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (v: { code: string }) => {
    setBusy(true);
    setError(null);
    try {
      await keyRecover(v.code);
      onRecovered();
    } catch (e) {
      setError(e instanceof Error ? e.message : '恢复失败，请重试。');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ maxWidth: 440, margin: '12vh auto 0', padding: 24 }}>
      <Typography.Title level={4}>需要输入恢复码</Typography.Title>
      <Typography.Paragraph type="secondary">
        系统找不到数据加密密钥。请输入首次启动时抄录的恢复码，以继续使用已保存的手机号等加密数据。
      </Typography.Paragraph>
      <Form layout="vertical" onFinish={submit} autoComplete="off">
        <Form.Item label="恢复码" name="code" rules={[{ required: true, message: '请输入恢复码' }]} normalize={(v: string) => v.toUpperCase().replace(/[^A-Z0-9 -]/g, '')}>
          <Input autoFocus maxLength={64} placeholder="32 位字母和数字，空格与连字符会被忽略" />
        </Form.Item>
        {error && <Alert type="error" showIcon message={error} style={{ marginBottom: 16 }} />}
        <Button type="primary" htmlType="submit" block loading={busy}>
          恢复
        </Button>
      </Form>
    </div>
  );
}
