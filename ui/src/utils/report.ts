import { fairnessReport } from '../api/ops';
import { dateStamp, downloadBase64 } from './files';
import { act } from './useAsync';

/** 导出某活动的公平性报告（中奖核验与抽奖回看共用）。 */
export const exportFairnessReport = (activityId: number) => act(async () => {
  const f = await fairnessReport(activityId);
  downloadBase64(f.dataBase64, f.mime, `公平性报告-${dateStamp()}.html`);
});
