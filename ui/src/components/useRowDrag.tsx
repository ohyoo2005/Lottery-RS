import { useRef, type DragEvent } from 'react';
import HolderOutlined from '@ant-design/icons/es/icons/HolderOutlined';
import type { ColumnsType } from 'antd/es/table';
import { moveTo } from '../utils/rowOrder';

/** 表格拖拽排序：只有左侧手柄能拖（不影响行内输入与选中文字），放到目标行即换到该位置。 */
export function useRowDrag<T>(rows: T[], keyOf: (r: T) => number, onSort: (ids: number[]) => void, enabled: boolean) {
  const from = useRef<number | null>(null);
  const column: ColumnsType<T> = enabled ? [{
    title: '顺序', width: 56,
    render: (_, r) => (
      <span
        draggable
        role="button"
        aria-label="拖动排序"
        style={{ cursor: 'grab', display: 'inline-block', padding: '0 8px' }}
        onDragStart={(e: DragEvent) => { from.current = keyOf(r); e.dataTransfer.setData('text/plain', String(keyOf(r))); }}
        onDragEnd={() => { from.current = null; }}
      >
        <HolderOutlined />
      </span>
    ),
  }] : [];
  const onRow = enabled ? (r: T) => ({
    onDragOver: (e: DragEvent) => { if (from.current !== null) e.preventDefault(); },
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      if (from.current === null) return;
      const ids = rows.map(keyOf);
      const next = moveTo(ids, from.current, keyOf(r));
      from.current = null;
      if (next !== ids) onSort(next);
    },
  }) : undefined;
  return { column, onRow };
}
