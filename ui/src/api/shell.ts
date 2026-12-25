// 窗口控制、大屏素材与诊断命令（对应 src-tauri 的 window.rs / stage.rs）。
import { call } from './client';
import { getToken } from './session';
import type { FileDto } from './prep';

export type MediaKind = 'stage_background' | 'bgm' | 'sfx_spin' | 'sfx_win';

export interface StageAssets {
  assets: { kind: MediaKind; mime: string; dataBase64: string }[];
  sfxEnabled: boolean;
  sfxTheme: string;
  musicEnabled: boolean;
  volume: number;
  spinSecs: number;
  showDepartment: boolean;
  showRemaining: boolean;
  showRoundInfo: boolean;
}

export const assetUrl = (a: StageAssets | null, kind: MediaKind): string | undefined => {
  const x = a?.assets.find((i) => i.kind === kind);
  return x ? `data:${x.mime};base64,${x.dataBase64}` : undefined;
};

export const windowFullscreen = (on: boolean) => call<null>('window_fullscreen', { on });
export const windowIsFullscreen = () => call<boolean>('window_is_fullscreen');
export const windowMinimize = () => call<null>('window_minimize');
export const windowToTray = () => call<null>('window_to_tray');
export const appExit = () => call<null>('app_exit');
/** 接入的屏幕数（镜像显示算一块）。 */
export const displayMonitors = () => call<number>('display_monitors');
export const displayPresent = () => call<boolean>('display_present');

export const stageAssetsGet = () => call<StageAssets>('stage_assets_get');
export const stageViewSet = (showRoundInfo: boolean, showRemaining: boolean) =>
  call<null>('stage_view_set', { token: getToken() ?? '', showRoundInfo, showRemaining });
export const mediaSet = (kind: MediaKind, dataBase64: string) => call<null>('media_set', { token: getToken() ?? '', kind, dataBase64 });
export const mediaRemove = (kind: MediaKind) => call<null>('media_remove', { token: getToken() ?? '', kind });
export const diagExport = () => call<FileDto>('diag_export', { token: getToken() ?? '' });

export const toggleFullscreen = async () => windowFullscreen(!(await windowIsFullscreen()));
