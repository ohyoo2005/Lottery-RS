import { useRef, useState } from 'react';
import { Alert, Button, Form, Input, type InputRef, List, Modal, Typography } from 'antd';
import { activityPoolAdd, participantUpsert } from '../api/prep';
import { cleanPhone, cleanStaffNo, cleanText, phoneRules, required, staffNoRules } from '../utils/validators';

interface Values { staffNo: string; name: string; department?: string; phone?: string }

interface Props {
  activityId: number;
  onClose: () => void;
  /** 每登记成功一人调用一次，供外层刷新人数。 */
  onAdded: () => void;
}

/** 临时来人登记（FR-04）：登记后直接进本活动名单池；可连续登记，扫码枪录工号后回车跳到姓名。 */
export default function RegisterModal({ activityId, onClose, onAdded }: Props) {
  const [form] = Form.useForm<Values>();
  const first = useRef<InputRef>(null);
  const second = useRef<InputRef>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [done, setDone] = useState<string[]>([]);

  const submit = async (v: Values) => {
    setBusy(true);
    setErr(null);
    let saved = false;
    try {
      const id = await participantUpsert({
        staffNo: v.staffNo.trim(), name: v.name.trim(), department: v.department?.trim() ?? '',
        phone: v.phone?.trim() || undefined, ptype: 0, weight: 1, tags: [], status: 0,
      });
      saved = true;
      await activityPoolAdd(activityId, [id]);
      setDone((d) => [`${v.staffNo.trim()} · ${v.name.trim()}`, ...d].slice(0, 50));
      form.resetFields();
      first.current?.focus();
      onAdded();
    } catch (e) {
      const why = e instanceof Error ? e.message : '请检查填写内容后重试。';
      setErr(saved
        ? `人员已保存到名单库，但没有加入本活动：${why} 请到“名单池”用“选择人员加入”。`
        : `${why} 如果此人早已在名单库里，请到“名单池”用“选择人员加入”。`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open title="临时来人登记" footer={null} onCancel={onClose} destroyOnClose>
      <Typography.Paragraph type="secondary">登记后直接加入本活动的名单。名单已经固定的轮次不受影响，从下一次“开始本轮”起参加。</Typography.Paragraph>
      {err && <Alert type="error" showIcon message={err} style={{ marginBottom: 12 }} />}
      <Form form={form} layout="vertical" onFinish={submit}>
        <Form.Item label="工号（可用扫码枪）" name="staffNo" rules={staffNoRules} normalize={cleanStaffNo}>
          <Input ref={first} autoFocus maxLength={32} autoComplete="off" onPressEnter={(e) => { e.preventDefault(); second.current?.focus(); }} />
        </Form.Item>
        <Form.Item label="姓名" name="name" rules={[required('姓名')]} normalize={cleanText}><Input ref={second} maxLength={50} autoComplete="off" /></Form.Item>
        <Form.Item label="部门" name="department" normalize={cleanText}><Input maxLength={50} autoComplete="off" /></Form.Item>
        <Form.Item label="手机号（可不填，加密保存）" name="phone" rules={phoneRules} normalize={cleanPhone}><Input type="tel" inputMode="numeric" placeholder="11 位大陆手机号" autoComplete="off" /></Form.Item>
        <Button type="primary" htmlType="submit" loading={busy} block>登记并加入本活动（回车）</Button>
      </Form>
      {done.length > 0 && (
        <List size="small" style={{ marginTop: 12 }} pagination={{ pageSize: 5, hideOnSinglePage: true }} header={<Typography.Text type="success">已登记并加入本活动：</Typography.Text>} dataSource={done}
          renderItem={(x) => <List.Item>{x}</List.Item>} />
      )}
    </Modal>
  );
}
