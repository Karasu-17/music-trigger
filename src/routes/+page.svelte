<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Card from '$lib/Card.svelte';
  import Settings from '$lib/Settings.svelte';

  // 同一份前端，两个窗口按窗口 label 区分视图
  const view = getCurrentWindow().label;
</script>

{#if view === 'card'}
  <Card />
{:else}
  <Settings />
{/if}
