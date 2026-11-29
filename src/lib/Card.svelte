<script lang="ts">
  import { convertFileSrc, invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';

  interface TriggerPayload {
    ruleId: string;
    songPath: string;
    title: string | null;
    iconPath: string | null;
  }
  interface LyricLine {
    time: number;
    text: string;
  }

  let visible = $state(false);
  let title = $state('');
  let lines = $state<LyricLine[]>([]);
  let cur = $state(-1);
  let progress = $state(0);
  let volume = $state(0.8);
  let album = $state('');
  let ruleIcon = $state('');
  let defaultCover = $state('');
  let cardBg = $state('#808080');
  let cardOpacity = $state(0.1);
  // 双槽交叉淡化：新旧句各占一个常驻槽位，靠 class 切换触发 CSS 过渡
  let slots = $state([
    { text: '', on: false },
    { text: '', on: false }
  ]);
  let activeSlot = $state(0);

  let audio: HTMLAudioElement | null = null;
  let raf = 0;

  // #RRGGBB → rgba()，异常时回退中性灰
  function bgStyle(): string {
    const m = /^#([0-9a-f]{6})$/i.exec(cardBg);
    if (!m) return 'rgba(128, 128, 128, 1)';
    const n = parseInt(m[1], 16);
    return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${cardOpacity})`;
  }

  // LRC 行解析：支持一行多个时间戳，忽略 [ti:xx] 等元数据标签
  function parseLrc(text: string): LyricLine[] {
    return text
      .split(/\r?\n/)
      .flatMap((line) => {
        const stamps = [...line.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)].map(
          (m) => Number(m[1]) * 60 + Number(m[2])
        );
        const content = line.replace(/\[[^\]]*\]/g, '').trim();
        return stamps.map((time) => ({ time, text: content }));
      })
      .filter((l) => l.text !== '')
      .sort((a, b) => a.time - b.time);
  }

  function fileName(p: string): string {
    return p.split(/[\\/]/).pop() ?? p;
  }

  function indexAt(t: number): number {
    let i = -1;
    for (let k = 0; k < lines.length; k++) {
      if (lines[k].time <= t) i = k;
      else break;
    }
    return i;
  }

  function tick(): void {
    if (!audio || !audio.src) return;
    progress = audio.duration ? audio.currentTime / audio.duration : 0;
    cur = indexAt(audio.currentTime);
    raf = requestAnimationFrame(tick);
  }

  // cur 变化 → 新句写入交替槽位（.on 类切换触发 CSS 交叉淡化）
  $effect(() => {
    if (cur < 0 || lines.length === 0) {
      slots = slots.map((s) => ({ ...s, on: false }));
      return;
    }
    const text = lines[cur]?.text ?? '';
    if (text === slots[activeSlot].text) return;
    const next = 1 - activeSlot;
    slots = slots.map((s, i) => (i === next ? { text, on: true } : { ...s, on: false }));
    activeSlot = next;
  });

  async function onTrigger(payload: TriggerPayload): Promise<void> {
    title = payload.title ?? fileName(payload.songPath).replace(/\.[^.]+$/, '');
    // 歌词 = 音频同目录同名 .lrc；没有就只显示标题+进度条
    try {
      const resp = await fetch(convertFileSrc(payload.songPath.replace(/\.[^.]+$/, '.lrc')));
      lines = resp.ok ? parseLrc(await resp.text()) : [];
    } catch {
      lines = [];
    }
    ruleIcon = payload.iconPath ?? '';
    album = ruleIcon || defaultCover;
    await invoke('show_card');
    if (!audio) return;
    cancelAnimationFrame(raf);
    audio.src = convertFileSrc(payload.songPath);
    audio.volume = volume;
    cur = -1;
    progress = 0;
    visible = true;
    try {
      await audio.play();
      raf = requestAnimationFrame(tick);
    } catch {
      await end(); // 文件损坏/缺失等，直接淡出
    }
  }

  async function end(): Promise<void> {
    cancelAnimationFrame(raf);
    if (audio) audio.pause();
    visible = false; // 触发 CSS 淡出
    await new Promise((r) => setTimeout(r, 400));
    if (audio) {
      audio.removeAttribute('src');
      audio.load();
    }
    // 播完/出错时记录卡片位置，下次原位显示
    const p = await getCurrentWindow().outerPosition();
    await invoke('save_card_position', { x: p.x, y: p.y }).catch(() => {});
    getCurrentWindow().hide();
  }

  onMount(() => {
    audio = new Audio();
    audio.addEventListener('ended', () => end());
    audio.addEventListener('error', () => {
      if (audio?.src) end();
    });
    invoke<{
      volume: number;
      albumImage: string | null;
      cardBgColor: string;
      cardBgOpacity: number;
    }>('get_config')
      .then((c) => {
        volume = c.volume;
        defaultCover = c.albumImage ?? '';
        album = ruleIcon || defaultCover;
        cardBg = c.cardBgColor;
        cardOpacity = c.cardBgOpacity;
      })
      .catch(() => {});
    listen<TriggerPayload>('trigger-fired', (e) => onTrigger(e.payload));
    // 全局快捷键（默认 Alt+`）通知停止
    listen('card-stop', () => {
      if (audio && audio.src) end();
    });
    listen<{
      volume: number;
      albumImage: string | null;
      cardBgColor: string;
      cardBgOpacity: number;
    }>('config-changed', (e) => {
      volume = e.payload.volume;
      defaultCover = e.payload.albumImage ?? '';
      album = ruleIcon || defaultCover;
      cardBg = e.payload.cardBgColor;
      cardOpacity = e.payload.cardBgOpacity;
      if (audio) audio.volume = volume;
    });
  });
</script>

<div class="card" class:visible style:background={bgStyle()} data-tauri-drag-region>
  <div class="body" data-tauri-drag-region>
    <div class="head" data-tauri-drag-region>
      <div class="title">{title}</div>
    </div>
    <div class="lyrics" data-tauri-drag-region>
      {#each slots as s, i}
        <div class="cur" class:on={s.on}>{s.text}</div>
      {/each}
      {#if cur + 1 < lines.length}
        <div class="next">{lines[cur + 1].text}</div>
      {/if}
    </div>
    <div class="bar" data-tauri-drag-region>
      <div class="fill" style:width="{progress * 100}%"></div>
    </div>
  </div>
  {#if album}
    <img class="cover" src={convertFileSrc(album)} alt="" draggable="false" onerror={() => (album = '')} />
  {/if}
</div>

<style>
  .card {
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 12px;
    padding: 14px 18px;
    border-radius: 14px;
    border: 1px solid rgba(255, 255, 255, 0.09);
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.45), inset 0 1px 0 rgba(255, 255, 255, 0.06);
    color: #fff;
    font-family: 'Segoe UI', 'Microsoft YaHei', system-ui, sans-serif;
    user-select: none;
    cursor: move;
    opacity: 0;
    transform: translateY(-14px);
    transition: opacity 0.35s ease, transform 0.35s ease;
    overflow: hidden;
  }
  .card.visible {
    opacity: 1;
    transform: translateY(0);
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: right;
  }

  .head {
    display: flex;
    align-items: center;
  }
  .title {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    line-height: 1.35;
    letter-spacing: 0.12em;
    color: rgba(255, 255, 255, 0.62);
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.4);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .lyrics {
    position: relative;
    height: 48px;
  }
  .cur {
    position: absolute;
    left: 0;
    right: 0;
    top: 4px;
    font-size: 17px;
    font-weight: 600;
    line-height: 1.35;
    text-shadow: 0 2px 6px rgba(0, 0, 0, 0.5);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    opacity: 0;
    transform: translateY(10px);
    transition: opacity 0.45s ease, transform 0.45s ease;
  }
  .cur.on {
    opacity: 1;
    transform: translateY(0);
  }
  .next {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    font-size: 12px;
    line-height: 1.35;
    color: rgba(255, 255, 255, 0.5);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .bar {
    height: 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.14);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    border-radius: 2px;
    background: linear-gradient(90deg, #7c5cff, #4f9dff);
    transition: width 0.25s linear;
  }

  .cover {
    flex: none;
    width: 56px;
    height: 56px;
    border-radius: 10px;
    object-fit: cover;
    border: 1px solid rgba(255, 255, 255, 0.12);
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35);
  }
</style>
