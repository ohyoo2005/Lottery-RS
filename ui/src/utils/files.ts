// 文件与二进制辅助：base64 编解码、浏览器端下载、读取用户选择的文件。

/** ArrayBuffer → base64（分块，避免大文件爆栈）。 */
export function bytesToBase64(buf: ArrayBuffer): string {
  const bytes = new Uint8Array(buf);
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

export function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export async function fileToBase64(file: File): Promise<string> {
  return bytesToBase64(await file.arrayBuffer());
}

/**
 * 导出文件：桌面端弹出系统“另存为”对话框并写盘（PV-22）；
 * 非 Tauri 环境（开发/测试）或原生保存不可用时，降级为浏览器下载，保证导出始终可用。
 */
export function downloadBase64(dataBase64: string, mime: string, fileName: string): void {
  void saveNative(dataBase64, fileName).then((done) => {
    if (!done) browserDownload(dataBase64, mime, fileName);
  });
}

async function saveNative(dataBase64: string, fileName: string): Promise<boolean> {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const r = await invoke<{ ok: boolean; data?: string | null }>('save_file', { fileName, dataBase64 });
    // ok 且 data 为 null = 用户取消保存，视为已处理（不再触发浏览器下载）
    return r.ok;
  } catch {
    return false;
  }
}

function browserDownload(dataBase64: string, mime: string, fileName: string): void {
  const blob = new Blob([base64ToBytes(dataBase64) as BlobPart], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** 文件名用的日期戳：20261220。 */
export function dateStamp(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}`;
}
