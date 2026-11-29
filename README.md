<p align="center">
  <img src="docs/promo-cover.jpg" width="720" alt="音乐触发器" />
</p>

# 音乐触发器

监听英雄联盟对局内的血量、死亡、复活、残局、团灭、多杀等事件，满足条件时自动播放你指定的本地音乐，并在屏幕右上角弹出 Lyricard 风格的同步歌词卡。Windows 托盘常驻，便携单文件。

**打 LOL 残血自动放歌，血量一低 BGM 就位。**

## ✨ 功能

- **7 种触发条件**：血量阈值 / 死亡 / 复活 / 残局（队友全灭仅你存活）/ 敌方团灭 / 我方团灭 / 多杀
- 每条规则 = 一个条件 + 一首本地歌曲，可加规则专属封面图；歌词取歌曲同目录同名 `.lrc`
- 歌词卡：标题 + 同步歌词（淡入淡出交叉过渡）+ 进度条；可拖动、鼠标穿透、背景颜色/透明度可调
- 拖拽排序规则；托盘常驻（设置 / 触发总开关 / 鼠标穿透 / 退出）；全局停止快捷键；开机自启
- 只读 Riot 官方 Live Client Data API（`127.0.0.1:2999`），**不注入进程、不读内存**，与 Vanguard 反作弊无冲突
- 国服（WeGame 启动）实测可用；需将 LOL 视频设置改为「无边框」模式才能看到歌词卡

## 🎬 演示

<p align="center">
  <img src="docs/settings-ui.png" width="720" alt="设置界面" />
</p>

*分镜预览见 [docs/storyboard-preview.png](docs/storyboard-preview.png)。*

演示歌曲：AIZO（King Gnu）/《雨爱》，版权归原作者，仅作功能演示。

## 📦 下载

前往 [Releases](../../releases) 下载便携版 `音乐触发器.exe`（单文件免安装，需系统自带 WebView2 运行时，Win11 默认内置）。

## 🚀 使用

1. 启动后托盘出现磁带图标，打开设置
2. 给规则选一首本地歌曲（可选同目录同名 `.lrc` 歌词、专属封面）
3. LOL 视频设置改为「无边框」模式
4. 进对局——血量跌破阈值、死亡、复活、团灭……该来的 BGM 就来了

## 🔒 隐私与安全

- 数据只来自 Riot 官方 Live Client Data API（本机 443 回环），无遥测、无账号、不上传任何数据
- 设计决策与理由见 [docs/adr](docs/adr)；术语表见 [GLOSSARY.md](GLOSSARY.md)

## 🛠 开发

```bash
npm install
npm run tauri dev    # 需 Rust toolchain + WebView2
npm run tauri build  # 便携/安装包
# 便携版单 exe 也可手动构建（必须带 custom-protocol feature，否则 exe 仍指向 localhost devUrl）：
npm run build && cargo build --release --features tauri/custom-protocol
```

技术栈：Tauri 2（Rust 轮询/触发引擎/托盘）+ Svelte 5（歌词卡/设置界面），决策记录见 [docs/adr](docs/adr)。

## 🤖 AI 参与

- 本项目由 AI（智谱 GLM，ZCode CLI）辅助完成设计与全部代码实现
- 应用图标由 AI 生成（即梦 AI）
- 宣传片素材参考个人剪辑工程，成片中的演示歌曲版权归原作者

## 🗺 Roadmap

- 三角洲行动适配：已调研并暂停（无官方数据接口；屏幕识别路线已设计并归档于 [ADR-0003](docs/adr/0003-delta-force-adaptation-paused.md)，待可用数据源后恢复）

## 📄 许可

[MIT](LICENSE)
