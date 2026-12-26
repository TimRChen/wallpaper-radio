<script setup lang="ts">
// 无边框窗口的拖拽条。注意：data-tauri-drag-region 只认「点击目标元素自己」，
// 如果 target 是子元素（哪怕父级有这个属性）也不会拖——所以每个可拖区域都要单独标。
async function withWin(fn: (w: any) => Promise<void>) {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await fn(getCurrentWindow());
  } catch (e) {
    console.warn("window control unavailable:", e);
  }
}
const onMin = () => withWin((w) => w.minimize());
const onMax = () => withWin((w) => w.toggleMaximize());
const onClose = () => withWin((w) => w.close());
</script>

<template>
  <div class="titlebar" data-tauri-drag-region>
    <div class="drag" data-tauri-drag-region />
    <div class="winctl">
      <button title="最小化" @click="onMin">&#9472;</button>
      <button title="最大化" @click="onMax">&#9744;</button>
      <button class="close" title="关闭（收进托盘）" @click="onClose">&#10005;</button>
    </div>
  </div>
</template>

<style scoped>
.titlebar {
  position: relative;
  z-index: 5;
  height: 34px;
  flex: 0 0 34px;
  display: flex;
  align-items: center;
  padding: 0 8px 0 0;
  background: transparent;
}
.drag {
  flex: 1;
  height: 100%;
}
.winctl {
  display: flex;
  gap: 2px;
  -webkit-app-region: no-drag;
}
.winctl button {
  width: 34px;
  height: 22px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 6px;
  color: var(--muted-2);
  font-size: 11px;
  transition: background 0.15s ease, color 0.15s ease;
}
.winctl button:hover {
  background: var(--line-soft);
  color: var(--ink-2);
}
.winctl button.close:hover {
  background: #e8a19a;
  color: #fff;
}
</style>
