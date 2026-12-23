import { useState, type CSSProperties } from 'react';
import { Input } from 'antd';
import { cleanText } from '../utils/validators';

/** 列表搜索框：限长、过滤不允许的符号；清空即取消筛选。 */
export default function SearchBox({ placeholder, onSearch, style }: { placeholder: string; onSearch: (v: string | undefined) => void; style?: CSSProperties }) {
  const [v, setV] = useState('');
  return (
    <Input.Search allowClear maxLength={50} placeholder={placeholder} style={{ width: 220, ...style }} value={v}
      onChange={(e) => { const next = cleanText(e.target.value); setV(next); if (!next) onSearch(undefined); }}
      onSearch={(x) => onSearch(cleanText(x).trim() || undefined)} />
  );
}
