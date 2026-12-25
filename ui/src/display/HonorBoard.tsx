import { useEffect, useState } from 'react';
import type { HonorGroup } from '../api/round';
import { paginateHonor } from './motion';

/** 全场中奖榜单：按奖项分组，多页时每 6 秒翻一页。只含已确认的结果。 */
export default function HonorBoard({ groups, accent, showDepartment }: { groups: HonorGroup[]; accent: string; showDepartment: boolean }) {
  const pages = paginateHonor(groups, 24);
  const [page, setPage] = useState(0);
  useEffect(() => {
    if (pages.length < 2) return;
    const id = window.setInterval(() => setPage((p) => p + 1), 6000);
    return () => window.clearInterval(id);
  }, [pages.length]);
  const cur = pages.length > 0 ? page % pages.length : 0;
  return (
    <div data-testid="honor-board" style={{ width: '100%', height: '100%', overflow: 'hidden', textAlign: 'center' }}>
      <div style={{ fontSize: 34, fontWeight: 700 }}>中奖榜单{pages.length > 1 ? `（${cur + 1} / ${pages.length}）` : ''}</div>
      {pages.length === 0 && <div style={{ fontSize: 30, marginTop: 40 }}>还没有已确认的中奖结果</div>}
      {(pages[cur] ?? []).map((g, i) => (
        <div key={i} style={{ marginTop: 14 }}>
          <div style={{ fontSize: 28, color: accent, fontWeight: 700 }}>{g.prizeName}</div>
          <div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'center', gap: '6px 24px', fontSize: 24 }}>
            {g.winners.map((w, j) => (
              <span key={j}>
                {w.name}
                <span style={{ fontSize: 16, opacity: 0.8 }}>{showDepartment && w.department ? ` ${w.department}` : ''}{w.staffNo ? ` ${w.staffNo}` : ''}</span>
              </span>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}
