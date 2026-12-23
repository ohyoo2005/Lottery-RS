// @ant-design/icons 的 es 点位入口没有类型声明（AGENTS.md 要求按点位导入）
declare module '@ant-design/icons/es/icons/*' {
  import type { FC } from 'react';
  import type { AntdIconProps } from '@ant-design/icons/es/components/AntdIcon';
  const Icon: FC<AntdIconProps>;
  export default Icon;
}
