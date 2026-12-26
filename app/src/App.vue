<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import NowPlaying from "./components/NowPlaying.vue";
import TitleBar from "./components/TitleBar.vue";
import type { Episode } from "./components/NowPlaying.vue";

interface ChannelView {
  id: string;
  name: string;
  preset: boolean;
  count: number;
  unplayed: number;
}
interface Playback {
  mode: "sequential" | "random" | "daily";
  interval_secs: number;
  paused: boolean;
  running: boolean;
  mode_label: string;
  interval_label: string;
}

const isTauri = typeof (window as any).__TAURI_INTERNALS__ !== "undefined";
const inv = (m: string, a?: Record<string, unknown>) =>
  (window as any).__TAURI_INTERNALS__.invoke(m, a);

const channels = ref<ChannelView[]>([]);
const activeId = ref("");
const episode = ref<Episode | null>(null);
const desktopPath = ref("");
const playback = ref<Playback | null>(null);
const keyStatus = ref(false);
const proxy = ref<string | null>(null);
const loading = ref(true);
const busy = ref(false);
const filling = ref(false);
const toast = ref("");
let toastTimer: number | undefined;

const showSettings = ref(false);
const showChannels = ref(false);
const showCreate = ref(false);
const createStep = ref<"ask" | "key" | "building">("ask");
const desire = ref("");
const keyInput = ref("");
const keyError = ref("");
const buildError = ref("");
const buildHint = ref("正在听懂你的描述…");
const showKey = ref(false);
const keyOnlyInput = ref("");
const keyOnlyError = ref("");

const activeName = computed(
  () => channels.value.find((c) => c.id === activeId.value)?.name ?? "口味",
);
const intervalOptions = [
  { secs: 1800, label: "30 分钟" },
  { secs: 3600, label: "1 小时" },
  { secs: 7200, label: "2 小时" },
  { secs: 14400, label: "4 小时" },
  { secs: 28800, label: "8 小时" },
];
const interval = ref(7200);
const examples = ["极简灰调的山", "夜色城市霓虹", "冷色星空银河", "黑白建筑线条"];

/* ---- 毛玻璃背景 ---- */
const bgSrc = computed(() => {
  const p = episode.value?.path || desktopPath.value;
  if (!p) return "";
  if (!isTauri) return p;
  try {
    return (window as any).__TAURI_INTERNALS__.convertFileSrc(p);
  } catch {
    return p;
  }
});
const transparency = ref(50);
const blurStrength = ref(64);
function applyAppearance() {
  const root = document.documentElement;
  const veil = Math.min(0.9, Math.max(0.12, 1 - transparency.value / 100));
  root.style.setProperty("--veil", veil.toFixed(3));
  root.style.setProperty("--bg-blur", `${blurStrength.value}px`);
  root.style.setProperty("--glass", `rgba(255,255,255,${(0.32 + veil * 0.4).toFixed(3)})`);
  try {
    localStorage.setItem("ui.transparency", String(transparency.value));
    localStorage.setItem("ui.blur", String(blurStrength.value));
  } catch {}
}
function resetAppearance() {
  transparency.value = 50;
  blurStrength.value = 64;
  applyAppearance();
}

/* ---- 自动更换状态（主界面可见） ---- */
const autoOn = computed(() => !!playback.value && playback.value.running && !playback.value.paused);
const autoMode = computed<"daily" | "interval" | "off">(() => {
  const p = playback.value;
  if (!p || !p.running) return "off";
  return p.mode === "daily" ? "daily" : "interval";
});
const autoLabel = computed(() => {
  const p = playback.value;
  if (!p) return "…";
  if (!p.running) return "自动换：关";
  if (p.paused) return "已暂停 · 点我恢复";
  if (p.mode === "daily") return "每天自动换";
  return `${p.interval_label}换一张`;
});

function flash(msg: string) {
  toast.value = msg;
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toast.value = ""), 2400);
}

async function refreshChannels() {
  if (!isTauri) return;
  channels.value = await inv("list_channels");
}
async function refreshEpisode() {
  if (!isTauri) return;
  episode.value = await inv("active_episode");
}

async function fillChannel(id: string) {
  filling.value = true;
  try {
    const r: any = await inv("fetch_channel", { id, want: 8 });
    await refreshChannels();
    try {
      episode.value = (await inv("next_image")) as Episode;
      if (r.added > 0) flash(`找到 ${r.added} 张新图`);
    } catch {
      flash("这个口味暂时没找到图，换一个试试");
    }
  } catch (e) {
    flash(String(e));
  } finally {
    filling.value = false;
  }
}

async function loadAll() {
  if (!isTauri) {
    loading.value = false;
    return;
  }
  try {
    keyStatus.value = await inv("api_key_status");
    proxy.value = await inv("proxy_status");
    playback.value = await inv("get_playback");
    if (playback.value) interval.value = playback.value.interval_secs;
    const active = await inv("get_active_channel");
    activeId.value = active?.id ?? "";
    await refreshChannels();
    await refreshEpisode();
    try {
      desktopPath.value = (await inv("get_desktop_state")).wallpaper;
    } catch {}
    if (!episode.value && activeId.value) {
      busy.value = true;
      await fillChannel(activeId.value);
      busy.value = false;
    }
  } catch (e) {
    flash("初始化失败：" + String(e));
  } finally {
    loading.value = false;
  }
}

async function selectChannel(id: string) {
  showChannels.value = false;
  if (busy.value || id === activeId.value) return;
  busy.value = true;
  episode.value = null;
  try {
    activeId.value = id;
    const ep = (await inv("set_active_channel", { id })) as Episode | null;
    if (ep) {
      episode.value = ep;
    } else {
      await fillChannel(id);
    }
    await refreshChannels();
  } catch (e) {
    flash(String(e));
  } finally {
    busy.value = false;
  }
}

async function removeChannel(id: string) {
  const name = channels.value.find((c) => c.id === id)?.name ?? "";
  if (!window.confirm(`删除「${name}」？磁盘上的图片文件会保留。`)) return;
  try {
    await inv("delete_channel", { id });
    const active = await inv("get_active_channel");
    activeId.value = active?.id ?? "";
    await refreshChannels();
    await refreshEpisode();
    flash(`已删除「${name}」`);
  } catch (e) {
    flash(String(e));
  }
}

async function nextImage() {
  if (busy.value || !activeId.value) return;
  busy.value = true;
  try {
    episode.value = (await inv("next_image")) as Episode;
    await refreshChannels();
  } catch (e) {
    flash(String(e));
  } finally {
    busy.value = false;
  }
}

async function like() {
  if (!episode.value) return;
  try {
    await inv("feedback", { imageId: episode.value.image_id, liked: 1 });
    episode.value.liked = 1;
    flash("喜欢 · 以后多来点这种");
  } catch (e) {
    flash(String(e));
  }
}

async function dislike() {
  if (!episode.value) return;
  try {
    await inv("feedback", { imageId: episode.value.image_id, liked: -1 });
    flash("不喜欢 · 这张不会再出现");
    await nextImage();
  } catch (e) {
    flash(String(e));
  }
}

async function lock(v: boolean) {
  if (!episode.value) return;
  try {
    await inv("lock_image", { imageId: episode.value.image_id, locked: v });
    episode.value.locked = v;
    flash(v ? "已锁定这张" : "已取消锁定");
  } catch (e) {
    flash(String(e));
  }
}

async function fetchMore() {
  showChannels.value = false;
  if (busy.value || !activeId.value) return;
  busy.value = true;
  try {
    const r: any = await inv("fetch_channel", { id: activeId.value, want: 8 });
    flash(r.added > 0 ? `又找到 ${r.added} 张新图` : "没找到新的，可能网络或代理有问题");
    await refreshChannels();
    await refreshEpisode();
    if (!episode.value) {
      try {
        episode.value = (await inv("next_image")) as Episode;
      } catch {}
    }
  } catch (e) {
    flash(String(e));
  } finally {
    busy.value = false;
  }
}

/* ---- 自动更换 ---- */
async function toggleAuto() {
  const p = playback.value;
  if (!p) return;
  try {
    if (!p.running) {
      playback.value = (await inv("set_playback", {
        mode: "daily",
        intervalSecs: interval.value,
      })) as Playback;
      flash("已开启每天自动换一张");
    } else {
      playback.value = (await inv("set_playback_paused", {
        paused: !p.paused,
      })) as Playback;
    }
  } catch (e) {
    flash(String(e));
  }
}

async function setAutoMode(mode: "daily" | "interval" | "off") {
  try {
    if (mode === "off") {
      playback.value = (await inv("stop_playback")) as Playback;
      return;
    }
    playback.value = (await inv("set_playback", {
      mode: mode === "daily" ? "daily" : "sequential",
      intervalSecs: interval.value,
    })) as Playback;
  } catch (e) {
    flash(String(e));
  }
}

async function changeInterval(e: Event) {
  interval.value = Number((e.target as HTMLSelectElement).value);
  if (autoMode.value === "interval") {
    await setAutoMode("interval");
  }
}

async function togglePause() {
  const p = playback.value;
  if (!p) return;
  try {
    playback.value = (await inv("set_playback_paused", {
      paused: !p.paused,
    })) as Playback;
  } catch (e) {
    flash(String(e));
  }
}

/* ---- 新建口味 ---- */
function openCreate() {
  showChannels.value = false;
  createStep.value = "ask";
  desire.value = "";
  keyError.value = "";
  buildError.value = "";
  showCreate.value = true;
}
async function submitDesire() {
  if (!desire.value.trim()) return;
  buildError.value = "";
  if (!keyStatus.value) {
    createStep.value = "key";
    return;
  }
  await buildChannel();
}
async function saveKeyForCreate() {
  keyError.value = "";
  if (!keyInput.value.trim()) {
    keyError.value = "先粘贴你的 Key";
    return;
  }
  try {
    await inv("set_api_key", { key: keyInput.value.trim() });
    keyStatus.value = true;
    await buildChannel();
  } catch (e) {
    keyError.value = String(e);
  }
}
async function buildChannel() {
  createStep.value = "building";
  buildHint.value = "正在听懂你的描述…";
  buildError.value = "";
  try {
    const timer = window.setTimeout(() => (buildHint.value = "正在找图，下载高清原图…"), 6000);
    const res: any = await inv("create_channel", { description: desire.value.trim() });
    clearTimeout(timer);
    await refreshChannels();
    episode.value = (await inv("set_active_channel", { id: res.channel.id })) as Episode;
    activeId.value = res.channel.id;
    showCreate.value = false;
    flash(`「${res.channel.name}」建好了 · ${res.report.message}`);
  } catch (e) {
    buildError.value = String(e);
    createStep.value = keyStatus.value ? "ask" : "key";
  }
}

/* ---- 其它 ---- */
async function openDeepSeek() {
  const url = "https://platform.deepseek.com/api_keys";
  try {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } catch {
    window.open(url);
  }
}
function openKeyModal() {
  showSettings.value = false;
  keyOnlyInput.value = "";
  keyOnlyError.value = "";
  showKey.value = true;
}
async function saveKeyOnly() {
  keyOnlyError.value = "";
  if (!keyOnlyInput.value.trim()) {
    keyOnlyError.value = "先粘贴你的 Key";
    return;
  }
  try {
    await inv("set_api_key", { key: keyOnlyInput.value.trim() });
    keyStatus.value = true;
    showKey.value = false;
    flash("AI Key 已保存");
  } catch (e) {
    keyOnlyError.value = String(e);
  }
}
async function restoreOriginal() {
  try {
    await inv("restore_wallpaper");
    await loadAll();
    flash("已还原你原来的壁纸");
  } catch (e) {
    flash(String(e));
  }
}
async function quitApp() {
  try {
    await inv("quit_app");
  } catch {
    window.close();
  }
}

/* ---- 事件 ---- */
const unlisteners: Array<() => void> = [];
function onKey(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  if (t && t.closest("input, textarea, select, [contenteditable], button, a")) return;
  if (e.code === "Space") {
    e.preventDefault();
    nextImage();
  } else if (e.key.toLowerCase() === "l") {
    like();
  }
}
onMounted(async () => {
  window.addEventListener("keydown", onKey);
  try {
    transparency.value = Number(localStorage.getItem("ui.transparency") ?? 50);
    blurStrength.value = Number(localStorage.getItem("ui.blur") ?? 64);
  } catch {}
  applyAppearance();
  await loadAll();
  if (!isTauri) return;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    unlisteners.push(
      await listen("episode-changed", (ev: any) => (episode.value = ev.payload as Episode)),
    );
    unlisteners.push(
      await listen("playback-state", (ev: any) => (playback.value = ev.payload as Playback)),
    );
    unlisteners.push(
      await listen("catalog-changed", async () => {
        await refreshChannels();
        await refreshEpisode();
      }),
    );
  } catch (e) {
    console.warn(e);
  }
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  unlisteners.forEach((fn) => fn());
});
</script>

<template>
  <div class="win">
    <div class="bg-layer">
      <img v-if="bgSrc" class="bg-img" :src="bgSrc" alt="" />
    </div>
    <div class="veil" />
    <TitleBar />

    <header class="bar" data-tauri-drag-region>
      <div class="brand" data-tauri-drag-region>
        <span class="mark" data-tauri-drag-region />
        <span data-tauri-drag-region>壁纸电台</span>
      </div>
      <div class="right">
        <button class="auto" :class="{ off: !autoOn }" @click="toggleAuto">
          <span class="led" />{{ autoLabel }}
        </button>
        <button class="icon-btn" title="设置" @click="showSettings = true">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="3.2" />
            <path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3h.1a1.6 1.6 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8v.1a1.6 1.6 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.6 1.6 0 0 0-1.5 1z" />
          </svg>
        </button>
      </div>
    </header>

    <main class="main">
      <NowPlaying
        :episode="episode"
        :loading="loading"
        :busy="busy"
        :filling="filling"
        :channel-name="activeName"
        @like="like"
        @dislike="dislike"
        @next="nextImage"
        @fetch="fetchMore"
        @lock="lock"
        @open-channels="showChannels = true"
      />
    </main>

    <!-- 口味菜单 -->
    <Transition name="pop">
      <div v-if="showChannels" class="menu-mask" @click.self="showChannels = false">
        <div class="menu">
          <div class="menu-head">口味</div>
          <div class="menu-list">
            <button
              v-for="c in channels"
              :key="c.id"
              class="menu-item"
              :class="{ on: c.id === activeId }"
              @click="selectChannel(c.id)"
            >
              <span class="n">{{ c.name }}</span>
              <span class="cnt" :class="{ zero: c.count === 0 }">
                {{ c.count === 0 ? "准备中" : c.count }}
              </span>
              <span v-if="!c.preset" class="x" title="删除" @click.stop="removeChannel(c.id)">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                  <path d="M6 6l12 12M18 6L6 18" />
                </svg>
              </span>
            </button>
          </div>
          <div class="menu-foot">
            <button @click="openCreate">＋ 说一句话建一个</button>
            <button @click="fetchMore">再找几张</button>
          </div>
        </div>
      </div>
    </Transition>

    <!-- 设置抽屉 -->
    <Transition name="slide">
      <div v-if="showSettings" class="drawer-mask" @click.self="showSettings = false">
        <div class="drawer">
          <div class="drawer-head">
            <span>设置</span>
            <button @click="showSettings = false">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                <path d="M6 6l12 12M18 6L6 18" />
              </svg>
            </button>
          </div>

          <div class="group">
            <div class="g-label">自动更换</div>
            <div class="seg">
              <button :class="{ on: autoMode === 'daily' }" @click="setAutoMode('daily')">
                每天一张
              </button>
              <button :class="{ on: autoMode === 'interval' }" @click="setAutoMode('interval')">
                定时轮播
              </button>
              <button :class="{ on: autoMode === 'off' }" @click="setAutoMode('off')">关闭</button>
            </div>
            <div v-if="autoMode === 'interval'" class="row">
              <span>多久换一次</span>
              <select :value="interval" @change="changeInterval">
                <option v-for="o in intervalOptions" :key="o.secs" :value="o.secs">
                  {{ o.label }}
                </option>
              </select>
            </div>
            <div v-if="playback?.running" class="row">
              <span>状态</span>
              <button class="text-btn" @click="togglePause">
                {{ playback?.paused ? "已暂停 · 点此继续" : "运行中 · 点此暂停" }}
              </button>
            </div>
          </div>

          <div class="group">
            <div class="g-label">外观</div>
            <div class="row">
              <span>背景透明度</span>
              <span class="num">{{ transparency }}%</span>
            </div>
            <input
              class="range"
              type="range"
              min="0"
              max="80"
              v-model.number="transparency"
              @input="applyAppearance"
            />
            <div class="row">
              <span>毛玻璃模糊</span>
              <span class="num">{{ blurStrength }}px</span>
            </div>
            <input
              class="range"
              type="range"
              min="0"
              max="120"
              v-model.number="blurStrength"
              @input="applyAppearance"
            />
            <button class="wide-btn" @click="resetAppearance">恢复默认外观</button>
          </div>

          <div class="group">
            <div class="g-label">AI（可选，只用于「说一句话建口味」）</div>
            <div class="row">
              <span>DeepSeek Key</span>
              <span class="ok" :class="{ bad: !keyStatus }">{{ keyStatus ? "已配置" : "未配置" }}</span>
            </div>
            <button class="wide-btn" @click="openKeyModal">
              {{ keyStatus ? "更换 Key" : "配置 Key" }}
            </button>
          </div>

          <div class="group">
            <div class="g-label">其它</div>
            <button class="wide-btn" @click="restoreOriginal">还原我原来的壁纸</button>
            <button class="wide-btn danger" @click="quitApp">退出程序</button>
          </div>
        </div>
      </div>
    </Transition>

    <!-- 新建口味 -->
    <Transition name="modal">
      <div v-if="showCreate" class="modal-mask" @click.self="showCreate = false">
        <div class="modal">
          <template v-if="createStep === 'ask'">
            <div class="m-title">你想让桌面天天看到什么？</div>
            <div class="m-sub">用一句话说，我会把它变成一个会自己找新图的口味。</div>
            <input
              v-model="desire"
              class="m-input"
              placeholder="比如：极简灰调的山，别太暗"
              @keydown.enter="submitDesire"
            />
            <div class="chips">
              <button v-for="x in examples" :key="x" class="chip" @click="desire = x">{{ x }}</button>
            </div>
            <div v-if="buildError" class="m-error">{{ buildError }}</div>
            <div class="m-actions">
              <button class="text-btn" @click="showCreate = false">取消</button>
              <button class="m-primary" @click="submitDesire">开始建</button>
            </div>
          </template>

          <template v-else-if="createStep === 'key'">
            <div class="m-title">我需要一个 AI Key 才能听懂这句话</div>
            <div class="m-sub">只用来把中文描述翻译成搜索关键词，一次不到一分钱，Key 只存在你本机。</div>
            <button class="deepseek" @click="openDeepSeek">打开 DeepSeek 创建 Key <span>↗</span></button>
            <input
              v-model="keyInput"
              class="m-input"
              placeholder="粘贴 sk- 开头的 Key"
              @keydown.enter="saveKeyForCreate"
            />
            <div v-if="keyError" class="m-error">{{ keyError }}</div>
            <div class="m-actions">
              <button class="text-btn" @click="createStep = 'ask'">返回</button>
              <button class="m-primary" @click="saveKeyForCreate">验证并继续</button>
            </div>
          </template>

          <template v-else>
            <div class="m-building">
              <div class="spinner" />
              <div class="m-title">{{ buildHint }}</div>
              <div class="m-sub">「{{ desire }}」</div>
            </div>
            <div v-if="buildError" class="m-error">{{ buildError }}</div>
          </template>
        </div>
      </div>
    </Transition>

    <!-- 配置 Key -->
    <Transition name="modal">
      <div v-if="showKey" class="modal-mask" @click.self="showKey = false">
        <div class="modal">
          <div class="m-title">配置 AI Key</div>
          <div class="m-sub">只用于「说一句话建口味」，Key 只保存在你本机。</div>
          <button class="deepseek" @click="openDeepSeek">打开 DeepSeek 创建 Key <span>↗</span></button>
          <input
            v-model="keyOnlyInput"
            class="m-input"
            placeholder="粘贴 sk- 开头的 Key"
            @keydown.enter="saveKeyOnly"
          />
          <div v-if="keyOnlyError" class="m-error">{{ keyOnlyError }}</div>
          <div class="m-actions">
            <button class="text-btn" @click="showKey = false">取消</button>
            <button class="m-primary" @click="saveKeyOnly">验证并保存</button>
          </div>
        </div>
      </div>
    </Transition>

    <Transition name="toast">
      <div v-if="toast" class="toast">{{ toast }}</div>
    </Transition>
  </div>
</template>

<style scoped>
.win {
  position: relative;
  height: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg);
}
.bg-layer {
  position: absolute;
  inset: 0;
  z-index: 0;
  overflow: hidden;
}
.bg-img {
  position: absolute;
  inset: -10%;
  width: 120%;
  height: 120%;
  object-fit: cover;
  filter: blur(var(--bg-blur, 60px)) saturate(1.15) brightness(1.02);
}
.veil {
  position: absolute;
  inset: 0;
  z-index: 1;
  background: rgba(244, 243, 239, var(--veil, 0.6));
  transition: background-color 0.25s ease;
}
.bar {
  position: relative;
  z-index: 20;
  display: flex;
  align-items: center;
  padding: 0 14px 6px;
  height: 32px;
}
.brand {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 11.5px;
  font-weight: 600;
  letter-spacing: 0.04em;
  color: var(--ink-2);
}
.mark {
  width: 7px;
  height: 7px;
  border-radius: 2px;
  background: var(--accent);
  box-shadow: 0 0 0 3px rgba(47, 111, 127, 0.12);
}
.right {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 6px;
}
.auto {
  height: 26px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.5);
  backdrop-filter: blur(18px);
  border: 1px solid rgba(255, 255, 255, 0.55);
  font-size: 11px;
  color: var(--ink-2);
  transition: all 0.15s ease;
}
.auto:hover {
  background: rgba(255, 255, 255, 0.75);
}
.auto .led {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
}
.auto.off {
  color: var(--muted);
}
.auto.off .led {
  background: #c39a5e;
}
.icon-btn {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.5);
  backdrop-filter: blur(18px);
  border: 1px solid rgba(255, 255, 255, 0.55);
  display: grid;
  place-items: center;
  color: var(--muted);
  transition: all 0.15s ease;
}
.icon-btn svg {
  width: 14px;
  height: 14px;
}
.icon-btn:hover {
  color: var(--ink-2);
  background: rgba(255, 255, 255, 0.78);
}
.main {
  position: relative;
  z-index: 2;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

/* 口味菜单 */
.menu-mask {
  position: fixed;
  inset: 0;
  z-index: 30;
  background: rgba(16, 18, 19, 0.14);
  backdrop-filter: blur(2px);
  display: flex;
  justify-content: center;
  padding-top: 84px;
}
.pop-enter-active,
.pop-leave-active {
  transition: opacity 0.16s ease;
}
.pop-enter-active .menu,
.pop-leave-active .menu {
  transition: transform 0.22s cubic-bezier(0.22, 0.61, 0.36, 1), opacity 0.18s ease;
}
.pop-enter-from,
.pop-leave-to {
  opacity: 0;
}
.pop-enter-from .menu,
.pop-leave-to .menu {
  opacity: 0;
  transform: translateY(-6px) scale(0.98);
}
.menu {
  width: 280px;
  height: fit-content;
  background: rgba(255, 255, 255, 0.88);
  backdrop-filter: blur(40px) saturate(1.6);
  -webkit-backdrop-filter: blur(40px) saturate(1.6);
  border: 1px solid rgba(255, 255, 255, 0.7);
  border-radius: 16px;
  box-shadow: 0 24px 70px rgba(0, 0, 0, 0.22);
  padding: 7px;
}
.menu-head {
  font-size: 10px;
  letter-spacing: 0.16em;
  color: var(--muted);
  font-weight: 700;
  padding: 6px 9px 5px;
}
.menu-list {
  max-height: 300px;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.menu-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 30px;
  padding: 0 9px;
  border-radius: 9px;
  font-size: 12px;
  color: var(--ink-2);
  text-align: left;
  transition: background 0.14s ease;
}
.menu-item:hover {
  background: rgba(0, 0, 0, 0.045);
}
.menu-item.on {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}
.menu-item .n {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.menu-item .cnt {
  font-size: 10px;
  color: var(--muted-2);
  font-variant-numeric: tabular-nums;
}
.menu-item .cnt.zero {
  color: #b8863f;
}
.menu-item .x {
  width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  border-radius: 6px;
  color: var(--muted-2);
  opacity: 0;
  transition: all 0.14s ease;
}
.menu-item .x svg {
  width: 11px;
  height: 11px;
}
.menu-item:hover .x {
  opacity: 1;
}
.menu-item .x:hover {
  color: var(--danger);
  background: rgba(217, 83, 79, 0.1);
}
.menu-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-top: 1px solid rgba(0, 0, 0, 0.06);
  margin-top: 6px;
  padding: 6px 2px 0;
}
.menu-foot button {
  font-size: 11px;
  color: var(--accent);
  padding: 3px 7px;
  border-radius: 7px;
  transition: background 0.14s ease;
}
.menu-foot button:hover {
  background: var(--accent-soft);
}

/* 设置抽屉 */
.drawer-mask {
  position: fixed;
  inset: 0;
  background: rgba(16, 18, 19, 0.2);
  backdrop-filter: blur(2px);
  display: flex;
  justify-content: flex-end;
  z-index: 40;
}
.drawer {
  width: 320px;
  height: 100%;
  background: rgba(255, 255, 255, 0.9);
  backdrop-filter: blur(40px) saturate(1.5);
  -webkit-backdrop-filter: blur(40px) saturate(1.5);
  border-left: 1px solid rgba(255, 255, 255, 0.65);
  padding: 18px 20px;
  overflow: auto;
  box-shadow: -20px 0 60px rgba(0, 0, 0, 0.1);
}
.slide-enter-active,
.slide-leave-active {
  transition: opacity 0.2s ease;
}
.slide-enter-active .drawer,
.slide-leave-active .drawer {
  transition: transform 0.3s cubic-bezier(0.22, 0.61, 0.36, 1);
}
.slide-enter-from,
.slide-leave-to {
  opacity: 0;
}
.slide-enter-from .drawer,
.slide-leave-to .drawer {
  transform: translateX(24px);
}
.drawer-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 13px;
  font-weight: 650;
  margin-bottom: 14px;
}
.drawer-head button {
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: var(--muted);
  transition: background 0.14s ease;
}
.drawer-head button:hover {
  background: rgba(0, 0, 0, 0.05);
}
.drawer-head svg {
  width: 13px;
  height: 13px;
}
.group {
  padding: 12px 0;
  border-top: 1px solid rgba(0, 0, 0, 0.055);
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.g-label {
  font-size: 10px;
  letter-spacing: 0.12em;
  color: var(--muted);
  font-weight: 700;
}
.seg {
  display: flex;
  gap: 3px;
  background: rgba(0, 0, 0, 0.045);
  padding: 3px;
  border-radius: 10px;
}
.seg button {
  flex: 1;
  height: 26px;
  border-radius: 7px;
  font-size: 11px;
  color: var(--muted);
  transition: all 0.14s ease;
}
.seg button.on {
  background: #fff;
  color: var(--ink);
  font-weight: 600;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.08);
}
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11.5px;
  color: var(--ink-2);
}
.row select {
  font: inherit;
  font-size: 11px;
  border: 1px solid rgba(0, 0, 0, 0.08);
  border-radius: 8px;
  padding: 3px 6px;
  background: #fff;
}
.text-btn {
  color: var(--accent);
  font-size: 11px;
}
.text-btn:hover {
  text-decoration: underline;
}
.ok {
  color: var(--accent);
  font-weight: 600;
  font-size: 11px;
}
.ok.bad {
  color: var(--danger);
}
.num {
  color: var(--ink-2);
  font-weight: 600;
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}
.range {
  -webkit-appearance: none;
  appearance: none;
  width: 100%;
  height: 3px;
  border-radius: 3px;
  background: rgba(0, 0, 0, 0.1);
  outline: none;
  accent-color: var(--accent);
}
.range::-webkit-slider-thumb {
  -webkit-appearance: none;
  appearance: none;
  width: 13px;
  height: 13px;
  border-radius: 50%;
  background: #fff;
  border: 1px solid rgba(47, 111, 127, 0.55);
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.16);
}
.wide-btn {
  height: 30px;
  border-radius: 9px;
  border: 1px solid rgba(0, 0, 0, 0.07);
  background: rgba(255, 255, 255, 0.7);
  font-size: 11.5px;
  color: var(--ink-2);
  transition: all 0.14s ease;
}
.wide-btn:hover {
  border-color: rgba(47, 111, 127, 0.35);
  color: var(--accent);
}
.wide-btn.danger:hover {
  border-color: rgba(217, 83, 79, 0.4);
  color: var(--danger);
}

/* 弹窗 */
.modal-mask {
  position: fixed;
  inset: 0;
  z-index: 50;
  background: rgba(16, 18, 19, 0.32);
  backdrop-filter: blur(4px);
  display: flex;
  align-items: center;
  justify-content: center;
}
.modal-enter-active,
.modal-leave-active {
  transition: opacity 0.18s ease;
}
.modal-enter-active .modal,
.modal-leave-active .modal {
  transition: transform 0.26s cubic-bezier(0.22, 0.61, 0.36, 1), opacity 0.2s ease;
}
.modal-enter-from,
.modal-leave-to {
  opacity: 0;
}
.modal-enter-from .modal,
.modal-leave-to .modal {
  opacity: 0;
  transform: translateY(6px) scale(0.98);
}
.modal {
  width: min(400px, calc(100vw - 48px));
  background: rgba(255, 255, 255, 0.9);
  backdrop-filter: blur(36px) saturate(1.5);
  -webkit-backdrop-filter: blur(36px) saturate(1.5);
  border: 1px solid rgba(255, 255, 255, 0.7);
  border-radius: 16px;
  padding: 22px 22px 16px;
  box-shadow: 0 30px 80px rgba(0, 0, 0, 0.25);
  display: flex;
  flex-direction: column;
  gap: 11px;
}
.m-title {
  font-size: 15.5px;
  font-weight: 650;
  letter-spacing: -0.01em;
}
.m-sub {
  font-size: 11.5px;
  color: var(--muted);
  line-height: 1.7;
}
.m-input {
  height: 36px;
  border: 1px solid rgba(0, 0, 0, 0.08);
  border-radius: 10px;
  padding: 0 12px;
  font-size: 12px;
  background: rgba(255, 255, 255, 0.8);
  transition: border-color 0.15s ease;
}
.m-input:focus {
  border-color: var(--accent);
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.chip {
  font-size: 11px;
  color: var(--muted);
  border: 1px solid rgba(0, 0, 0, 0.07);
  background: rgba(255, 255, 255, 0.6);
  border-radius: 999px;
  padding: 4px 10px;
  transition: all 0.14s ease;
}
.chip:hover {
  border-color: rgba(47, 111, 127, 0.35);
  color: var(--accent);
  background: var(--accent-soft);
}
.m-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 2px;
}
.m-primary {
  height: 34px;
  padding: 0 18px;
  border-radius: 999px;
  background: var(--ink);
  color: #fff;
  font-size: 12px;
  font-weight: 600;
  transition: transform 0.16s ease;
}
.m-primary:hover {
  transform: translateY(-1px);
}
.m-error {
  font-size: 11px;
  color: var(--danger);
  line-height: 1.6;
  background: rgba(217, 83, 79, 0.07);
  border-radius: 8px;
  padding: 7px 9px;
}
.deepseek {
  height: 34px;
  border-radius: 9px;
  border: 1px solid rgba(0, 0, 0, 0.07);
  background: rgba(255, 255, 255, 0.7);
  font-size: 11.5px;
  color: var(--ink-2);
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  transition: all 0.14s ease;
}
.deepseek:hover {
  border-color: rgba(47, 111, 127, 0.35);
  color: var(--accent);
}
.m-building {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 12px 0 4px;
  text-align: center;
}
.spinner {
  width: 20px;
  height: 20px;
  border: 2px solid rgba(0, 0, 0, 0.1);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.18s ease, transform 0.24s cubic-bezier(0.22, 0.61, 0.36, 1);
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translate(-50%, 8px);
}
.toast {
  position: fixed;
  left: 50%;
  bottom: 18px;
  transform: translateX(-50%);
  background: rgba(16, 18, 19, 0.9);
  color: #fff;
  font-size: 11.5px;
  padding: 7px 14px;
  border-radius: 999px;
  box-shadow: 0 10px 28px rgba(0, 0, 0, 0.22);
  z-index: 60;
  max-width: 70vw;
  text-align: center;
}
</style>
