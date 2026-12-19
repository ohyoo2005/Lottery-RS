import js from '@eslint/js';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  { ignores: ['dist', 'src/gen', 'src/vendor'] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    rules: {
      // 红线：禁止 any（§18.2）
      '@typescript-eslint/no-explicit-any': 'error',
      // 红线 T1/T2：禁止 Math.random 与 localStorage 写业务数据
      'no-restricted-properties': [
        'error',
        { object: 'Math', property: 'random', message: '红线 T1：禁止 Math.random()' },
        { object: 'localStorage', property: 'setItem', message: '红线 T2：业务数据只存 SQLite' },
        { object: 'sessionStorage', property: 'setItem', message: '红线 T2：业务数据只存 SQLite' },
      ],
    },
  },
);
