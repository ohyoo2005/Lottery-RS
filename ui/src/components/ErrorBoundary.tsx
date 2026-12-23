import { Component, type ErrorInfo, type ReactNode } from 'react';
import { Button, Result, Space } from 'antd';
import { reportError } from '../utils/errors';

interface Props { children: ReactNode; onHome?: () => void }
interface State { incident: string | null }

/** 页面渲染出错时兜底：安抚用户、给出错误编号与下一步，同时记录现场。 */
export default class ErrorBoundary extends Component<Props, State> {
  state: State = { incident: null };

  static getDerivedStateFromError(): Partial<State> {
    return {};
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    const where = (info.componentStack ?? '').split('\n').slice(0, 6).join(' ');
    const e = new Error(`${error.name}: ${error.message} @ ${where}`);
    e.stack = error.stack;
    this.setState({ incident: reportError('render', e) });
  }

  render(): ReactNode {
    const { incident } = this.state;
    if (incident === null) return this.props.children;
    return (
      <Result
        status="warning"
        title="这个页面暂时出了点问题"
        subTitle={`别担心，已经确认的抽奖结果和数据都保存在本机数据库里。请重新加载后继续；如果反复出现，请把错误编号 ${incident} 和“运维与备份”里导出的诊断包交给维护人员。`}
        extra={(
          <Space>
            {this.props.onHome && <Button onClick={() => { this.setState({ incident: null }); this.props.onHome?.(); }}>返回首页</Button>}
            <Button type="primary" onClick={() => window.location.reload()}>重新加载</Button>
          </Space>
        )}
      />
    );
  }
}
