// 统一响应包络（设计文档 §10.1）与解包。
export interface ApiOk<T> {
  ok: true;
  data: T;
}
export interface ApiErr {
  ok: false;
  code: string;
  msg: string;
  detail: unknown;
}
export type ApiResponse<T> = ApiOk<T> | ApiErr;

/** 业务错误：msg 已是“发生了什么 + 下一步怎么办”的中文句子（红线 U1）。 */
export class ApiError extends Error {
  readonly code: string;
  readonly detail: unknown;
  constructor(code: string, msg: string, detail: unknown) {
    super(msg);
    this.name = 'ApiError';
    this.code = code;
    this.detail = detail;
  }
}

export function unwrap<T>(res: ApiResponse<T>): T {
  if (res.ok) return res.data;
  throw new ApiError(res.code, res.msg, res.detail);
}
