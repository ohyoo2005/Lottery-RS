import React from 'react';
import ReactDOM from 'react-dom/client';
import { ConfigProvider, message, theme as antdTheme } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import 'dayjs/locale/zh-cn';
import App from './App';
import ErrorBoundary from './components/ErrorBoundary';
import { installGlobalErrorHandlers } from './utils/globalErrors';
import { useTheme } from './api/theme';
import { setRejectNotifier } from './utils/validators';

installGlobalErrorHandlers();
setRejectNotifier(() => void message.warning({ key: 'input-rejected', content: '有不支持的字符或超出长度，已自动忽略，请检查输入内容。' }));

function Root() {
  const t = useTheme();
  return (
    <ConfigProvider
      locale={zhCN}
      theme={{
        algorithm: t.theme === 'dark' ? antdTheme.darkAlgorithm : antdTheme.defaultAlgorithm,
        token: { colorPrimary: t.primary, borderRadius: 6 },
      }}
    >
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </ConfigProvider>
  );
}

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
);
