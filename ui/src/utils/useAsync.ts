import { useCallback, useEffect, useRef, useState } from 'react';
import { message } from 'antd';

/** 错误统一展示：后端文案已含“下一步”（红线 U1），同一时刻只弹一条（红线 U2）。 */
export function showError(e: unknown): void {
  message.destroy();
  message.error(e instanceof Error ? e.message : '操作失败，请重试。');
}

/** 还原 `JSON.stringify([filter])`：数组里的 undefined 会变成 null，需要换回。 */
export function decodeFilter<F>(key: string): F {
  const [f] = JSON.parse(key) as [F | null];
  return (f ?? undefined) as F;
}

/** 分页列表 hook：filter / page 变化自动重载；返回 reload 供写操作后刷新。 */
export function usePagedList<T, F>(
  fetcher: (filter: F, page: number, size: number) => Promise<{ total: number; items: T[] }>,
  filter: F,
  initialSize = 20,
) {
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(initialSize);
  const [data, setData] = useState<{ total: number; items: T[] }>({ total: 0, items: [] });
  const [loading, setLoading] = useState(false);
  const seq = useRef(0);
  const fetchRef = useRef(fetcher);
  fetchRef.current = fetcher;
  // JSON.stringify(undefined) 返回 undefined 而不是字符串，会让下面的 parse 抛错，故包一层数组。
  const key = JSON.stringify([filter]);

  const reload = useCallback(async () => {
    const my = ++seq.current;
    setLoading(true);
    try {
      const r = await fetchRef.current(decodeFilter<F>(key), page, size);
      if (my === seq.current) setData(r);
    } catch (e) {
      showError(e);
    } finally {
      if (my === seq.current) setLoading(false);
    }
  }, [key, page, size]);

  useEffect(() => {
    void reload();
  }, [reload]);

  return { data, loading, page, size, setPage, setSize, reload };
}

/** 包装写操作：成功提示 + 刷新；失败统一报错。返回是否成功。 */
export async function act(fn: () => Promise<unknown>, okMsg?: string, after?: () => void | Promise<void>): Promise<boolean> {
  try {
    await fn();
    if (okMsg) message.success(okMsg);
    await after?.();
    return true;
  } catch (e) {
    showError(e);
    return false;
  }
}
