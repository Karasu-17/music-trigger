<script lang="ts">
  import { convertFileSrc, invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
  import { dragHandleZone, dragHandle } from 'svelte-dnd-action';
  import { onMount } from 'svelte';

  interface Rule {
    id: string;
    game: string;
    enabled: boolean;
    condition: { type: 'hp' | 'death' | 'respawn' | 'soloStanding' | 'enemyAce' | 'allyAce' | 'multiKill'; threshold?: number };
    songPath: string | null;
    iconPath: string | null;
    title: string | null;
  }
  interface Config {
    masterEnabled: boolean;
    volume: number;
    cardPos: [number, number] | null;
    cardClickThrough: boolean;
    albumImage: string | null;
    cardBgColor: string;
    cardBgOpacity: number;
    stopShortcut: string;
    rules: Rule[];
  }

  let cfg = $state<Config | null>(null);
  let inGame = $state(false);
  let auto = $state(false);
  let capturing = $state(false);

  // 捕获按键组合 → accelerator 字符串；无修饰键或按键不支持时忽略
  function fmtKey(e: KeyboardEvent): string | null {
    const mods: string[] = [];
    if (e.ctrlKey) mods.push('Ctrl');
    if (e.altKey) mods.push('Alt');
    if (e.shiftKey) mods.push('Shift');
    if (e.metaKey) mods.push('Super');
    if (mods.length === 0) return null;
    let key = e.key;
    if (key === ' ') key = 'Space';
    else if (key.length === 1) key = key.toUpperCase();
    else if (!/^(F[1-9]|F1[0-2])$/.test(key) && !['Enter', 'Tab', 'Backspace', 'Delete', 'Home', 'End', 'Insert', 'PageUp', 'PageDown', 'Up', 'Down', 'Left', 'Right'].includes(key)) return null;
    return `${mods.join('+')}+${key}`;
  }

  function onCapture(e: KeyboardEvent): void {
    e.preventDefault();
    if (e.key === 'Escape') {
      capturing = false;
      return;
    }
    const acc = fmtKey(e);
    if (!acc || !cfg) return;
    cfg.stopShortcut = acc;
    capturing = false;
    save();
  }

  function fileName(p: string): string {
    return p.split(/[\\/]/).pop() ?? p;
  }

  async function save(): Promise<void> {
    if (!cfg) return;
    await invoke('save_config', { config: cfg }); // 广播给歌词卡（音量等实时生效）
  }

  async function pickFile(kind: 'audio' | 'image'): Promise<string | null> {
    return invoke<string | null>('pick_file', { kind }).catch(() => null);
  }

  async function pickSong(r: Rule): Promise<void> {
    const path = await pickFile('audio');
    if (path) {
      r.songPath = path;
      if (!r.title) r.title = fileName(path).replace(/\.[^.]+$/, '');
      await save();
    }
  }

  async function pickIcon(r: Rule): Promise<void> {
    const path = await pickFile('image');
    if (path) {
      r.iconPath = path;
      await save();
    }
  }

  async function pickCover(): Promise<void> {
    if (!cfg) return;
    const path = await pickFile('image');
    if (path) {
      cfg.albumImage = path;
      await save();
    }
  }

  function addRule(): void {
    if (!cfg) return;
    cfg.rules.push({
      id: crypto.randomUUID(),
      game: 'lol',
      enabled: true,
      condition: { type: 'hp', threshold: 50 },
      songPath: null,
      iconPath: null,
      title: null
    });
    save();
  }

  function delRule(i: number): void {
    if (!cfg) return;
    cfg.rules.splice(i, 1);
    save();
  }

  // —— 拖拽排序：svelte-dnd-action（拖动握柄触发，consider 预览、finalize 落盘）——
  function onDndConsider(e: CustomEvent): void {
    if (!cfg) return;
    cfg.rules = (e.detail as { items: Rule[] }).items;
  }

  function onDndFinalize(e: CustomEvent): void {
    if (!cfg) return;
    cfg.rules = (e.detail as { items: Rule[] }).items;
    save();
  }

  async function testRule(r: Rule): Promise<void> {
    await invoke('test_trigger', { ruleId: r.id }).catch((e: string) => alert(e));
  }

  async function toggleAuto(): Promise<void> {
    if (auto) await enable();
    else await disable();
  }

  onMount(async () => {
    cfg = await invoke('get_config');
    auto = await isEnabled();
    listen<{ inGame: boolean }>('game-state', (e) => (inGame = e.payload.inGame));
  });
</script>

<!-- 捕获模式挂载全局按键监听（svelte:window 必须在顶层，不能进任何块） -->
<svelte:window onkeydown={capturing ? onCapture : undefined} />

{#if cfg}
  <main>
    <header>
      <h1 class="page-title">音乐触发器</h1>
      <span class="status" class:live={inGame}>{inGame ? '● LOL 对局进行中' : '○ 未检测到对局'}</span>
      <label class="master" class:on={cfg.masterEnabled}>
        <input type="checkbox" bind:checked={cfg.masterEnabled} onchange={save} />
        触发{cfg.masterEnabled ? '已开启' : '已关闭'}
      </label>
    </header>
    <div class="hazard"></div>

    <section>
      <h2><i></i>触发规则<em>TRIGGERS</em></h2>
      <div
        class="rules"
        use:dragHandleZone={{
          items: cfg.rules,
          flipDurationMs: 220,
          debug: true,
          dropTargetStyle: {
            outline: '1px dashed rgba(255, 212, 0, 0.3)',
            borderRadius: '8px',
            backgroundColor: 'rgba(58, 56, 57, 0.3)'
          }
        }}
        onconsider={onDndConsider}
        onfinalize={onDndFinalize}
      >
        {#each cfg.rules as r, i (r.id)}
          <div class="rule" class:off={!r.enabled}>
            <button
              class="grip"
              title="拖动排序"
              aria-label="拖动排序"
              use:dragHandle
              onpointerdown={(e) => {
                // 库的握柄用 mousedown 使能拖拽，而 pointerdown 先于 mousedown：
                // 在此合成 mousedown 预热武装状态，保证首次按下即可拖动
                e.currentTarget.dispatchEvent(new MouseEvent('mousedown', {
                  bubbles: true,
                  cancelable: true,
                  clientX: e.clientX,
                  clientY: e.clientY,
                  button: 0
                }));
              }}
            >
              <svg viewBox="0 0 10 14" width="10" height="14" aria-hidden="true">
                {#each [[2.5, 2], [7.5, 2], [2.5, 7], [7.5, 7], [2.5, 12], [7.5, 12]] as dot}
                  <circle cx={dot[0]} cy={dot[1]} r="1.4" fill="currentColor" />
                {/each}
              </svg>
            </button>
            <input type="checkbox" bind:checked={r.enabled} onchange={save} title="启用" />
            <select bind:value={r.condition.type} onchange={save}>
              <option value="hp">血量阈值</option>
              <option value="death">死亡</option>
              <option value="respawn">复活</option>
              <option value="soloStanding">残局（仅你存活）</option>
              <option value="enemyAce">敌方团灭</option>
              <option value="allyAce">我方团灭</option>
              <option value="multiKill">多杀</option>
            </select>
            {#if r.condition.type === 'hp'}
              <span class="threshold">
                <input class="num" type="number" min="1" max="99" value={r.condition.threshold ?? 50}
                  onchange={(e) => { r.condition.threshold = Number(e.currentTarget.value); save(); }} />
                <b>%</b>
              </span>
            {/if}
            {#if r.iconPath}
              <img class="thumb" src={convertFileSrc(r.iconPath)} alt="" draggable="false" />
            {/if}
            <span class="song" title={r.songPath ?? ''}>{r.songPath ? (r.title ?? fileName(r.songPath)) : '未配置歌曲'}</span>
            <button class="ghost" onclick={() => pickIcon(r)}>封面</button>
            <button class="ghost" onclick={() => pickSong(r)}>选曲</button>
            <button class="ghost warn" onclick={() => testRule(r)}>试触发</button>
            <button class="icon" title="删除规则" aria-label="删除规则" onclick={() => delRule(i)}>
              <svg viewBox="0 0 14 14" width="12" height="12" aria-hidden="true">
                <path d="M2 2l10 10M12 2L2 12" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
              </svg>
            </button>
          </div>
        {/each}
      </div>
      <button class="add" onclick={addRule}>添加规则</button>
    </section>

    <section>
      <h2><i></i>歌词卡<em>LYRICARD</em></h2>
      <div class="row">
        <label class="switch"><input type="checkbox" bind:checked={cfg.cardClickThrough} onchange={save} /> 鼠标穿透</label>
        <label class="slider">音量 <input type="range" min="0" max="1" step="0.05" bind:value={cfg.volume} onchange={save} /> <b>{Math.round(cfg.volume * 100)}%</b></label>
        <label class="slider">背景透明度 <input type="range" min="0" max="1" step="0.05" bind:value={cfg.cardBgOpacity} onchange={save} /> <b>{Math.round(cfg.cardBgOpacity * 100)}%</b></label>
        <label class="switch">背景颜色 <input class="color" type="color" bind:value={cfg.cardBgColor} onchange={save} /></label>
        <label class="switch">默认封面 {cfg.albumImage ? fileName(cfg.albumImage) : '未设置'} <button class="ghost" onclick={pickCover}>选图</button></label>
      </div>
      <div class="row">
        <label class="switch">
          停止快捷键 <b class="key">{capturing ? '按下新组合键…' : cfg.stopShortcut}</b>
          <button class="ghost" onclick={() => (capturing = !capturing)}>{capturing ? '取消' : '修改'}</button>
        </label>
      </div>
      <p class="sub">穿透开启时卡片不挡操作、不可拖动；快捷键全局生效，需带 Ctrl/Alt/Shift 修饰键</p>
    </section>

    <section>
      <h2><i></i>通用<em>GENERAL</em></h2>
      <div class="row">
        <label class="switch"><input type="checkbox" bind:checked={auto} onchange={toggleAuto} /> 开机自启</label>
      </div>
    </section>

    <footer>
      <p class="hint">
        需将 LoL 视频设置改为「无边框」模式才能看到歌词卡；歌词取歌曲同目录同名 .lrc 文件，没有则只显示标题和进度条。
      </p>
    </footer>
  </main>
{/if}

<style>
  main {
    min-height: 100vh;
    box-sizing: border-box;
    padding: 18px 24px;
    background: #141313;
    color: #f2f1ef;
    font-family: 'Segoe UI', 'Microsoft YaHei', sans-serif;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    /* 原生控件（select 弹层 / 日期等）跟随暗色 */
    color-scheme: dark;
  }
  /* 隐藏数字输入框的原生上下箭头（背景色突兀），手输/方向键仍可用 */
  .num::-webkit-inner-spin-button,
  .num::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
  .num {
    appearance: textfield;
    -moz-appearance: textfield;
  }
  main :global(::selection) {
    background: #ffd400;
    color: #141313;
  }

  header {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  h1 {
    font-size: 18px;
    font-weight: 700;
    margin: 0;
  }
  /* 双斜杠黄标（酒单食谱同款 page-title 语汇） */
  .page-title {
    position: relative;
    padding-left: 18px;
  }
  .page-title::before {
    content: '';
    position: absolute;
    left: 0;
    top: 2px;
    bottom: 2px;
    width: 6px;
    background: #ffd400;
    transform: skewX(-12deg);
  }
  .page-title::after {
    content: '';
    position: absolute;
    left: 11px;
    top: 7px;
    bottom: 7px;
    width: 3px;
    background: #6b6455;
    transform: skewX(-12deg);
  }
  .status {
    flex: 1;
    font-size: 11px;
    letter-spacing: 0.14em;
    color: #8e8c84;
  }
  .status.live {
    color: #ffd400;
  }
  .master {
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    padding: 6px 14px;
    border: 1px solid #55524d;
    border-radius: 4px;
    background: #262425;
    color: #9a9891;
    font-weight: 600;
  }
  .master.on {
    border-color: rgba(255, 212, 0, 0.4);
    background: rgba(255, 212, 0, 0.09);
    color: #ffd400;
  }

  /* 警示斜纹条 */
  .hazard {
    height: 4px;
    margin: 10px 0 2px;
    background: repeating-linear-gradient(-45deg, #ffd400 0 9px, #151515 9px 18px);
    opacity: 0.85;
  }

  section {
    padding: 14px 0 12px;
    border-bottom: 1px solid #2b2a28;
  }
  h2 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 14px;
    font-weight: 700;
    color: #f2f1ef;
    margin: 0 0 10px;
  }
  h2 i {
    width: 8px;
    height: 14px;
    background: #ffd400;
    align-self: center;
  }
  h2 em {
    font-style: normal;
    font-size: 10px;
    letter-spacing: 0.22em;
    color: #8e8c84;
    font-weight: 400;
  }

  .rules {
    display: flex;
    flex-direction: column;
    /* 首次按下不灵的常见原因：文本选择拖拽抢占 → 统一禁掉 */
    user-select: none;
  }
  .rule {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-bottom: 1px dashed #3a3839;
  }
  .rule:last-child {
    border-bottom: none;
  }
  .rule:hover {
    background: #3a3839;
  }
  .rule.off .song {
    color: #6b6962;
    text-decoration: line-through;
  }
  .grip {
    cursor: grab;
    background: transparent;
    border: none;
    color: #8e8c84;
    display: flex;
    align-items: center;
    padding: 6px 4px;
    touch-action: none;
  }
  .grip:hover {
    color: #ffd400;
  }
  .grip:active {
    cursor: grabbing;
  }
  select,
  .num {
    background: #262425;
    color: inherit;
    border: 1px solid #55524d;
    border-radius: 3px;
    padding: 4px 8px;
  }
  .num {
    width: 46px;
    padding: 4px 6px;
  }
  .threshold {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .threshold b {
    color: #ffd400;
    font-weight: 600;
  }
  .thumb {
    width: 20px;
    height: 20px;
    border-radius: 3px;
    object-fit: cover;
    border: 1px solid #55524d;
    flex: none;
  }
  .song {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: #f2f1ef;
  }
  input[type='checkbox'] {
    accent-color: #ffd400;
  }
  input[type='range'] {
    accent-color: #ffd400;
  }
  select:focus-visible,
  input:focus-visible,
  button:focus-visible {
    outline: 2px solid #ffd400;
    outline-offset: 1px;
  }

  button {
    cursor: pointer;
    border: 1px solid #55524d;
    border-radius: 3px;
    padding: 4px 12px;
    font-size: 12px;
    background: #262425;
    color: #f2f1ef;
  }
  button:hover {
    background: #3a3839;
    border-color: #6b6455;
  }
  .ghost.warn {
    color: #ffd400;
    border-color: rgba(255, 212, 0, 0.4);
    background: rgba(255, 212, 0, 0.09);
  }
  .ghost.warn:hover {
    background: rgba(255, 212, 0, 0.18);
  }
  .icon {
    background: transparent;
    border-color: transparent;
    color: #9a9891;
    display: flex;
    align-items: center;
    padding: 5px;
  }
  .icon:hover {
    color: #ff7b6b;
    background: rgba(255, 123, 107, 0.1);
    border-color: #6b3a34;
  }
  .add {
    margin-top: 10px;
    background: #ffd400;
    border-color: #ffd400;
    color: #141313;
    font-weight: 700;
    padding: 6px 16px;
  }
  .add:hover {
    background: #ffe34d;
    border-color: #ffe34d;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 26px;
    padding: 5px 10px;
    flex-wrap: wrap;
  }
  .switch,
  .slider {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    color: #d8d6d0;
  }
  .slider input[type='range'] {
    width: 120px;
  }
  .slider b {
    color: #ffd400;
    font-weight: 600;
  }
  .color {
    width: 30px;
    height: 24px;
    padding: 0;
    border: 1px solid #55524d;
    border-radius: 3px;
    background: #262425;
    cursor: pointer;
  }
  .key {
    color: #ffd400;
    font-weight: 600;
    font-family: Consolas, 'Courier New', monospace;
  }
  .sub {
    margin: 4px 10px 0;
    font-size: 12px;
    color: #8e8c84;
  }

  .hint {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.7;
    color: #8e8c84;
  }
</style>
