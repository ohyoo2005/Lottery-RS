/** 把 `from` 移到 `to` 现在所在的位置；找不到或原地放下时原样返回。 */
export function moveTo(ids: number[], from: number, to: number): number[] {
  const a = ids.indexOf(from);
  const b = ids.indexOf(to);
  if (a < 0 || b < 0 || a === b) return ids;
  const next = ids.filter((x) => x !== from);
  next.splice(b, 0, from);
  return next;
}
