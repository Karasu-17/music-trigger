//! 配置结构定义与持久化（app_data_dir/config.json，UTF-8）

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// 托盘上的触发总开关
    pub master_enabled: bool,
    /// 全局音乐音量 0.0 ~ 1.0
    pub volume: f64,
    /// 歌词卡窗口位置（物理像素），None 时首次显示自动摆到主屏右上角
    pub card_pos: Option<(i32, i32)>,
    /// 歌词卡鼠标穿透：开启后整卡点击穿透，停止播放用全局快捷键
    pub card_click_through: bool,
    /// 专辑封面图路径；文件失效时卡片不显示封面
    pub album_image: Option<String>,
    /// 歌词卡背景颜色（#RRGGBB）
    pub card_bg_color: String,
    /// 歌词卡背景不透明度 0.0 ~ 1.0
    pub card_bg_opacity: f64,
    /// 停止播放的全局快捷键（accelerator 写法）
    pub stop_shortcut: String,
    pub rules: Vec<Rule>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            master_enabled: true,
            volume: 0.8,
            card_pos: None,
            card_click_through: false,
            album_image: Some("D:\\壁纸\\a833c08c640d02b57a14fa0caa34b98c703cbcfb5b13b7c1374e41f232ea77b8.webp".into()),
            card_bg_color: "#808080".into(),
            card_bg_opacity: 0.1,
            stop_shortcut: "Alt+`".into(),
            // 预置三条规则（参考原 mod），歌曲文件由用户在设置里选择
            rules: vec![
                Rule {
                    id: "half-hp".into(),
                    game: "lol".into(),
                    enabled: true,
                    condition: Condition::Hp { threshold: 50.0 },
                    song_path: None,
                    icon_path: None,
                    title: Some("Aizo".into()),
                },
                Rule {
                    id: "low-hp".into(),
                    game: "lol".into(),
                    enabled: true,
                    condition: Condition::Hp { threshold: 25.0 },
                    song_path: None,
                    icon_path: None,
                    title: Some("雨姜DJ版".into()),
                },
                Rule {
                    id: "death".into(),
                    game: "lol".into(),
                    enabled: true,
                    condition: Condition::Death,
                    song_path: None,
                    icon_path: None,
                    title: Some("关羽之歌".into()),
                },
            ],
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    /// 所属游戏，触发引擎与游戏无关；当前只有 "lol"
    pub game: String,
    pub enabled: bool,
    pub condition: Condition,
    pub song_path: Option<String>,
    /// 规则专属封面图；None 时用全局默认封面
    pub icon_path: Option<String>,
    /// 显示用歌名，None 时前端取文件名
    pub title: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Condition {
    /// 血量百分比跌至阈值及以下时触发
    Hp { threshold: f64 },
    /// 死亡事件触发
    Death,
    /// 死亡后复活瞬间触发
    Respawn,
    /// 残局：队友全部阵亡、仅你存活的瞬间
    SoloStanding,
    /// 敌方全灭的瞬间（无论你是否存活）
    EnemyAce,
    /// 我方全灭的瞬间
    AllyAce,
    /// 你打出多杀（双杀及以上）时触发
    MultiKill,
}

impl Config {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).expect("配置序列化失败");
        std::fs::write(path, json)
    }
}
