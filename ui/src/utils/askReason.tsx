import { Input, Modal, message } from 'antd';
import { cleanMultiline } from './validators';

interface Ask {
  title: string;
  okText?: string;
  danger?: boolean;
  onOk: (reason: string) => Promise<unknown>;
}

/** 需要填写理由的操作（作废、弃奖、补抽等）统一用这个弹窗：理由为空时不提交。 */
export function askReason({ title, okText = '确定', danger, onOk }: Ask) {
  let reason = '';
  Modal.confirm({
    title,
    content: <Input.TextArea rows={3} maxLength={200} placeholder="请填写理由（必填，200 字以内）" onChange={(e) => (reason = cleanMultiline(e.target.value))} />,
    okText,
    cancelText: '取消',
    okButtonProps: danger ? { danger: true } : undefined,
    onOk: async () => {
      if (!reason.trim()) {
        message.error('请填写理由后再确定。');
        return Promise.reject(new Error('empty'));
      }
      await onOk(reason);
    },
  });
}
