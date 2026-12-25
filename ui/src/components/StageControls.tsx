import { Button, Space, Tooltip } from 'antd';
import AudioMutedOutlined from '@ant-design/icons/es/icons/AudioMutedOutlined';
import FullscreenOutlined from '@ant-design/icons/es/icons/FullscreenOutlined';
import SoundOutlined from '@ant-design/icons/es/icons/SoundOutlined';
import { toggleFullscreen } from '../api/shell';

/** 舞台右下角的半透明控制：静音、全屏开关。 */
export default function StageControls({ muted, onMute, visible = true }: { muted: boolean; onMute: () => void; visible?: boolean }) {
  return (
    <Space style={{ position: 'fixed', right: 12, bottom: 12, opacity: visible ? 0.55 : 0, pointerEvents: visible ? 'auto' : 'none', transition: 'opacity 0.3s', zIndex: 1600 }}>
      <Tooltip title={muted ? '打开声音' : '关闭声音'}>
        <Button aria-label={muted ? '打开声音' : '关闭声音'} shape="circle" icon={muted ? <AudioMutedOutlined /> : <SoundOutlined />} onClick={onMute} />
      </Tooltip>
      <Tooltip title="全屏开关（F11，Esc 退出）">
        <Button aria-label="全屏开关" shape="circle" icon={<FullscreenOutlined />} onClick={() => void toggleFullscreen().catch(() => undefined)} />
      </Tooltip>
    </Space>
  );
}
