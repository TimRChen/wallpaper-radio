<script setup lang="ts">
import { computed } from "vue";

export interface Episode {
  image_id: string;
  path: string;
  width: number;
  height: number;
  author: string;
  source_url: string;
  liked: number;
  locked: boolean;
  channel_id: string;
  channel_name: string;
}

const props = defineProps<{
  episode: Episode | null;
  loading: boolean;
  busy: boolean;
  filling: boolean;
  channelName: string;
}>();
const emit = defineEmits<{
  (e: "like"): void;
  (e: "dislike"): void;
  (e: "next"): void;
  (e: "fetch"): void;
  (e: "lock", v: boolean): void;
}>();

const isTauri = typeof (window as any).__TAURI_INTERNALS__ !== "undefined";
const src = computed(() => {
  const p = props.episode?.path;
  if (!p) return "";
  if (!isTauri) return p;
  try {
    return (window as any).__TAURI_INTERNALS__.convertFileSrc(p);
  } catch {
    return p;
  }
});
const sourceLabel = computed(() => {
  const u = props.episode?.source_url ?? "";
  if (u.startsWith("local:")) return "本地图库";
  if (u.includes("bing.com")) return "Bing 每日一图";
  if (u.includes("wallhaven")) return "Wallhaven";
  return "网络";
});
const quality = computed(() => {
  const e = props.episode;
  if (!e) return "";
  return `${e.width} × ${e.height}`;
});
</script>

<template>
  <div class="now">
    <div v-if="loading" class="state">
      <div class="spin" />
      <div class="t">正在打开今天的这一期…</div>
    </div>

    <div v-else-if="filling" class="state">
      <div class="spin" />
      <div class="t">正在为「{{ channelName }}」找图…</div>
      <div class="s">第一次会慢一点，通常 5–15 秒；找完会自动铺到桌面。</div>
    </div>

    <div v-else-if="!episode" class="state">
      <div class="glyph">◍</div>
      <div class="t">「{{ channelName }}」这个台还没有图</div>
      <div class="s">点下面按钮，它自己会去网上找一批高清图回来。</div>
      <button class="btn primary" :disabled="busy" @click="emit('fetch')">
        {{ busy ? "正在找…" : "去找图" }}
      </button>
      <div class="s small">也可以点左边的「＋ 新建台」，用一句话让它按你的描述去找。</div>
    </div>

    <template v-else>
      <div class="hero">
        <Transition name="shot" mode="out-in">
          <img :key="episode.image_id" :src="src" alt="" />
        </Transition>
        <button
          class="lock"
          :class="{ on: episode.locked }"
          :title="episode.locked ? '取消锁定' : '锁定这张（以后不会被换掉）'"
          @click="emit('lock', !episode.locked)"
        >
          {{ episode.locked ? "🔒" : "🔓" }}
        </button>
      </div>

      <div class="meta">
        <span class="ch">{{ episode.channel_name }}</span>
        <span class="dot">·</span>
        <span>{{ quality }}</span>
        <span class="dot">·</span>
        <span>{{ sourceLabel }}</span>
        <template v-if="episode.author && episode.author !== '本地图库'">
          <span class="dot">·</span>
          <span class="author">{{ episode.author }}</span>
        </template>
      </div>

      <div class="actions">
        <button
          class="icon-btn"
          :class="{ active: episode.liked === 1 }"
          title="喜欢（以后多来点这种）"
          @click="emit('like')"
        >
          ♡
        </button>
        <button class="icon-btn danger" title="不喜欢（别再给我这种）" @click="emit('dislike')">
          ✕
        </button>
        <button class="next-btn" :disabled="busy" @click="emit('next')">
          {{ busy ? "换…" : "换一幅" }}
          <span class="hint">空格</span>
        </button>
      </div>
    </template>
  </div>
</template>

<style scoped>
.now {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 22px 34px 28px;
  gap: 14px;
}
.state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  text-align: center;
}
.state .glyph {
  font-size: 40px;
  color: var(--muted-2);
}
.state .t {
  font-size: 16px;
  font-weight: 600;
}
.state .s {
  font-size: 12.5px;
  color: var(--muted);
  max-width: 420px;
  line-height: 1.8;
}
.state .s.small {
  font-size: 11.5px;
  color: var(--muted-2);
}
.icon-btn.find {
  font-size: 15px;
}
.spin {
  width: 20px;
  height: 20px;
  border: 2px solid var(--line);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.hero {
  position: relative;
  width: min(100%, 900px);
  aspect-ratio: 16 / 9;
  max-height: calc(100vh - 240px);
  border-radius: 16px;
  overflow: hidden;
  background: var(--line-soft);
  box-shadow: var(--shadow-hero);
}
.hero img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.shot-enter-active {
  transition: opacity 0.5s ease, transform 0.7s cubic-bezier(0.22, 0.61, 0.36, 1);
}
.shot-leave-active {
  transition: opacity 0.3s ease;
}
.shot-enter-from {
  opacity: 0;
  transform: scale(1.03);
}
.shot-leave-to {
  opacity: 0;
}
.lock {
  position: absolute;
  top: 14px;
  right: 14px;
  width: 34px;
  height: 34px;
  border-radius: 10px;
  background: rgba(20, 20, 20, 0.28);
  backdrop-filter: blur(8px);
  font-size: 14px;
  color: #fff;
  opacity: 0;
  transition: opacity 0.18s ease, background 0.18s ease;
}
.hero:hover .lock,
.lock.on {
  opacity: 1;
}
.lock:hover {
  background: rgba(20, 20, 20, 0.45);
}
.meta {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 12px;
  color: var(--muted);
}
.meta .ch {
  color: var(--ink-2);
  font-weight: 600;
}
.meta .author {
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dot {
  color: var(--muted-2);
}
.actions {
  display: flex;
  align-items: center;
  gap: 10px;
}
.icon-btn {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  border: 1px solid var(--line);
  background: var(--panel);
  font-size: 16px;
  color: var(--muted);
  box-shadow: var(--shadow);
  transition: all 0.18s cubic-bezier(0.22, 0.61, 0.36, 1);
}
.icon-btn:hover {
  color: var(--ink);
  border-color: #dededa;
  transform: translateY(-1px);
}
.icon-btn.active {
  color: var(--danger);
  border-color: rgba(192, 102, 92, 0.35);
  background: rgba(192, 102, 92, 0.06);
}
.icon-btn.danger:hover {
  color: var(--danger);
}
.next-btn {
  height: 38px;
  padding: 0 20px;
  border-radius: 11px;
  background: var(--accent);
  color: #fff;
  font-size: 12.5px;
  font-weight: 600;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  box-shadow: 0 6px 18px rgba(74, 122, 140, 0.28);
  transition: all 0.18s cubic-bezier(0.22, 0.61, 0.36, 1);
}
.next-btn:hover {
  background: #3f6b7c;
  transform: translateY(-1px);
}
.next-btn:disabled {
  opacity: 0.6;
  transform: none;
}
.next-btn .hint {
  font-size: 10px;
  opacity: 0.75;
  font-weight: 500;
  border: 1px solid rgba(255, 255, 255, 0.35);
  border-radius: 5px;
  padding: 1px 5px;
}
.btn {
  height: 38px;
  padding: 0 20px;
  border-radius: 10px;
  font-size: 12.5px;
  font-weight: 600;
  border: 1px solid var(--line);
  background: var(--panel);
  box-shadow: var(--shadow);
}
.btn.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: #fff;
  box-shadow: 0 6px 18px rgba(74, 122, 140, 0.28);
}
.btn:disabled {
  opacity: 0.6;
}
</style>
