use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use voicekey_core::account::Login;
use voicekey_core::learn::RecentInsertions;
use voicekey_core::lexicon::{self, Rule};
use voicekey_core::util::{data_file, PunctuationMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Doubao,
    Wetype,
    Qwen,
    Baidu,
    Sogou,
    Iflytek,
    Chatterfly,
    QwenApp,
    Bageshuo,
    Offline,
    WetypeOffline,
    All,
}

impl Channel {
    pub fn id(self) -> &'static str {
        match self {
            Channel::Doubao => "doubao",
            Channel::Wetype => "wetype",
            Channel::Qwen => "qwen",
            Channel::Baidu => "baidu",
            Channel::Sogou => "sogou",
            Channel::Iflytek => "iflytek",
            Channel::Chatterfly => "chatterfly",
            Channel::QwenApp => "qwenapp",
            Channel::Bageshuo => "bageshuo",
            Channel::Offline => "offline",
            Channel::WetypeOffline => "wetypeoffline",
            Channel::All => "all",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Channel::Doubao => "豆包输入法",
            Channel::Wetype => "微信输入法",
            Channel::Qwen => "千问输入法",
            Channel::Baidu => "百度输入法",
            Channel::Sogou => "搜狗输入法",
            Channel::Iflytek => "讯飞输入法",
            Channel::Chatterfly => "Chatterfly",
            Channel::QwenApp => "千问 App",
            Channel::Bageshuo => "叭哥说",
            Channel::Offline => "豆包离线",
            Channel::WetypeOffline => "微信离线",
            Channel::All => "多渠道（说完挑选）",
        }
    }

    /// 需要登录官方账号的渠道
    pub fn login(self) -> Option<&'static Login> {
        match self {
            Channel::QwenApp => Some(&voicekey_core::qwenapp::LOGIN),
            Channel::Bageshuo => Some(&voicekey_core::bageshuo::LOGIN),
            _ => None,
        }
    }

    /// 当前平台可用的识别渠道（不含「全部」）
    pub fn engines() -> Vec<Channel> {
        let mut v = vec![Channel::Doubao, Channel::Wetype, Channel::Qwen, Channel::Baidu, Channel::Sogou, Channel::Iflytek, Channel::Chatterfly, Channel::QwenApp, Channel::Bageshuo];
        if crate::offline::SUPPORTED {
            v.push(Channel::Offline);
        }
        v.push(Channel::WetypeOffline);
        v
    }

    pub fn available() -> Vec<Channel> {
        let mut v = Self::engines();
        v.push(Channel::All);
        v
    }
}

/// 点按快捷键：单个修饰键（区分左右）或 修饰键+按键 组合
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub code: u32,
    pub mods: u8,
    pub name: String,
}

impl Shortcut {
    pub fn is_modifier(&self) -> bool {
        voicekey_platform::modifier(self.code).is_some()
    }

    pub fn title(&self) -> String {
        voicekey_platform::mods_prefix(self.mods) + &self.name
    }
}

/// 自定义长按组合：键码（修饰键区分左右）
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo {
    pub codes: Vec<u32>,
    pub name: String,
}

pub const CUSTOM_HOLD: &str = "custom";
const LOWER_SYSTEM_VOLUME_PERCENT_MIN: u8 = 20;
const LOWER_SYSTEM_VOLUME_PERCENT_MAX: u8 = 100;
const LOWER_SYSTEM_VOLUME_PERCENT_STEP: u8 = 5;
const LOWER_SYSTEM_VOLUME_PERCENT_DEFAULT: u8 = 70;
const HISTORY_LIMIT_MAX: u32 = 100;
const HISTORY_LIMIT_DEFAULT: u32 = 20;

/// 「无」保留字：音效逐事件的显式停用取值
pub const NONE: &str = "none";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PickPanelStart {
    Collapsed,
    #[default]
    Expanded,
    #[serde(other)]
    Remember,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub channel: Channel,
    /// 预设键 id，或 CUSTOM_HOLD 表示使用 hold_combo
    pub hold_key: String,
    pub hold_combo: Option<Combo>,
    pub tap_shortcut: Option<Shortcut>,
    pub silence: f64,
    /// 点按模式静音后自动结束；关闭后只能再点一次结束
    pub silence_stop: bool,
    pub streaming: bool,
    pub live_text: bool,
    pub mic: String,
    /// 多渠道模式下同时识别的渠道（至少 2 个）
    pub multi: Vec<Channel>,
    /// 仅在新多渠道会话开始时读取，不强制改变本轮的布局。新安装与缺此字段的老配置都默认展开。
    pub pick_panel_start: PickPanelStart,
    /// 最近一次手动收展，从未手动收展时为展开；自动展开、自动上屏或取消后隐藏窗口不修改它。
    pick_panel_last_expanded: bool,
    /// 候选框上次选中的渠道，下次默认聚焦
    pub last_pick: Option<Channel>,
    /// 候选框各渠道上屏次数，次数多的排前
    pub pick_counts: HashMap<Channel, u32>,
    /// 音频反馈提示音总开关；默认关闭——缺省键=关，升级用户不会被突然出声
    /// （与 lower_system_volume 默认关闭原则一致，review #4）
    pub sound_enabled: bool,
    /// 录音开始的提示音 id（见 crate::sound::SYSTEM_SOUNDS）
    pub sound_start: String,
    /// 进入识别处理的提示音 id
    pub sound_processing: String,
    /// 识别失败的提示音 id
    pub sound_error: String,
    pub autostart: bool,
    /// macOS 菜单栏图标，关闭后仍可用快捷键听写。
    pub show_tray_icon: bool,
    pub theme: String,
    /// 真正进入聆听后按相对比例压低系统输出；默认关闭，升级用户不会被突然改变系统声音。
    pub lower_system_volume: bool,
    /// 录音时相对原始系统音量降低的百分比；持久化为 settings.json 的 lowerSystemVolumePercent。
    pub lower_system_volume_percent: u8,
    pub onboarded: bool,
    /// 多渠道定稿后的 Jev 智能选择配置；默认关闭
    pub jev: voicekey_core::jev::Config,
    /// 多渠道定稿后的自动 LLM 融合定稿配置（OpenAI 兼容）；默认关闭
    pub llm: voicekey_core::llm::Config,
    /// 识别历史（只存内存）；默认关闭，隐私优先
    pub history_enabled: bool,
    pub history_limit: u32,
    /// 上屏标点档位；默认保留全部，候选池与 Jev 仍用原文
    pub punctuation_mode: PunctuationMode,
    /// 个人词表：上屏前把「错词」换成「正确词」，先替换再按标点档清理。
    /// 只存本机 settings.json，不随任何语音识别请求外发。
    pub replacements: Vec<Rule>,
    /// 用户在设置页贴回改好的句子时，和最近上屏的文字对比学出替换规则；默认开启。
    /// 从不读取其他应用的输入框。
    pub learn_from_corrections: bool,
    /// 最近上屏的文字（新的在前，过期自动丢弃），只存本机，供「我刚才改过」对比。
    /// 由控制器写入；设置页回写的旧表单不覆盖它，见 apply_settings_form。
    pub recent_insertions: RecentInsertions,
    /// 旧版布尔 stripPunctuation：只读不写回，sanitize 时迁移到 punctuation_mode
    #[serde(rename = "stripPunctuation", skip_serializing)]
    legacy_strip_punctuation: Option<bool>,
    /// 识别不到输入位置时仍直接粘贴（不只复制）；默认关闭，可能贴到错误位置
    pub force_paste_without_target: bool,
    /// 上屏同时把本轮定稿留在剪贴板；默认关闭。关闭时借用剪贴板粘贴后会恢复原内容。
    pub copy_output: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let (hold, tap) = if cfg!(target_os = "macos") { ("rightAlt", (54, "右 ⌘")) } else { ("rightAlt", (0xA3, "右 Ctrl")) };
        Self {
            channel: Channel::Doubao,
            hold_key: hold.into(),
            hold_combo: None,
            tap_shortcut: Some(Shortcut { code: tap.0, mods: 0, name: tap.1.into() }),
            silence: 1.5,
            silence_stop: true,
            streaming: true,
            live_text: true,
            mic: String::new(),
            multi: Channel::engines().into_iter().filter(|&c| c != Channel::WetypeOffline && c.login().is_none()).collect(),
            pick_panel_start: PickPanelStart::default(),
            pick_panel_last_expanded: true,
            last_pick: None,
            pick_counts: HashMap::new(),
            sound_enabled: false,
            sound_start: crate::sound::DEFAULT_START.into(),
            sound_processing: crate::sound::DEFAULT_PROCESSING.into(),
            sound_error: crate::sound::DEFAULT_ERROR.into(),
            autostart: false,
            show_tray_icon: true,
            theme: "system".into(),
            lower_system_volume: false,
            lower_system_volume_percent: LOWER_SYSTEM_VOLUME_PERCENT_DEFAULT,
            onboarded: false,
            jev: voicekey_core::jev::Config::default(),
            llm: voicekey_core::llm::Config::default(),
            history_enabled: false,
            history_limit: HISTORY_LIMIT_DEFAULT,
            punctuation_mode: PunctuationMode::Keep,
            replacements: Vec::new(),
            learn_from_corrections: true,
            recent_insertions: RecentInsertions::default(),
            legacy_strip_punctuation: None,
            force_paste_without_target: false,
            copy_output: false,
        }
    }
}

impl Settings {
    pub fn pick_starts_expanded(&self) -> bool {
        match self.pick_panel_start {
            PickPanelStart::Remember => self.pick_panel_last_expanded,
            PickPanelStart::Collapsed => false,
            PickPanelStart::Expanded => true,
        }
    }

    /// 返回是否发生变化，供调用方跳过重复的写盘。
    pub fn note_pick_toggle(&mut self, expanded: bool) -> bool {
        std::mem::replace(&mut self.pick_panel_last_expanded, expanded) != expanded
    }

    pub fn apply_settings_form(&mut self, mut form: Self) {
        // 录音时设置页可能正开着：整份旧表单不能覆盖候选窗刚记住的状态。
        form.pick_panel_last_expanded = self.pick_panel_last_expanded;
        // 上屏记录同理：设置页打开期间又上屏过，旧表单里的记录已经过时。
        form.recent_insertions = std::mem::take(&mut self.recent_insertions);
        *self = form;
    }

    pub fn load() -> Self {
        let mut s: Settings = std::fs::read(data_file("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(data_file("settings.json"), b);
        }
    }

    /// 不可用的渠道/按键回落默认
    pub fn sanitize(&mut self) {
        self.jev.sanitize_selection();
        self.llm.sanitize();
        if !Channel::available().contains(&self.channel) {
            self.channel = Channel::Doubao;
        }
        let custom = self.hold_key == CUSTOM_HOLD && self.hold_combo.as_ref().is_some_and(|c| crate::hotkey::valid_hold(&c.codes));
        if !custom && !voicekey_platform::hold_keys().iter().any(|k| k.id == self.hold_key) {
            self.hold_key = voicekey_platform::hold_keys()[0].id.into();
        }
        self.silence = self.silence.clamp(1.0, 5.0);
        self.history_limit = self.history_limit.clamp(1, HISTORY_LIMIT_MAX);
        if let Some(legacy) = self.legacy_strip_punctuation.take() {
            self.punctuation_mode = PunctuationMode::from_legacy_strip(legacy);
        }
        // 词表越界只在设置层截断，上屏时不检查也不报错
        lexicon::sanitize(&mut self.replacements);
        for (id, default) in [
            (&mut self.sound_start, crate::sound::DEFAULT_START),
            (&mut self.sound_processing, crate::sound::DEFAULT_PROCESSING),
            (&mut self.sound_error, crate::sound::DEFAULT_ERROR),
        ] {
            // 非法值或当前平台不可选（无发声路径，如非 macOS 上无兜底 WAV 的系统音）
            // 一律回退该事件默认值，避免「选了不响」（review #3）
            if id != NONE && !crate::sound::selectable_sounds().contains(&id.as_str()) {
                *id = default.into();
            }
        }
        let percent = self
            .lower_system_volume_percent
            .clamp(LOWER_SYSTEM_VOLUME_PERCENT_MIN, LOWER_SYSTEM_VOLUME_PERCENT_MAX);
        self.lower_system_volume_percent = ((percent + LOWER_SYSTEM_VOLUME_PERCENT_STEP / 2)
            / LOWER_SYSTEM_VOLUME_PERCENT_STEP)
            * LOWER_SYSTEM_VOLUME_PERCENT_STEP;
        let engines = Channel::engines();
        let mut multi: Vec<Channel> = engines.iter().copied().filter(|c| self.multi.contains(c)).collect();
        if multi.len() < 2 {
            multi = engines;
        }
        self.multi = multi;
    }

    pub fn hold_codes(&self) -> Vec<u32> {
        match &self.hold_combo {
            Some(c) if self.hold_key == CUSTOM_HOLD => c.codes.clone(),
            _ => voicekey_platform::hold_keys().iter().filter(|k| k.id == self.hold_key).map(|k| k.code).collect(),
        }
    }

    pub fn hold_name(&self) -> String {
        match &self.hold_combo {
            Some(c) if self.hold_key == CUSTOM_HOLD => c.name.clone(),
            _ => voicekey_platform::hold_keys().iter().find(|k| k.id == self.hold_key).map_or("", |k| k.name).into(),
        }
    }

    /// 音量 worker 使用“最终保留比例”，这里只在执行边界做一次 `1 - 降低比例` 换算。
    pub fn retained_system_volume_fraction(&self) -> f32 {
        1.0 - self.lower_system_volume_percent as f32 / 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_defaults_to_visible_and_preserves_hidden_setting() {
        let old: Settings = serde_json::from_str(r#"{"channel":"doubao"}"#).unwrap();
        assert!(Settings::default().show_tray_icon);
        assert!(old.show_tray_icon);

        let hidden: Settings = serde_json::from_str(r#"{"showTrayIcon":false}"#).unwrap();
        let saved = serde_json::to_value(hidden).unwrap();
        assert_eq!(saved["showTrayIcon"], false);
        let restored: Settings = serde_json::from_value(saved).unwrap();
        assert!(!restored.show_tray_icon);
    }

    #[test]
    fn new_and_upgraded_installs_start_expanded() {
        let old: Settings = serde_json::from_str(r#"{"channel":"all","silenceStop":false}"#).unwrap();
        assert_eq!(old.channel, Channel::All);
        assert!(!old.silence_stop);
        for s in [Settings::default(), old] {
            assert_eq!(s.pick_panel_start, PickPanelStart::Expanded);
            assert!(s.pick_starts_expanded());
        }
        // 「记住上次」在从未手动收展过时也先展开；未知取值回退到「记住上次」
        for raw in [r#"{"pickPanelStart":"remember"}"#, r#"{"pickPanelStart":"future"}"#] {
            let s: Settings = serde_json::from_str(raw).unwrap();
            assert_eq!(s.pick_panel_start, PickPanelStart::Remember);
            assert!(s.pick_starts_expanded());
        }
    }

    #[test]
    fn fixed_layouts_override_but_do_not_erase_manual_choices() {
        let mut s = Settings::default();
        assert!(s.note_pick_toggle(false));
        assert!(!s.note_pick_toggle(false));
        s.pick_panel_start = PickPanelStart::Collapsed;
        assert!(!s.pick_starts_expanded());
        s.pick_panel_start = PickPanelStart::Expanded;
        assert!(s.pick_starts_expanded());
        s.pick_panel_start = PickPanelStart::Remember;
        assert!(!s.pick_starts_expanded());
        s.note_pick_toggle(true);
        assert!(s.pick_starts_expanded());
        s.note_pick_toggle(false);
        let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(restored.pick_panel_start, PickPanelStart::Remember);
        assert!(!restored.pick_starts_expanded());
    }

    #[test]
    fn an_open_settings_form_cannot_overwrite_a_newer_manual_choice() {
        let mut s = Settings { pick_panel_start: PickPanelStart::Remember, ..Settings::default() };
        let mut old_form = s.clone();
        s.note_pick_toggle(false);
        old_form.streaming = false;
        s.apply_settings_form(old_form);
        assert!(!s.streaming);
        assert!(!s.pick_starts_expanded());
    }

    #[test]
    fn legacy_jev_selection_defaults_and_new_values_are_sanitized() {
        let mut settings: Settings = serde_json::from_str(r#"{"jev":{"mode":"official","key":"test-key"}}"#).unwrap();
        assert_eq!(settings.jev.selection_threshold, voicekey_core::jev::SelectionThreshold::TwoThirds);
        assert_eq!(settings.jev.selection_wait_ms, 2500);
        for (input, expected) in [(0, 500), (500, 500), (5000, 5000), (u64::MAX, 5000)] {
            settings.jev.selection_wait_ms = input;
            settings.sanitize();
            assert_eq!(settings.jev.selection_wait_ms, expected);
            assert_eq!(settings.jev.key, "test-key");
        }
    }

    #[test]
    fn missing_duck_percent_uses_default() {
        let mut value = serde_json::to_value(Settings::default()).unwrap();
        value.as_object_mut().unwrap().remove("lowerSystemVolumePercent");
        let settings: Settings = serde_json::from_value(value).unwrap();
        assert_eq!(settings.lower_system_volume_percent, LOWER_SYSTEM_VOLUME_PERCENT_DEFAULT);
    }

    #[test]
    fn legacy_config_without_history_fields_defaults_off_with_limit_20() {
        let s: Settings = serde_json::from_str(r#"{"channel":"doubao","mic":""}"#).unwrap();
        assert!(!s.history_enabled);
        assert_eq!(s.history_limit, 20);
        assert_eq!(s.punctuation_mode, PunctuationMode::Keep);
        assert!(!s.force_paste_without_target);
        assert!(!s.copy_output);
    }

    #[test]
    fn legacy_strip_punctuation_migrates_on_sanitize() {
        for (raw, expected) in [
            (r#"{"stripPunctuation":true}"#, PunctuationMode::Strip),
            (r#"{"stripPunctuation":false}"#, PunctuationMode::Keep),
            ("{}", PunctuationMode::Keep),
        ] {
            let mut s: Settings = serde_json::from_str(raw).unwrap();
            s.sanitize();
            assert_eq!(s.punctuation_mode, expected, "{raw}");
        }
    }

    #[test]
    fn punctuation_mode_round_trips_without_legacy_key() {
        let mut s: Settings = serde_json::from_str(r#"{"stripPunctuation":true}"#).unwrap();
        s.sanitize();
        s.punctuation_mode = PunctuationMode::Trailing;
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["punctuationMode"], "trailing");
        assert!(v.get("stripPunctuation").is_none());
        let mut back: Settings = serde_json::from_value(v).unwrap();
        back.sanitize();
        assert_eq!(back.punctuation_mode, PunctuationMode::Trailing);
    }

    /// 老配置（本地 main 停在旧版）没有 replacements 字段：整份配置照常读出来，词表为空
    #[test]
    fn legacy_config_without_replacements_reads_as_empty_table() {
        let s: Settings =
            serde_json::from_str(r#"{"channel":"doubao","mic":"","punctuationMode":"strip"}"#).unwrap();
        assert!(s.replacements.is_empty());
        assert_eq!(s.punctuation_mode, PunctuationMode::Strip);
        // 磁盘上的老 settings.json 缺字段时同样不失败
        let mut value = serde_json::to_value(Settings::default()).unwrap();
        value.as_object_mut().unwrap().remove("replacements");
        let mut old: Settings = serde_json::from_value(value).unwrap();
        old.sanitize();
        assert!(old.replacements.is_empty());
    }

    #[test]
    fn replacements_round_trip_and_sanitize_to_limits() {
        let s = Settings { replacements: vec![Rule::new(" 恩锁 ", " Enso ")], ..Settings::default() };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["replacements"], serde_json::json!([{"from":" 恩锁 ","to":" Enso "}]));
        let mut back: Settings = serde_json::from_value(v).unwrap();
        back.sanitize();
        // 错词去空白，正确词原样（可能是有意的空格）
        assert_eq!(back.replacements, vec![Rule::new("恩锁", " Enso ")]);
        // 超限：读入后截断到上限，不解析失败也不抛异常
        let many: Vec<Rule> =
            (0..lexicon::MAX_RULES + 5).map(|i| Rule::new(format!("错{i}"), String::from("对"))).collect();
        let mut over = Settings { replacements: many, ..Settings::default() };
        over.sanitize();
        assert_eq!(over.replacements.len(), lexicon::MAX_RULES);
    }

    /// 老配置没有学习相关字段：照常读出，默认开启学习、记录为空；写回再读不丢值
    #[test]
    fn legacy_config_without_learning_fields_defaults_on_and_round_trips() {
        let s: Settings = serde_json::from_str(
            r#"{"channel":"doubao","replacements":[{"from":"恩锁","to":"Enso"}]}"#,
        )
        .unwrap();
        assert!(s.learn_from_corrections);
        assert!(s.recent_insertions.is_empty());
        assert_eq!(s.replacements, vec![Rule::new("恩锁", "Enso")]);

        let mut s = Settings {
            learn_from_corrections: false,
            ..Settings::default()
        };
        s.recent_insertions.record("恩锁今天发布", 100, None);
        s.recent_insertions.record("第二句", 200, None);
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["learnFromCorrections"], false);
        assert!(v["recentInsertions"].is_array());
        let back: Settings = serde_json::from_value(v).unwrap();
        assert!(!back.learn_from_corrections);
        assert_eq!(back.recent_insertions.len(), 2);
        assert_eq!(back.recent_insertions.latest(200).unwrap().text, "第二句");
    }

    #[test]
    fn an_open_settings_form_cannot_overwrite_newer_insertions() {
        let mut s = Settings::default();
        let old_form = s.clone();
        s.recent_insertions.record("刚上屏", 100, None);
        s.apply_settings_form(old_form);
        assert_eq!(s.recent_insertions.latest(100).unwrap().text, "刚上屏");
    }

    #[test]
    fn force_paste_without_target_round_trips() {
        let s = Settings { force_paste_without_target: true, ..Settings::default() };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["forcePasteWithoutTarget"], true);
        let back: Settings = serde_json::from_value(v).unwrap();
        assert!(back.force_paste_without_target);
    }

    #[test]
    fn copy_output_defaults_off_and_round_trips() {
        assert!(!Settings::default().copy_output);
        let s = Settings { copy_output: true, ..Settings::default() };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["copyOutput"], true);
        let back: Settings = serde_json::from_value(v).unwrap();
        assert!(back.copy_output);
    }

    #[test]
    fn history_limit_is_clamped() {
        let mut s = Settings::default();
        for (input, expected) in [(0, 1), (20, 20), (1000, HISTORY_LIMIT_MAX)] {
            s.history_limit = input;
            s.sanitize();
            assert_eq!(s.history_limit, expected);
        }
    }

    #[test]
    fn duck_percent_is_clamped_and_snapped_to_step() {
        let mut settings = Settings::default();

        settings.lower_system_volume_percent = 1;
        settings.sanitize();
        assert_eq!(settings.lower_system_volume_percent, 20);

        settings.lower_system_volume_percent = 33;
        settings.sanitize();
        assert_eq!(settings.lower_system_volume_percent, 35);

        settings.lower_system_volume_percent = 99;
        settings.sanitize();
        assert_eq!(settings.lower_system_volume_percent, 100);
    }

    #[test]
    fn duck_reduction_percent_maps_to_retained_fraction_once() {
        let mut settings = Settings::default();
        assert!((settings.retained_system_volume_fraction() - 0.3).abs() < f32::EPSILON);

        settings.lower_system_volume_percent = 100;
        assert!(settings.retained_system_volume_fraction().abs() < f32::EPSILON);

        settings.lower_system_volume_percent = 20;
        assert!((settings.retained_system_volume_fraction() - 0.8).abs() < f32::EPSILON);
    }
}

#[cfg(test)]
mod sound_settings_tests {
    use super::*;

    /// 旧版配置文件没有提示音字段：反序列化后应得到默认值，不报错
    #[test]
    fn legacy_config_without_sound_fields_falls_back_to_defaults() {
        let s: Settings = serde_json::from_str(r#"{"channel":"doubao","mic":""}"#).unwrap();
        assert!(!s.sound_enabled, "缺省键=关：升级用户不被突然出声（review #4）");
        assert!(crate::sound::is_known(&s.sound_start), "默认开始音效必须在音效池中");
        assert!(crate::sound::is_known(&s.sound_processing));
        assert!(crate::sound::is_known(&s.sound_error));
    }

    /// 配置里出现未知/已下架音效 id：sanitize 应回退为该事件默认值
    #[test]
    fn sanitize_reverts_unknown_sound_ids_to_defaults() {
        let mut s = Settings::default();
        let (start, processing, error) =
            (s.sound_start.clone(), s.sound_processing.clone(), s.sound_error.clone());
        s.sound_start = "nope".into();
        s.sound_processing = "".into();
        s.sanitize();
        assert_eq!(s.sound_start, start);
        assert_eq!(s.sound_processing, processing);
        // 合法 id 原样保留
        s.sound_error = error.clone();
        s.sanitize();
        assert_eq!(s.sound_error, error);
    }

    /// 非 macOS：无同名兜底 WAV 的系统音不可发声，sanitize 回退该事件默认值（review #3）
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn sanitize_reverts_platform_unavailable_sound_ids() {
        let mut s = Settings::default();
        s.sound_start = "Hero".into();
        s.sound_error = "Frog".into();
        s.sanitize();
        assert_eq!(s.sound_start, crate::sound::DEFAULT_START, "无兜底音回退默认");
        assert_eq!(s.sound_error, crate::sound::DEFAULT_ERROR, "无兜底音回退默认");
    }

    /// macOS：系统铃声全量可选，合法选择不被 sanitize 回退
    #[cfg(target_os = "macos")]
    #[test]
    fn sanitize_keeps_platform_available_sound_ids() {
        let mut s = Settings::default();
        s.sound_start = "Glass".into();
        s.sound_error = "Frog".into();
        s.sanitize();
        assert_eq!(s.sound_start, "Glass", "macOS 上系统音都可选");
        assert_eq!(s.sound_error, "Frog");
    }

    /// 「无」是显式合法取值：sanitize 不得把它回退成默认音效
    #[test]
    fn sanitize_keeps_none_sound_ids() {
        let mut s = Settings::default();
        for id in [&mut s.sound_start, &mut s.sound_processing, &mut s.sound_error] {
            *id = NONE.into();
        }
        s.sanitize();
        for (field, id) in [
            ("sound_start", s.sound_start.as_str()),
            ("sound_processing", s.sound_processing.as_str()),
            ("sound_error", s.sound_error.as_str()),
        ] {
            assert_eq!(id, NONE, "{field} 的「无」选择不得被 sanitize 回退");
        }
    }
}
