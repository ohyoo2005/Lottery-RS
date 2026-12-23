// 舞台自适应：以 1280×720 为设计尺寸整体缩放，内嵌预览与大屏看到的版式一致（红线 U3）。
export const BASE_W = 1280;
export const BASE_H = 720;

export function stageLayout(width: number, height: number, fill: boolean): { scale: number; innerW: number; innerH: number; outerH: number } {
  const w = width > 0 ? width : BASE_W;
  if (!fill) {
    const scale = w / BASE_W;
    return { scale, innerW: BASE_W, innerH: BASE_H, outerH: BASE_H * scale };
  }
  const h = height > 0 ? height : BASE_H;
  const scale = Math.min(w / BASE_W, h / BASE_H);
  return { scale, innerW: w / scale, innerH: h / scale, outerH: h };
}

/** 中奖卡片字号随人数缩小，保证单批 100 人也能放进一屏。 */
export function winnerSize(count: number): { name: number; sub: number; pad: string; min: number } {
  if (count <= 4) return { name: 56, sub: 22, pad: '20px 32px', min: 240 };
  if (count <= 12) return { name: 36, sub: 16, pad: '12px 18px', min: 180 };
  if (count <= 40) return { name: 24, sub: 13, pad: '6px 10px', min: 120 };
  return { name: 17, sub: 10, pad: '2px 6px', min: 100 };
}
