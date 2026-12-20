import { useState } from 'react';
import { Alert, Button, Typography } from 'antd';
import { appAckFirstRun, type FirstRun } from '../api/client';

interface Props {
  info: FirstRun;
  onAcked: () => void;
}

/**
 * 首次运行一次性展示：初始管理员密码 + 恢复码。
 * 这两样只在内存中，确认前刷新页面仍可再次读取；点“我已保存”后后端清除，之后无法再查看。
 */
export default function FirstRunNotice({ info, onAcked }: Props) {
  const [error, setError] = useState<string | null>(null);

  const ack = async () => {
    try {
      await appAckFirstRun();
      onAcked();
    } catch (e) {
      setError(e instanceof Error ? e.message : '确认失败，请重试。');
    }
  };

  return (
    <div style={{ maxWidth: 520, margin: '8vh auto 0', padding: 24 }}>
      <Typography.Title level={4}>请抄录并妥善保管以下信息</Typography.Title>
      <Alert
        type="warning"
        showIcon
        style={{ marginBottom: 16 }}
        message="这些信息只显示一次。丢失恢复码后，更换电脑或重装系统将无法解密已保存的手机号。"
      />
      {info.initialPassword && (
        <Typography.Paragraph>
          管理员账号：<Typography.Text code>{info.username ?? 'admin'}</Typography.Text>
          <br />
          初始密码：<Typography.Text code copyable>{info.initialPassword}</Typography.Text>
          <br />
          <Typography.Text type="secondary">首次登录后会要求立即修改。</Typography.Text>
        </Typography.Paragraph>
      )}
      {info.recoveryCode && (
        <Typography.Paragraph>
          恢复码：<Typography.Text code copyable>{info.recoveryCode}</Typography.Text>
          <br />
          <Typography.Text type="secondary">
            建议抄写在纸上，与电脑分开存放。
          </Typography.Text>
        </Typography.Paragraph>
      )}
      {error && <Alert type="error" showIcon message={error} style={{ marginBottom: 16 }} />}
      <Button type="primary" onClick={ack}>
        我已保存，继续
      </Button>
    </div>
  );
}
