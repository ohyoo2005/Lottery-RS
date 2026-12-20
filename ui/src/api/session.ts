// 会话令牌只放内存：红线 T2 禁止写入 localStorage / sessionStorage。
// 刷新页面即登出，这是有意的取舍（现场电脑共用，宁可重登也不留令牌）。

let token: string | null = null;
let permissions: ReadonlySet<string> = new Set();

export function setSession(t: string, perms: readonly string[]): void {
  token = t;
  permissions = new Set(perms);
}

export function clearSession(): void {
  token = null;
  permissions = new Set();
}

export function getToken(): string | null {
  return token;
}

/** 按钮显隐用：`perms` 已由后端展开继承，这里只做集合判断。 */
export function can(perm: string): boolean {
  return permissions.has(perm);
}
