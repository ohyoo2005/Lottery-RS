import { useRef, useState } from 'react';
import { Alert, Button, Card, Form, Input, type InputRef, List, Typography, message } from 'antd';
import { cleanPhone, cleanStaffNo, cleanText, phoneRules, required, staffNoRules } from '../utils/validators';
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
      setDone((d) => [`${v.staffNo.trim()} · ${v.name.trim()}`, ...d].slice(0, 50));
      message.success('添加成功，可在“名单管理”中查看。');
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
          <Form.Item label="工号（可用扫码枪）" name="staffNo" rules={staffNoRules} normalize={cleanStaffNo}>
            <Input ref={first} autoFocus maxLength={32} autoComplete="off" onPressEnter={(e) => { e.preventDefault(); second.current?.focus(); }} />
          </Form.Item>
          <Form.Item label="姓名" name="name" rules={[required('姓名')]} normalize={cleanText}><Input ref={second} maxLength={50} autoComplete="off" /></Form.Item>
          <Form.Item label="部门" name="department" normalize={cleanText}><Input maxLength={50} autoComplete="off" /></Form.Item>
          <Form.Item label="手机号（可不填，加密保存）" name="phone" rules={phoneRules} normalize={cleanPhone}><Input type="tel" inputMode="numeric" placeholder="11 位大陆手机号" autoComplete="off" /></Form.Item>
          <Button type="primary" htmlType="submit" loading={busy} block>登记（回车）</Button>
        </Form>
      </Card>
      {done.length > 0 && (
        <List size="small" pagination={{ pageSize: 10, hideOnSinglePage: true }} header={<Typography.Text type="secondary">本次最近登记</Typography.Text>} dataSource={done}
          renderItem={(x) => <List.Item>{x}</List.Item>} />
      )}
    </div>
  );
}
