import type { TablePaginationConfig } from 'antd';

export const PAGE_SIZES = ['10', '20', '50', '100'];

/** 前端分页（数据一次取回的小列表）。 */
export function clientPager(unit = '条', size = 10): TablePaginationConfig {
  return { defaultPageSize: size, showSizeChanger: true, pageSizeOptions: PAGE_SIZES, showTotal: (n) => `共 ${n} ${unit}` };
}

/** 服务端分页；改变每页条数时回到第 1 页。 */
export function serverPager(
  list: { page: number; size: number; data: { total: number }; setPage: (p: number) => void; setSize: (s: number) => void },
  unit = '条',
): TablePaginationConfig {
  return {
    current: list.page,
    pageSize: list.size,
    total: list.data.total,
    showSizeChanger: true,
    pageSizeOptions: PAGE_SIZES,
    showTotal: (n) => `共 ${n} ${unit}`,
    onChange: (p, s) => {
      list.setPage(s !== list.size ? 1 : p);
      list.setSize(s);
    },
  };
}
