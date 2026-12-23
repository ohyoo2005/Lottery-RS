// 舞台音效：默认用 Web Audio 实时合成（无需外部文件、无随机数），也可用上传的自定义音频覆盖。
export interface SoundConfig {
  enabled: boolean;
  theme: string;
  /** 0–100 */
  volume: number;
  musicEnabled: boolean;
  bgm?: string;
  spin?: string;
  win?: string;
}

interface Tone { freq: number; type: OscillatorType; at: number; len: number; slideTo?: number }

/** 各主题的“滚动一格”与“开奖”音符。 */
export function themeNotes(theme: string): { tick: Tone; win: Tone[] } {
  const arpeggio = (type: OscillatorType, base: number[]): Tone[] =>
    base.map((freq, i) => ({ freq, type, at: i * 0.13, len: i === base.length - 1 ? 0.7 : 0.18 }));
  if (theme === 'electronic') {
    return { tick: { freq: 660, type: 'square', at: 0, len: 0.03 }, win: arpeggio('sawtooth', [440, 554, 659, 880]) };
  }
  if (theme === 'drum') {
    return {
      tick: { freq: 180, type: 'sine', at: 0, len: 0.07, slideTo: 60 },
      win: [0, 0.12, 0.24, 0.42].map((at, i) => ({ freq: 220 + i * 40, type: 'sine', at, len: 0.25, slideTo: 60 })),
    };
  }
  return { tick: { freq: 880, type: 'triangle', at: 0, len: 0.04 }, win: arpeggio('triangle', [523, 659, 784, 1047]) };
}

export class StageSound {
  private ctx: AudioContext | null = null;
  private spinEl: HTMLAudioElement | null = null;
  private bgmEl: HTMLAudioElement | null = null;
  constructor(private cfg: SoundConfig) {}

  private context(): AudioContext | null {
    if (typeof AudioContext === 'undefined') return null;
    this.ctx ??= new AudioContext();
    if (this.ctx.state === 'suspended') void this.ctx.resume().catch(() => undefined);
    return this.ctx;
  }

  private element(src: string, loop: boolean): HTMLAudioElement {
    const a = new Audio(src);
    a.loop = loop;
    a.volume = Math.min(1, Math.max(0, this.cfg.volume / 100));
    // 浏览器策略可能要求先有一次点击；失败时静默，画面不受影响
    void a.play().catch(() => undefined);
    return a;
  }

  private tone(t: Tone): void {
    const ctx = this.context();
    if (!ctx) return;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    const start = ctx.currentTime + t.at;
    osc.type = t.type;
    osc.frequency.setValueAtTime(t.freq, start);
    if (t.slideTo) osc.frequency.exponentialRampToValueAtTime(t.slideTo, start + t.len);
    gain.gain.setValueAtTime(Math.max(0.0001, (this.cfg.volume / 100) * 0.3), start);
    gain.gain.exponentialRampToValueAtTime(0.0001, start + t.len);
    osc.connect(gain).connect(ctx.destination);
    osc.start(start);
    osc.stop(start + t.len);
  }

  startSpin(): void {
    if (this.cfg.enabled && this.cfg.spin) this.spinEl = this.element(this.cfg.spin, true);
  }

  tick(): void {
    if (this.cfg.enabled && !this.cfg.spin) this.tone(themeNotes(this.cfg.theme).tick);
  }

  stopSpin(): void {
    this.spinEl?.pause();
    this.spinEl = null;
  }

  win(): void {
    if (!this.cfg.enabled) return;
    if (this.cfg.win) this.element(this.cfg.win, false);
    else themeNotes(this.cfg.theme).win.forEach((n) => this.tone(n));
  }

  startMusic(): void {
    if (this.cfg.musicEnabled && this.cfg.bgm && !this.bgmEl) this.bgmEl = this.element(this.cfg.bgm, true);
  }

  /** 用户点击后调用：解除自动播放限制。 */
  unlock(): void {
    this.context();
    void this.bgmEl?.play().catch(() => undefined);
  }

  dispose(): void {
    this.stopSpin();
    this.bgmEl?.pause();
    this.bgmEl = null;
    void this.ctx?.close().catch(() => undefined);
    this.ctx = null;
  }
}
