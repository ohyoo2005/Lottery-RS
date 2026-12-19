import { useEffect, useState } from 'react';
import { Result } from 'antd';
import { appHello, type Hello } from './api/client';

export default function App() {
  const [hello, setHello] = useState<Hello | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    appHello()
      .then(setHello)
      .catch((e: unknown) => setError(e instanceof Error ? e.message : '后端连接失败，请重启应用。'));
  }, []);

  if (error) return <Result status="error" title="后端连接失败" subTitle={error} />;
  return (
    <Result
      status="success"
      title="Lottery-RS 骨架已就绪（M0）"
      subTitle={hello ? `${hello.name} v${hello.version}` : '正在连接后端…'}
    />
  );
}
