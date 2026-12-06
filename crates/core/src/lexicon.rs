//! 个人词表：用户手动维护的「错词 → 正确词」规则，上屏前做一次替换。
//!
//! 规则只存在本机设置里，不进任何语音识别请求。桌面端（app/src-tauri）与
//! Android（android/rust 的 JNI）共用这一份实现，不在任何一端重写匹配逻辑。

use serde::{Deserialize, Serialize};

use crate::util::PunctuationMode;

/// 规则条数上限；超出部分由 [`sanitize`] 丢弃，替换函数不会因为它超限报错
pub const MAX_RULES: usize = 200;
/// 单条错词字符上限；超出部分截断
pub const MAX_FROM_CHARS: usize = 32;
/// 单条正确词字符上限；超出部分截断
pub const MAX_TO_CHARS: usize = 64;

/// 规则的来历。替换时一视同仁，只为让设置页把学到的规则单独标出来，学错了用户能一眼找到删掉。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSource {
    /// 用户手填（含 #65 之前的老配置，缺字段时默认这个）
    #[default]
    Manual,
    /// 从「纠正刚才那句」里学到
    Learned,
}

impl RuleSource {
    /// 手填规则不写 `source`，老配置与两端按 `from`、`to` 解析的代码看到的 JSON 跟 #65 一模一样
    fn is_manual(&self) -> bool {
        *self == Self::Manual
    }
}

/// 一条替换规则；空 `from` 的规则在匹配时忽略
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    /// 排在最后：Android 侧有按 `"from":…,"to":…` 相邻顺序解析的代码，中间不能插字段
    #[serde(default, skip_serializing_if = "RuleSource::is_manual")]
    pub source: RuleSource,
}

impl Rule {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self { from: from.into(), to: to.into(), source: RuleSource::Manual }
    }

    /// 从纠正里学到的规则；与 [`Rule::new`] 只差来历标记
    pub fn learned(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self { source: RuleSource::Learned, ..Self::new(from, to) }
    }
}

/// 单次扫描、最长匹配优先的词表替换。
///
/// - 错词长的先试，等长时用户填写顺序在前的先命中，所以 `AB→X` 与 `A→Y` 并存时 `AB` 得 `X` 而不是 `YX`。
/// - 只扫一遍原文，替换出来的字不再参与匹配：`A→B` 与 `B→C` 并存时 `A` 得 `B`，不会变成 `C`。
/// - 区分大小写，按前缀精确比较，`enso` 不会命中 `Enso`。中文场景无影响；英文场景不做不区分大小写，
///   是因为 `US → 美国` 这类规则一旦忽略大小写会连 `us`、`Us` 一起改掉，而用户没有地方表达「只改大写」。
/// - 空错词的规则忽略，没有可用规则时原样返回。
///
/// 幂等性：单次扫描保证同一段原文永远得到同一结果，上屏路径对一段识别结果只替换一次。
/// 「把已经替换过的文字再跑一遍」不是无条件不变，能变的情况都来自规则本身能重新拼出错词：
/// 正确词为空（把错词删掉）时删除会让两侧文字拼到一起，正确词里含另一条错词（`A→B` 与 `B→C`）时
/// 第二遍会再走一格，正确词边缘也可能与紧邻的文字拼出一条新错词。
/// 正常用法（错词是中文识别错字、正确词是另一套写法，不把正确词删空）下第二遍不变，测试守住这一档。
pub fn replace(text: &str, rules: &[Rule]) -> String {
    let mut ordered: Vec<&Rule> = rules.iter().filter(|r| !r.from.is_empty()).collect();
    if ordered.is_empty() {
        return text.to_string();
    }
    // Reverse 让长的排前面；sort_by_key 是稳定排序，等长时保留用户填写顺序
    ordered.sort_by_key(|r| std::cmp::Reverse(r.from.chars().count()));
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'scan: while let Some(c) = rest.chars().next() {
        for r in &ordered {
            if let Some(tail) = rest.strip_prefix(r.from.as_str()) {
                out.push_str(&r.to);
                rest = tail;
                continue 'scan;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// 上屏前文本变换的唯一入口：先按个人词表替换，再按标点档位清理。
///
/// 顺序是「先替换、后标点」，两端的上屏路径只调这一个函数，顺序不会分歧：
/// - 词表里可能自带标点写法（把 `恩锁。` 换成 `Enso`），标点档是上屏前最后一次统一清理；
/// - 反过来先删标点，带标点的错词就永远匹配不上，用户配的规则会静默失效；
/// - 正确词自己带的标点仍会被用户选的标点档收拾，符合「档位管最后一遍」的直觉。
pub fn prepare_output(text: &str, rules: &[Rule], mode: PunctuationMode) -> String {
    mode.apply(&replace(text, rules))
}

/// 设置侧防呆：错词去首尾空白、截断超长单条、只保留前 [`MAX_RULES`] 条，返回是否有改动。
///
/// 错词的多余空白多半是误输入，去掉才匹配得上；正确词原样保留（可能是有意的空格），只截断长度。
/// 只由设置层调用；匹配时不做这些检查，也不会因为超限丢字或报错。
/// 空错词的规则保留下来（匹配时忽略），这样设置页刚加的空行不会在保存后消失。
pub fn sanitize(rules: &mut Vec<Rule>) -> bool {
    let before = rules.clone();
    for r in rules.iter_mut() {
        r.from = trim_chars(&r.from, MAX_FROM_CHARS);
        r.to = r.to.chars().take(MAX_TO_CHARS).collect();
    }
    rules.truncate(MAX_RULES);
    *rules != before
}

/// 设置里的规则 JSON（`[{"from":"恩锁","to":"Enso"}]`）→ 规则表。
/// 坏 JSON 视为没有规则，解析成功后同样过一遍 [`sanitize`]。
pub fn parse_rules(json: &str) -> Vec<Rule> {
    let mut rules: Vec<Rule> = serde_json::from_str(json).unwrap_or_default();
    sanitize(&mut rules);
    rules
}

/// 首尾空白去掉，再按字符（不是字节）截断
fn trim_chars(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        parse_rules, prepare_output, replace, sanitize, Rule, RuleSource, MAX_FROM_CHARS, MAX_RULES, MAX_TO_CHARS,
    };
    use crate::util::PunctuationMode;

    fn rules(pairs: &[(&str, &str)]) -> Vec<Rule> {
        pairs.iter().map(|(f, t)| Rule::new(*f, *t)).collect()
    }

    fn check(cases: &[(&str, &[(&str, &str)], &str)]) {
        for (input, pairs, expected) in cases {
            assert_eq!(replace(input, &rules(pairs)), *expected, "{input:?} {pairs:?}");
        }
    }

    /// 1. 最长匹配优先：`AB→X` 与 `A→Y` 并存时 `AB` 得 `X`
    #[test]
    fn longest_match_wins() {
        check(&[
            // 规则顺序无关，长的那条先命中
            ("AB", &[("A", "Y"), ("AB", "X")], "X"),
            ("AB", &[("AB", "X"), ("A", "Y")], "X"),
            ("A", &[("AB", "X"), ("A", "Y")], "Y"),
            ("XABY", &[("A", "Y"), ("AB", "X")], "XXY"),
            ("恩锁科技的恩锁", &[("恩锁", "Enso"), ("恩锁科技", "EnsoCode")], "EnsoCode的Enso"),
            // 等长时用户填写顺序在前的先命中
            ("恩锁", &[("恩锁", "Enso"), ("恩锁", "EnsoCode")], "Enso"),
            ("恩锁", &[("恩锁", "EnsoCode"), ("恩锁", "Enso")], "EnsoCode"),
        ]);
    }

    /// 2. 单次扫描、不链式递归：`A→B`、`B→C` 时 `A` 得 `B`
    #[test]
    fn single_pass_never_chains() {
        check(&[
            ("A", &[("A", "B"), ("B", "C")], "B"),
            ("B", &[("A", "B"), ("B", "C")], "C"),
            ("AB", &[("A", "B"), ("B", "C")], "BC"),
            // 替换结果里出现错词也不会被本轮的规则再吃一遍
            ("恩锁", &[("恩锁", "恩锁科技"), ("恩锁科技", "EnsoCode")], "恩锁科技"),
        ]);
    }

    /// 3. 幂等：正常规则下对结果再跑一次不再变化
    #[test]
    fn idempotent_for_normal_rules() {
        let pairs: &[(&str, &str)] = &[("恩锁", "Enso"), ("恩锁科技", "EnsoCode"), ("语音改词", "voicekey")];
        for input in [
            "",
            "恩锁",
            "我用恩锁科技和恩锁。",
            "语音改词用了恩锁，恩锁科技也在用，emoji 😂 不动。",
            "没有规则的普通一句话",
        ] {
            let once = replace(input, &rules(pairs));
            assert_eq!(replace(&once, &rules(pairs)), once, "{input:?}");
        }
    }

    /// 3 的边界：用户自己配成链时，第二次仍会前进一格，这是配置出来的行为
    #[test]
    fn chained_rules_move_one_step_per_call() {
        let pairs = rules(&[("A", "B"), ("B", "C")]);
        assert_eq!(replace("A", &pairs), "B");
        assert_eq!(replace("B", &pairs), "C");
    }

    /// 3 的边界：把错词删成空时，删除可能让两侧文字拼成另一条错词，第二次仍会变
    #[test]
    fn deletion_can_glue_text_into_another_pattern() {
        let pairs = rules(&[("呃", ""), ("恩锁", "Enso")]);
        let once = replace("恩呃锁", &pairs);
        assert_eq!(once, "恩锁");
        assert_eq!(replace(&once, &pairs), "Enso");
    }

    /// 4. 空规则表原样返回
    #[test]
    fn empty_table_returns_input() {
        for input in ["", "你好", "Hi there 😂", "，。！？"] {
            assert_eq!(replace(input, &[]), input);
        }
    }

    /// 5. 空串错词忽略：不匹配、不插入、不死循环
    #[test]
    fn empty_pattern_is_ignored() {
        let pairs = rules(&[("", "X"), ("", "")]);
        assert_eq!(replace("", &pairs), "");
        assert_eq!(replace("恩锁", &pairs), "恩锁");
        // 有效规则与空串规则并存时只走有效规则
        let mixed = rules(&[("", "X"), ("恩锁", "Enso")]);
        assert_eq!(replace("恩锁", &mixed), "Enso");
    }

    /// 6. 区分大小写：英文规则只命中完全一致的写法
    #[test]
    fn matching_is_case_sensitive() {
        check(&[
            ("enso", &[("enso", "EnsoCode")], "EnsoCode"),
            ("Enso", &[("enso", "EnsoCode")], "Enso"),
            ("ENSO", &[("enso", "EnsoCode")], "ENSO"),
            ("enso Enso", &[("enso", "EnsoCode")], "EnsoCode Enso"),
            // 中文不受影响
            ("恩锁", &[("恩锁", "Enso")], "Enso"),
        ]);
    }

    /// 7. 上限：条数与单条长度在设置侧截断，替换本身不报错
    #[test]
    fn limits_are_enforced_by_sanitize() {
        let mut many: Vec<Rule> = (0..MAX_RULES + 30).map(|i| Rule::new(format!("错{i}"), format!("对{i}"))).collect();
        assert!(sanitize(&mut many));
        assert_eq!(many.len(), MAX_RULES);
        assert_eq!(many[MAX_RULES - 1].from, format!("错{}", MAX_RULES - 1));

        let long_from = "长".repeat(MAX_FROM_CHARS + 10);
        let long_to = "词".repeat(MAX_TO_CHARS + 10);
        let mut over = vec![Rule::new(long_from.clone(), long_to)];
        assert!(sanitize(&mut over));
        assert_eq!(over[0].from.chars().count(), MAX_FROM_CHARS);
        assert_eq!(over[0].to.chars().count(), MAX_TO_CHARS);
        // 截断后的规则仍可正常匹配：只换掉前 MAX_FROM_CHARS 个字，剩下的原样留在后面
        assert_eq!(
            replace(&long_from, &over),
            format!("{}{}", "词".repeat(MAX_TO_CHARS), "长".repeat(10))
        );

        // 错词去掉误输入的空格；正确词的空格是有意的，原样保留
        let mut clean = vec![Rule::new(" 恩锁 ", " Enso ")];
        assert!(sanitize(&mut clean));
        assert_eq!(clean, vec![Rule::new("恩锁", " Enso ")]);
        assert_eq!(replace("恩锁", &clean), " Enso ");
        assert!(!sanitize(&mut clean));

        // 空错词的规则保留（设置页刚加的空行不消失），匹配时忽略
        let mut blank = vec![Rule::new("", "")];
        assert!(!sanitize(&mut blank));
        assert_eq!(blank.len(), 1);
        assert_eq!(replace("你好", &blank), "你好");
    }

    /// 含标点与 emoji 的规则；用户在输入框里直接打出来的写法要能匹配
    #[test]
    fn rules_may_contain_punctuation_and_emoji() {
        check(&[
            ("恩锁。", &[("恩锁。", "Enso")], "Enso"),
            ("好的，恩锁！", &[("恩锁！", "Enso!")], "好的，Enso!"),
            ("😂😂", &[("😂😂", "😄")], "😄"),
            ("hello 😂", &[("😂", "😄")], "hello 😄"),
            ("3.14", &[("3.14", "圆周率")], "圆周率"),
        ]);
    }

    /// 执行顺序：先替换、后按标点档清理
    #[test]
    fn replacement_runs_before_punctuation_mode() {
        let pairs = rules(&[("恩锁。", "Enso")]);
        // 保留全部：只做替换
        assert_eq!(prepare_output("恩锁。好", &pairs, PunctuationMode::Keep), "Enso好");
        // 去掉全部：先替换命中带句号的错词，再清标点；反过来先清标点就匹配不上
        assert_eq!(prepare_output("恩锁。好。", &pairs, PunctuationMode::Strip), "Enso好");
        assert_eq!(replace("恩锁。好。", &pairs), "Enso好。");
        // 只去句尾：正确词自带的结尾标点由档位收拾
        let trailing = rules(&[("恩锁。", "Enso.")]);
        assert_eq!(prepare_output("恩锁。", &trailing, PunctuationMode::Trailing), "Enso");
        assert_eq!(prepare_output("恩锁。", &trailing, PunctuationMode::Keep), "Enso.");
        // 空表时行为与只按档位处理完全一致
        for mode in [PunctuationMode::Keep, PunctuationMode::Trailing, PunctuationMode::Strip] {
            assert_eq!(prepare_output("你好，世界。3.14！", &[], mode), mode.apply("你好，世界。3.14！"));
        }
    }

    /// 设置里的 JSON 形状与两端约定一致；坏输入退化成空表
    #[test]
    fn rules_json_shape_and_lenient_parsing() {
        let pairs = rules(&[("恩锁", "Enso"), ("恩锁科技", "EnsoCode")]);
        assert_eq!(
            serde_json::to_string(&pairs).unwrap(),
            r#"[{"from":"恩锁","to":"Enso"},{"from":"恩锁科技","to":"EnsoCode"}]"#
        );
        assert_eq!(parse_rules(&serde_json::to_string(&pairs).unwrap()), pairs);
        // 缺字段按空串处理
        assert_eq!(parse_rules(r#"[{"from":"恩锁"}]"#), vec![Rule::new("恩锁", "")]);
        for broken in ["", "null", "{}", "not json", "[1,2,3]"] {
            assert_eq!(parse_rules(broken), Vec::<Rule>::new(), "{broken:?}");
        }
        // 超限的 JSON 也照样收敛到上限，不报错
        let many: Vec<Rule> = (0..MAX_RULES + 5).map(|i| Rule::new(format!("错{i}"), String::from("对"))).collect();
        assert_eq!(parse_rules(&serde_json::to_string(&many).unwrap()).len(), MAX_RULES);
    }

    /// 来历字段：#65 的老 JSON 缺 `source` 读成手填；手填不写这个键，学到的写在 `to` 之后
    #[test]
    fn rule_source_defaults_to_manual_and_learned_round_trips() {
        let old: Rule = serde_json::from_str(r#"{"from":"恩锁","to":"Enso"}"#).unwrap();
        assert_eq!(old.source, RuleSource::Manual);
        assert_eq!(old, Rule::new("恩锁", "Enso"));
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"from":"恩锁","to":"Enso"}"#);

        let learned = vec![Rule::learned("恩锁", "Enso"), Rule::new("北京", "上海")];
        let wire = serde_json::to_string(&learned).unwrap();
        assert_eq!(wire, r#"[{"from":"恩锁","to":"Enso","source":"learned"},{"from":"北京","to":"上海"}]"#);
        // 设置读盘走 parse_rules → sanitize，来历不能在这一步丢掉
        assert_eq!(parse_rules(&wire), learned);
        assert_eq!(parse_rules(r#"[{"from":"恩锁","to":"Enso","source":"manual"}]"#), vec![Rule::new("恩锁", "Enso")]);
    }
}
