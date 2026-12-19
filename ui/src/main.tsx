import React from 'react';
import ReactDOM from 'react-dom/client';
import { ConfigProvider } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import 'dayjs/locale/zh-cn';
import App from './App';

// 默认喜庆红金主题（§16.2）；主题 token 单写者架构随 M2 设置模块落地
ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <ConfigProvider locale={zhCN} theme={{ token: { colorPrimary: '#C41E1A', borderRadius: 6 } }}>
      <App />
    </ConfigProvider>
  </React.StrictMode>,
);
