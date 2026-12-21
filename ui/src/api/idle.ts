import { useEffect, useRef } from 'react';

/** 空闲计时：`minutes<=0` 不启用。用户有鼠标/键盘/触摸活动即重置；到点回调 `onIdle`（PV-13）。 */
export function useIdle(minutes: number, onIdle: () => void, active: boolean): void {
  const cb = useRef(onIdle);
  cb.current = onIdle;
  useEffect(() => {
    if (!active || minutes <= 0) return;
    let timer = window.setTimeout(() => cb.current(), minutes * 60_000);
    const reset = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => cb.current(), minutes * 60_000);
    };
    const evs = ['mousemove', 'mousedown', 'keydown', 'touchstart', 'wheel'] as const;
    evs.forEach((e) => window.addEventListener(e, reset, { passive: true }));
    return () => {
      window.clearTimeout(timer);
      evs.forEach((e) => window.removeEventListener(e, reset));
    };
  }, [minutes, active]);
}
