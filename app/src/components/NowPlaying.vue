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
  (e: "open-channels"): void;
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
      <div class="spinner" />
      <div class="t">正在打开今天的这一期…</div>
    </div>

    <div v-else-if="filling" class="state">
      <div class="spinner" />
      <div class="t">正在为「{{ channelName }}」找图…</div>
      <div class="s">第一次会慢一点，通常 5–15 秒；找完会自动铺到桌面。</div>
    </div>

    <div v-else-if="!episode" class="state">
      <div class="glyph">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <rect x="3" y="4" width="18" height="16" rx="4" />
          <circle cx="8.5" cy="9.5" r="1.5" />
          <path d="M21 15l-4.5-4.5L7 20" />
        </svg>
      </div>
      <div class="t">「{{ channelName }}」这个口味还没有图</div>
      <div class="s">点下面按钮，它会按这个口味去网上找一批高清图回来。</div>
      <button class="cta" :disabled="busy" @click="emit('fetch')">
        {{ busy ? "正在找…" : "去找图" }}
      </button>
      <div class="s small">也可以点左上角「＋ 说一句话建一个」，按你的描述找图。</div>
    </div>

    <template v-else>
      <div class="frame">
        <Transition name="shot" mode="out-in">
          <img :key="episode.image_id" :src="src" alt="" />
        </Transition>
        <div class="shade" />
        <div class="info">
          <button class="ch-title" @click="emit('open-channels')">
            <span>{{ episode.channel_name }}</span>
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M6 9l6 6 6-6" />
            </svg>
          </button>
          <div class="meta">
            {{ quality }} · {{ sourceLabel }}
            <template v-if="episode.author && episode.author !== '本地图库' && episode.author !== 'Wallhaven'">
              · {{ episode.author }}
            </template>
          </div>
        </div>
        <button
          class="lock"
          :class="{ on: episode.locked }"
          :title="episode.locked ? '取消锁定' : '锁定这张（以后不会被换掉）'"
          @click="emit('lock', !episode.locked)"
        >
          <svg v-if="episode.locked" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <rect x="5" y="11" width="14" height="10" rx="3" />
            <path d="M8 11V8a4 4 0 0 1 7.5-2" />
          </svg>
          <svg v-else viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <rect x="5" y="11" width="14" height="10" rx="3" />
            <path d="M8 11V8a4 4 0 0 1 7.5-2" />
          </svg>
        </button>
      </div>

      <div class="dock">
        <button
          class="act"
          :class="{ on: episode.liked === 1 }"
          title="喜欢（以后多来点这种）"
          @click="emit('like')"
        >
          <svg viewBox="0 0 24 24" :fill="episode.liked === 1 ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 20.5s-7.3-4.4-9.5-8.8A5.4 5.4 0 0 1 12 5.4a5.4 5.4 0 0 1 9.5 6.3c-2.2 4.4-9.5 8.8-9.5 8.8z" />
          </svg>
        </button>
        <button class="act" title="不喜欢（别再给我这种）" @click="emit('dislike')">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
        <div class="sep" />
        <button class="next-btn" :disabled="busy" @click="emit('next')">
          <span>{{ busy ? "换…" : "换一张" }}</span>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M5 12h14M13 6l6 6-6 6" />
          </svg>
        </button>
        <kbd>空格</kbd>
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
  padding: 2px 26px 16px;
  gap: 12px;
}
.state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  text-align: center;
}
.state .glyph {
  width: 64px;
  height: 64px;
  border-radius: 20px;
  background: rgba(255, 255, 255, 0.55);
  backdrop-filter: blur(20px);
  border: 1px solid rgba(255, 255, 255, 0.6);
  display: grid;
  place-items: center;
  color: var(--ink-2);
}
.state .glyph svg {
  width: 28px;
  height: 28px;
  opacity: 0.7;
}
.state .t {
  font-size: 17px;
  font-weight: 650;
  letter-spacing: -0.01em;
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
.cta {
  height: 40px;
  padding: 0 22px;
  border-radius: 999px;
  background: var(--ink);
  color: #fff;
  font-size: 12.5px;
  font-weight: 600;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.2);
  transition: transform 0.18s ease, background 0.18s ease;
}
.cta:hover {
  transform: translateY(-1px);
  background: #000;
}
.cta:disabled {
  opacity: 0.6;
  transform: none;
}
.spinner {
  width: 22px;
  height: 22px;
  border: 2px solid rgba(0, 0, 0, 0.12);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.frame {
  position: relative;
  width: min(100%, 660px);
  aspect-ratio: 16 / 9;
  max-height: calc(100vh - 196px);
  border-radius: 16px;
  overflow: hidden;
  background: rgba(255, 255, 255, 0.25);
  box-shadow: 0 22px 60px rgba(0, 0, 0, 0.26), 0 0 0 1px rgba(255, 255, 255, 0.2) inset;
}
.frame img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.shade {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(
    to top,
    rgba(8, 10, 12, 0.62) 0%,
    rgba(8, 10, 12, 0.18) 34%,
    rgba(8, 10, 12, 0) 58%
  );
}
.info {
  position: absolute;
  left: 24px;
  right: 74px;
  bottom: 20px;
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.ch-title {
  align-self: flex-start;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: #fff;
  font-size: 17px;
  font-weight: 700;
  letter-spacing: 0.01em;
  text-shadow: 0 2px 14px rgba(0, 0, 0, 0.35);
  transition: opacity 0.16s ease;
}
.ch-title:hover {
  opacity: 0.85;
}
.ch-title svg {
  width: 18px;
  height: 18px;
  opacity: 0.85;
}
.meta {
  color: rgba(255, 255, 255, 0.8);
  font-size: 11.5px;
  letter-spacing: 0.02em;
  text-shadow: 0 1px 8px rgba(0, 0, 0, 0.45);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.lock {
  position: absolute;
  top: 14px;
  right: 14px;
  width: 34px;
  height: 34px;
  border-radius: 12px;
  background: rgba(12, 14, 16, 0.32);
  backdrop-filter: blur(12px);
  -webkit-backdrop-filter: blur(12px);
  color: #fff;
  display: grid;
  place-items: center;
  opacity: 0;
  transition: opacity 0.18s ease, background 0.18s ease;
}
.lock svg {
  width: 17px;
  height: 17px;
}
.frame:hover .lock,
.lock.on {
  opacity: 1;
}
.lock:hover {
  background: rgba(12, 14, 16, 0.5);
}
.shot-enter-active {
  transition: opacity 0.5s ease, transform 0.7s cubic-bezier(0.22, 0.61, 0.36, 1);
}
.shot-leave-active {
  transition: opacity 0.3s ease;
}
.shot-enter-from {
  opacity: 0;
  transform: scale(1.035);
}
.shot-leave-to {
  opacity: 0;
}

.dock {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px 6px 6px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.55);
  backdrop-filter: blur(26px) saturate(1.6);
  -webkit-backdrop-filter: blur(26px) saturate(1.6);
  border: 1px solid rgba(255, 255, 255, 0.65);
  box-shadow: 0 14px 44px rgba(0, 0, 0, 0.16);
}
.act {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  color: var(--ink-2);
  transition: background 0.18s ease, color 0.18s ease, transform 0.18s ease;
}
.act svg {
  width: 18px;
  height: 18px;
}
.act:hover {
  background: rgba(0, 0, 0, 0.06);
  transform: translateY(-1px);
}
.act.on {
  color: #e2554c;
  background: rgba(226, 85, 76, 0.12);
}
.sep {
  width: 1px;
  height: 20px;
  background: rgba(0, 0, 0, 0.1);
  margin: 0 6px;
}
.next-btn {
  height: 40px;
  padding: 0 14px 0 18px;
  border-radius: 999px;
  background: var(--ink);
  color: #fff;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  font-weight: 600;
  letter-spacing: 0.02em;
  box-shadow: 0 8px 22px rgba(0, 0, 0, 0.25);
  transition: transform 0.18s ease, background 0.18s ease;
}
.next-btn svg {
  width: 16px;
  height: 16px;
}
.next-btn:hover {
  transform: translateY(-1px);
  background: #000;
}
.next-btn:disabled {
  opacity: 0.6;
  transform: none;
}
kbd {
  font-family: inherit;
  font-size: 10px;
  font-weight: 600;
  color: var(--muted);
  background: rgba(0, 0, 0, 0.04);
  border: 1px solid rgba(0, 0, 0, 0.07);
  border-radius: 6px;
  padding: 3px 7px;
  margin-left: 4px;
  margin-right: 4px;
}
</style>
