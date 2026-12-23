import { Alert, Form, Input, Modal, Radio, message } from 'antd';
import { dataReset } from '../api/ops';
import { showError } from '../utils/useAsync';
import { cleanMultiline, cleanUsername, required } from '../utils/validators';

interface Values { scope: 'business' | 'all'; reason: string; confirm: string; username: string; password: string }

/** 数据重置：理由 + 确认词 + 管理员账号密码（后端校验密码，前端只负责收集）。 */
export default function DataResetModal({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
  const [form] = Form.useForm<Values>();
  const submit = async () => {
    const v = await form.validateFields();
    try {
      await dataReset(v.scope, v.confirm, v.reason, { username: v.username, password: v.password });
      message.success('已重置。重置前的数据保存在“备份列表”里。');
      onDone();
    } catch (e) {
      form.setFieldValue('password', '');
      showError(e);
    }
  };
  return (
    <Modal open width={520} title="数据重置" okText="重置" okButtonProps={{ danger: true }} cancelText="取消" onOk={() => submit()} onCancel={onClose} destroyOnClose>
      <Alert type="error" showIcon style={{ marginBottom: 12 }} message="重置会清空数据（审计日志不会被清除）。系统会先自动备份。" />
      <Form form={form} layout="vertical" initialValues={{ scope: 'business' }} autoComplete="off">
        <Form.Item name="scope" label="范围">
          <Radio.Group>
            <Radio value="business">仅业务数据（活动/轮次/中奖记录，保留名单与奖项库）</Radio>
            <Radio value="all">全部（含名单库与奖项库）</Radio>
          </Radio.Group>
        </Form.Item>
        <Form.Item name="reason" label="重置理由" rules={[required('重置理由')]} normalize={cleanMultiline}><Input.TextArea rows={2} maxLength={200} showCount /></Form.Item>
        <Form.Item name="confirm" label="请输入 RESET 以确认" rules={[{ required: true, message: '请输入 RESET' }, { pattern: /^RESET$/, message: '请输入大写的 RESET' }]}><Input maxLength={5} /></Form.Item>
        <Form.Item name="username" label="管理员账号" rules={[required('管理员账号')]} normalize={cleanUsername}><Input maxLength={32} autoComplete="off" /></Form.Item>
        <Form.Item name="password" label="管理员密码" rules={[{ required: true, message: '请输入管理员密码' }]}><Input.Password maxLength={128} autoComplete="new-password" /></Form.Item>
      </Form>
    </Modal>
  );
}
