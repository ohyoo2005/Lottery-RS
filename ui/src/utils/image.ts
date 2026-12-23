// 图片压缩：头像/奖项图标 ≤ 64KB（设计文档 FR-03，后端只做边界校验）。

export const MAX_IMAGE_BYTES = 64 * 1024;

/** 读取并压缩为 JPEG：最长边缩到 256px，质量逐级下降直到 ≤ 60KB。 */
export async function compressImage(file: File): Promise<ArrayBuffer> {
  if (!file.type.startsWith('image/')) throw new Error('请选择图片文件（JPG 或 PNG）。');
  const bmp = await createImageBitmap(file).catch(() => {
    throw new Error('图片已损坏或格式不支持，请更换图片后重试。');
  });
  const scale = Math.min(1, 256 / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * scale));
  const h = Math.max(1, Math.round(bmp.height * scale));
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('当前环境不支持图片处理，请重启应用后重试。');
  ctx.fillStyle = '#fff';
  ctx.fillRect(0, 0, w, h);
  ctx.drawImage(bmp, 0, 0, w, h);
  for (const q of [0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3]) {
    const blob = await new Promise<Blob | null>((res) => canvas.toBlob(res, 'image/jpeg', q));
    if (blob && blob.size <= 60 * 1024) return blob.arrayBuffer();
  }
  throw new Error('图片过大，压缩后仍超过 64KB，请更换更小的图片。');
}

/** 与后端一致的单个音频上限。 */
export const MAX_AUDIO_BYTES = 3 * 1024 * 1024;

/** 背景图：最长边缩到 1920px 并转 JPEG，控制在 1.8MB 内。 */
export async function compressBackground(file: File): Promise<ArrayBuffer> {
  if (!file.type.startsWith('image/')) throw new Error('请选择图片文件（JPG 或 PNG）。');
  const bmp = await createImageBitmap(file).catch(() => {
    throw new Error('图片已损坏或格式不支持，请更换图片后重试。');
  });
  const scale = Math.min(1, 1920 / Math.max(bmp.width, bmp.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(bmp.width * scale));
  canvas.height = Math.max(1, Math.round(bmp.height * scale));
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('当前环境不支持图片处理，请重启应用后重试。');
  ctx.fillStyle = '#000';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.drawImage(bmp, 0, 0, canvas.width, canvas.height);
  for (const q of [0.88, 0.75, 0.6, 0.45]) {
    const blob = await new Promise<Blob | null>((res) => canvas.toBlob(res, 'image/jpeg', q));
    if (blob && blob.size <= 1.8 * 1024 * 1024) return blob.arrayBuffer();
  }
  throw new Error('图片过大，请换一张更小的图片。');
}
