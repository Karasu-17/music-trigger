# 应用框架采用 Tauri 2 + Svelte 5

状态：accepted

## 决策

桌面端整体采用 Tauri 2（Rust 侧负责托盘、轮询、触发引擎），UI 层采用 Svelte 5 + Vite + TypeScript（歌词卡窗口 + 设置窗口）。

## 背景

歌词卡的透明置顶悬浮窗、毛玻璃质感和歌词滚动是 Web 技术的主场；同时用户明确要求"启动占内存小"。

## 取舍

- 相比 Electron：内存占用 ~60-100MB vs 150-250MB；代价是需要 Rust 工具链、UI 生态资料略少。
- 相比 C#/WPF（Lyricard 同路线）：零依赖单 exe 更干净，但手写 UI 工作量大，复刻卡片视觉效率低。
- 相比 Vue/React：Svelte 编译期运行时消失，包体最小；代价是生态小，但本项目 UI 复杂度（一张卡片 + 一个规则表单）远未触及生态边界。
