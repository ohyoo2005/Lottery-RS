import { Button, Result, Space } from 'antd';
import type { Me } from '../api/client';

interface Props {
  me: Me;
  keyringDegraded: boolean;
  onLogout: () => void;
}

/** M1 的“可登录的壳”：后续里程碑在此挂载 18 个管理页面（设计文档 §16.1）。 */
export default function Home({ me, keyringDegraded, onLogout }: Props) {
  return (
    <div>
      {keyringDegraded && (
        // 降级 D3：常驻黄条，提示修复系统凭据库
        <div style={{ background: '#fffbe6', borderBottom: '1px solid #ffe58f', padding: '8px 16px' }}>
          密钥保护已降级，请尽快修复系统凭据库，并确认已妥善保管恢复码。
        </div>
      )}
      <Result
        status="success"
        title={`欢迎，${me.user.displayName}`}
        subTitle={`角色：${me.user.roleCode} · 有效权限 ${me.permissions.length} 项 · 管理页面将在后续里程碑接入`}
        extra={
          <Space>
            <Button onClick={onLogout}>退出登录</Button>
          </Space>
        }
      />
    </div>
  );
}
