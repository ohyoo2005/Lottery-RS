import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Button, Modal, Typography } from 'antd';
import { appExit, windowToTray } from '../api/shell';
import { showError } from '../utils/useAsync';

/** 点“X”时先问一句：最小化到托盘还是退出。连续快速点两次 X 会直接退出（后端兜底）。 */
export default function CloseConfirm() {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const off = listen('window://close-requested', () => setOpen(true));
    return () => void off.then((f) => f());
  }, []);
  return (
    <Modal open={open} title="要关闭抽奖系统吗？" zIndex={3000} onCancel={() => setOpen(false)}
      footer={[
        <Button key="c" onClick={() => setOpen(false)}>取消</Button>,
        <Button key="m" type="primary" onClick={() => { setOpen(false); void windowToTray().catch(showError); }}>最小化到托盘</Button>,
        <Button key="x" danger onClick={() => void appExit().catch(showError)}>退出软件</Button>,
      ]}>
      <Typography.Paragraph>已确认的抽奖结果都保存在本机，退出不会丢失。最小化后点击任务栏右下角的托盘图标即可回到系统。</Typography.Paragraph>
    </Modal>
  );
}
