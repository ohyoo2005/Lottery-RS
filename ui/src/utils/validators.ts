// 输入限制：输入框里先过滤（normalize），提交时再校验（rules）。后端用同样口径复核，不信任前端。

export const RE = {
  staffNo: /^[A-Za-z0-9_.-]{1,32}$/,
  phone: /^1[3-9]\d{9}$/,
  username: /^[A-Za-z0-9_]{3,32}$/,
  roleCode: /^[a-z0-9_]{1,32}$/,
  dictType: /^[a-z0-9_]{1,32}$/,
  dictCode: /^[A-Za-z0-9_-]{1,32}$/,
  base64: /^[A-Za-z0-9+/]{8,128}={0,2}$/,
};

/** 与 core::roster::FORBIDDEN_TEXT_CHARS 一致。 */
const FORBIDDEN = /[<>;"`\\{}=\p{Cc}]/gu;
/** 多行文字（理由、说明）只挡尖括号与换行、制表以外的控制字符。 */
const FORBIDDEN_MULTI = /[<>]|(?![\n\r\t])\p{Cc}/gu;

export const cleanText = (v: string | undefined) => (v ?? '').replace(FORBIDDEN, '');
export const cleanMultiline = (v: string | undefined) => (v ?? '').replace(FORBIDDEN_MULTI, '');
export const cleanStaffNo = (v: string | undefined) => (v ?? '').replace(/[^A-Za-z0-9_.-]/g, '').slice(0, 32);
export const cleanUsername = (v: string | undefined) => (v ?? '').replace(/[^A-Za-z0-9_]/g, '').slice(0, 32);
export const cleanCode = (v: string | undefined) => (v ?? '').toLowerCase().replace(/[^a-z0-9_]/g, '').slice(0, 32);
export const cleanDictCode = (v: string | undefined) => (v ?? '').replace(/[^A-Za-z0-9_-]/g, '').slice(0, 32);
/** 确认码：大写字母与数字（旧系统迁移的确认码长度不一，故只限字符集与上限）。 */
export const cleanClaimCode = (v: string | undefined) => (v ?? '').toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 32);
export const cleanDigits = (v: string | undefined, max: number) => (v ?? '').replace(/\D/g, '').slice(0, max);

/** 手机号：只留数字，去掉 +86 前缀，最多 11 位。 */
export function cleanPhone(v: string | undefined): string {
  let d = (v ?? '').replace(/\D/g, '');
  if (d.length === 13 && d.startsWith('86')) d = d.slice(2);
  return d.slice(0, 11);
}

export const required = (label: string) => ({ required: true, whitespace: true, message: `请填写${label}` });
export const staffNoRules = [required('工号'), { pattern: RE.staffNo, message: '工号只能用字母、数字和 _ - .，最长 32 位' }];
export const phoneRules = [{ pattern: RE.phone, message: '请输入 1 开头的 11 位大陆手机号' }];
export const usernameRules = [required('账号'), { pattern: RE.username, message: '账号为 3–32 位字母、数字或下划线' }];
export const tagRules = [{
  validator: (_: unknown, v: string[] | undefined) =>
    (v ?? []).length > 10 || (v ?? []).some((t) => t.length > 20 || t !== cleanText(t))
      ? Promise.reject(new Error('标签最多 10 个，每个不超过 20 字，且不能含 < > ; " = 等符号'))
      : Promise.resolve(),
}];
