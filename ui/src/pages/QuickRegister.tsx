import { useRef, useState } from 'react';
import { Alert, Button, Card, Form, Input, type InputRef, List, Typography } from 'antd';
import { participantUpsert } from '../api/prep';

interface Values { staffNo: string; name: string; department?: string; phone?: string }

/** 现场登记（FR-04）：连续登记；扫码枪录入工号后回车跳到姓名，提交后光标回到工号。 */
export default function QuickRegister() {
  const [form] = Form.useForm<Values>();
  const first = useRef<InputRef>(null);
  const second = useRef<InputRef>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [done, setDone] = useState<string[]>([]);

  const submit = async (v: Values) => {
    setBusy(true);
    setErr(null);
    try {
      await participantUpsert({
        staffNo: v.staffNo.trim(), name: v.name.trim(), department: v.department?.trim() ?? '',
        phone: v.phone?.trim() || undefined, ptype: 0, weight: 1, tags: [], status: 0,
      });
      setDone((d) => [`${v.staffNo.trim()} · ${v.name.trim()}`, ...d].slice(0, 10));
      form.resetFields();
      first.current?.focus();
    } catch (e) {
      setErr(e instanceof Error ? e.message : '登记失败，请检查填写内容后重试。');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ maxWidth: 520 }}>
      {err && <Alert type="error" showIcon message={err} style={{ marginBottom: 12 }} />}
      <Card>
        <Form form={form} layout="vertical" size="large" onFinish={submit}>
          <Form.Item label="工号（可用扫码枪）" name="staffNo" rules={[{ required: true, message: '请输入或扫描工号' }]}>
            <Input ref={first} autoFocus onPressEnter={(e) => { e.preventDefault(); second.current?.focus(); }} />
          </Form.Item>
          <Form.Item label="姓名" name="name" rules={[{ required: true, message: '请输入姓名' }]}><Input ref={second} /></Form.Item>
          <Form.Item label="部门" name="department"><Input /></Form.Item>
          <Form.Item label="手机号（可不填，加密保存）" name="phone"><Input /></Form.Item>
          <Button type="primary" htmlType="submit" loading={busy} block>登记（回车）</Button>
        </Form>
      </Card>
      {done.length > 0 && (
        <List size="small" header={<Typography.Text type="secondary">本次最近登记</Typography.Text>} dataSource={done}
          renderItem={(x) => <List.Item>{x}</List.Item>} />
      )}
    </div>
  );
}
