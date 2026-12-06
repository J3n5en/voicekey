//! 从纠正里学规则：用户把改好的句子贴进 voicekey 自己的输入框，与最近一次上屏的文本按词比对，
//! 改动处变成候选规则，用户勾选后才进个人词表。
//!
//! 不读目标 App 的输入框，也不要新权限：比对的一边是 voicekey 上屏时自己记下的文本，另一边是用户主动贴进来的。
//! 最近上屏记录只存本机，不上传。桌面端与 Android 共用这一份实现。

use serde::{Deserialize, Serialize};

use crate::lexicon::{self, Rule};
use crate::util::is_punct;

/// 最多记 10 条：要纠正的总是刚说的几句，记多了只是多存一份隐私
pub const MAX_RECENT: usize = 10;
/// 24 小时过期：隔天再回来纠正的少，过期的上屏文本不该还留在本机
pub const RECENT_TTL_SECS: i64 = 24 * 60 * 60;
/// 单条错词字符上限；比词表的 32 严，识别错字 diff 出来的片段本该很短，长了多半是整句改写
pub const MAX_FRAGMENT_FROM: usize = 16;
/// 单条正确词字符上限，理由同 [`MAX_FRAGMENT_FROM`]
pub const MAX_FRAGMENT_TO: usize = 32;
/// 任一侧超过这个字数就不比对：LCS 的表是两侧词数之积，词数不超过字数
const MAX_DIFF_CHARS: usize = 500;

/// 一条最近上屏记录
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Insertion {
    /// [`lexicon::prepare_output`] 之后的最终上屏文本，用户纠正的是他看到的这一版
    #[serde(default)]
    pub text: String,
    /// unix 秒
    #[serde(default)]
    pub at: i64,
    /// 目标包名；桌面端为 None
    #[serde(default)]
    pub package: Option<String>,
}

/// 最近上屏记录，最新的在最前。只存本机，不上传。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecentInsertions {
    items: Vec<Insertion>,
}

impl RecentInsertions {
    /// 记一条上屏。空白文本没有可纠正的内容，不记；先按 `at` 剪掉过期项再插到最前，最后裁到 [`MAX_RECENT`]
    pub fn record(&mut self, text: &str, at: i64, package: Option<&str>) {
        if text.trim().is_empty() {
            return;
        }
        self.items.retain(|x| fresh(x, at));
        self.items.insert(0, Insertion { text: text.to_string(), at, package: package.map(str::to_string) });
        self.items.truncate(MAX_RECENT);
    }

    /// 「纠正刚才那句」默认带出的那条：最新且未过期
    pub fn latest(&self, now: i64) -> Option<&Insertion> {
        self.items.iter().find(|x| fresh(x, now))
    }

    /// 未过期的全部，最新在前；用户要纠正的不是最后一句时从这里挑
    pub fn all(&self, now: i64) -> Vec<&Insertion> {
        self.items.iter().filter(|x| fresh(x, now)).collect()
    }

    /// 设置页「清空最近记录」
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// 按存储算，含还没被下一次 [`record`](Self::record) 剪掉的过期项；判断有没有可纠正的句子用 [`latest`](Self::latest)
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 按存储算，口径同 [`is_empty`](Self::is_empty)
    pub fn len(&self) -> usize {
        self.items.len()
    }
}

/// 时间戳从磁盘读回来，可能是任意值，减法用饱和运算免得 debug 构建溢出 panic
fn fresh(x: &Insertion, now: i64) -> bool {
    now.saturating_sub(x.at) <= RECENT_TTL_SECS
}

/// 一条候选规则 + 它需要向用户交代的信息
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// 来历恒为 [`lexicon::RuleSource::Learned`]
    pub rule: Rule,
    /// `from` 在原句里出现的次数。词表替换是全局的，>1 时 UI 提示「该词在原句出现了 N 次」，
    /// 让用户知道其余几处以后也会被改
    pub occurrences: usize,
}

impl Candidate {
    /// 正确词为空：这条规则会把错词直接删掉，UI 要单独说明
    pub fn is_deletion(&self) -> bool {
        self.rule.to.is_empty()
    }
}

/// diff 的结果
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diff {
    pub candidates: Vec<Candidate>,
    /// 有片段因超长被丢弃；UI 据此提示「这句改动太大，建议手动加一条」
    pub too_large: bool,
}

/// 上屏原句 `before` 与用户改好的 `after` 按词比对，每段连续改动变成一条候选规则。
///
/// - 比对的单位见 [`tokens`]：英文单词、数字整个算一个，改了词里的几个字母学到的也是整词，
///   不会学出 `ppl → w`、`b → t` 这种把以后所有同样字母都改掉的规则。汉字仍是一个字一个单位。
/// - 只认得出「把一段字换成另一段（或删掉）」：纯插入没有错词可匹配，[`lexicon::replace`] 会忽略空错词，所以丢弃。
/// - 片段首尾的标点去掉：比对常把相邻的逗号吸进片段，标点归标点档管，不能变成规则。
///   错词首尾的空白也去掉，与 [`lexicon::sanitize`] 入表时的处理一致，候选长什么样存进去就是什么样，
///   正确词的空白保留，可能是有意的。去掉标点和空白后两边一样的片段（`hello world → helloworld`、
///   `don't → dont`）也丢弃，只改空格、标点不出候选。
/// - 片段超过 [`MAX_FRAGMENT_FROM`] / [`MAX_FRAGMENT_TO`] 时丢弃并置 `too_large`，整句改写不该学成一条规则。
/// - 同一 (错词, 正确词) 只出一条：替换本来就是全局的，不去猜用户指的是原句哪一处，出现几次记在 `occurrences`。
///
/// 确定性：同一对输入永远得到逐字节相同的结果，候选按在句中出现的顺序排列。
pub fn diff_to_rules(before: &str, after: &str) -> Diff {
    if before.chars().count() > MAX_DIFF_CHARS || after.chars().count() > MAX_DIFF_CHARS {
        return Diff { candidates: vec![], too_large: true };
    }
    let content = |s: &str| s.chars().filter(|&c| !is_punct(c) && !c.is_whitespace()).collect::<String>();
    let mut diff = Diff::default();
    for (from, to) in changed_runs(&tokens(before), &tokens(after)) {
        let from = from.trim_matches(|c: char| is_punct(c) || c.is_whitespace());
        let to = to.trim_matches(is_punct);
        if from.is_empty() || content(from) == content(to) {
            continue;
        }
        if from.chars().count() > MAX_FRAGMENT_FROM || to.chars().count() > MAX_FRAGMENT_TO {
            diff.too_large = true;
            continue;
        }
        if diff.candidates.iter().any(|c| c.rule.from == from && c.rule.to == to) {
            continue;
        }
        diff.candidates.push(Candidate { rule: Rule::learned(from, to), occurrences: before.matches(from).count() });
    }
    diff
}

/// 比对的单位：一段连续的 ASCII 字母数字（`apple`、`3pm`）算一个，其余每个字（汉字、标点、空白、emoji）各算一个
fn tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let len = if c.is_ascii_alphanumeric() {
            rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len())
        } else {
            c.len_utf8()
        };
        let (token, tail) = rest.split_at(len);
        out.push(token);
        rest = tail;
    }
    out
}

/// 按 [`tokens`] 做 LCS，把每段连续的删、增合成一对 (删掉的, 新增的)，按在句中出现的顺序返回
fn changed_runs(a: &[&str], b: &[&str]) -> Vec<(String, String)> {
    let (n, m) = (a.len(), b.len());
    // dp[i][j]：a[i..] 与 b[j..] 的最长公共子序列长度
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let mut runs = Vec::new();
    let (mut del, mut ins) = (String::new(), String::new());
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            if !del.is_empty() || !ins.is_empty() {
                runs.push((std::mem::take(&mut del), std::mem::take(&mut ins)));
            }
            i += 1;
            j += 1;
        } else if i < n && (j >= m || dp[i + 1][j] >= dp[i][j + 1]) {
            // 平局先删后增：替换才会合成 (旧词, 新词) 一对，而不是被一段匹配拆开
            del.push_str(a[i]);
            i += 1;
        } else {
            ins.push_str(b[j]);
            j += 1;
        }
    }
    if !del.is_empty() || !ins.is_empty() {
        runs.push((del, ins));
    }
    runs
}

/// 把用户勾选的候选并进词表，返回词表里真正多出来的条数（可能为 0）。
///
/// 候选先按 [`lexicon::sanitize`] 的规矩收拾一遍再比较，去重看收拾后的样子；空错词的候选跳过。
/// 只按 (错词, 正确词) 完全一致去重：同一错词已有别的正确词时并存、不覆盖，
/// 手填规则是用户特意写的，不能被一次纠正静默换掉；等长同错词时排在前面的手填规则在替换时仍然先命中。
/// 最后整表再过一遍 [`lexicon::sanitize`]，条数上限与一期一致，被裁掉的新规则不算新增。
pub fn add_candidates(rules: &mut Vec<Rule>, candidates: &[Rule]) -> usize {
    let before = rules.len();
    let mut incoming = candidates.to_vec();
    lexicon::sanitize(&mut incoming);
    for c in incoming {
        if c.from.is_empty() || rules.iter().any(|r| r.from == c.from && r.to == c.to) {
            continue;
        }
        rules.push(c);
    }
    lexicon::sanitize(rules);
    rules.len().saturating_sub(before)
}

// 存储边界的 JSON 版本，与 lexicon::parse_rules 同一套约定：字符串进、字符串出，坏输入当空值处理。
// Android 的 JNI crate 不依赖 serde_json，编解码只能在这里做。

/// 记录 JSON（SharedPreferences / settings.json 里的那份）+ 一次新上屏 → 新的记录 JSON
pub fn record_json(json: &str, text: &str, at: i64, package: Option<&str>) -> String {
    let mut recent: RecentInsertions = serde_json::from_str(json).unwrap_or_default();
    recent.record(text, at, package);
    serde_json::to_string(&recent).unwrap_or_default()
}

/// 记录 JSON + 当前 unix 秒 → 最近一条上屏文本；没有记录或已过期返回空串
pub fn latest_text(json: &str, now: i64) -> String {
    let recent: RecentInsertions = serde_json::from_str(json).unwrap_or_default();
    recent.latest(now).map(|x| x.text.clone()).unwrap_or_default()
}

/// 两句差异 → [`Diff`] 的 JSON
pub fn diff_json(before: &str, after: &str) -> String {
    serde_json::to_string(&diff_to_rules(before, after)).unwrap_or_default()
}

/// 规则表 JSON（[`lexicon::parse_rules`] 那套）+ 候选规则 JSON → 合并后的规则表 JSON
pub fn add_json(rules: &str, candidates: &str) -> String {
    let mut table = lexicon::parse_rules(rules);
    let incoming: Vec<Rule> = serde_json::from_str(candidates).unwrap_or_default();
    add_candidates(&mut table, &incoming);
    serde_json::to_string(&table).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{
        add_candidates, add_json, diff_json, diff_to_rules, latest_text, record_json, Diff, Insertion,
        RecentInsertions, MAX_FRAGMENT_FROM, MAX_RECENT, RECENT_TTL_SECS,
    };
    use crate::lexicon::{parse_rules, replace, Rule, RuleSource, MAX_RULES};

    fn found(d: &Diff) -> Vec<(&str, &str, usize)> {
        d.candidates.iter().map(|c| (c.rule.from.as_str(), c.rule.to.as_str(), c.occurrences)).collect()
    }

    fn learned(d: &Diff) -> Vec<Rule> {
        d.candidates.iter().map(|c| c.rule.clone()).collect()
    }

    /// diff_to_rules 的各种改法：(用例名, 上屏原句, 用户改好的, 期望候选 (错词, 正确词, 出现次数), 期望 too_large)
    #[test]
    fn diff_cases() {
        let latin16 = "abcdefghijklmnop";
        let han16 = "一二三四五六七八九十甲乙丙丁戊己";
        let cases: &[(&str, String, String, &[(&str, &str, usize)], bool)] = &[
            ("单字/单词替换", "我买了个苹果手机".into(), "我买了个华为手机".into(), &[("苹果", "华为", 1)], false),
            (
                "多片段",
                "我叫恩锁，住在北京".into(),
                "我叫Enso，住在上海".into(),
                &[("恩锁", "Enso", 1), ("北京", "上海", 1)],
                false,
            ),
            ("全删", "我觉得呃这个不错".into(), "我觉得这个不错".into(), &[("呃", "", 1)], false),
            ("无变化", "你好，世界。".into(), "你好，世界。".into(), &[], false),
            ("两边都空", "".into(), "".into(), &[], false),
            ("纯标点差异被过滤", "你好，世界。".into(), "你好世界".into(), &[], false),
            ("标点混在字词里只留字词", "我叫恩锁，你好".into(), "我叫Enso你好".into(), &[("恩锁", "Enso", 1)], false),
            ("两侧各带一个标点", "叫我恩锁。".into(), "叫我Enso！".into(), &[("恩锁", "Enso", 1)], false),
            ("纯插入学不出规则", "我用恩锁".into(), "我天天用恩锁".into(), &[], false),
            ("只改空格不出候选", "hello world".into(), "helloworld".into(), &[], false),
            ("错词边缘的空格去掉", "恩锁 好".into(), "Enso好".into(), &[("恩锁", "Enso", 1)], false),
            ("正确词里有意的空格保留", "我用恩锁写".into(), "我用 Enso 写".into(), &[("恩锁", " Enso ", 1)], false),
            ("同一 from 出现多次", "恩锁和恩锁".into(), "Enso和Enso".into(), &[("恩锁", "Enso", 2)], false),
            ("只改了一处也报出全部次数", "恩锁说恩锁好".into(), "恩锁说Enso好".into(), &[("恩锁", "Enso", 2)], false),
            (
                "超长整句改写被丢弃",
                "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸".into(),
                "abcdefghijklmnopqrst".into(),
                &[],
                true,
            ),
            ("错词恰好 16 字收下", han16.into(), latin16.into(), &[(han16, latin16, 1)], false),
            ("正确词超过 32 字丢弃", "我说呃".into(), format!("我说{}", "x".repeat(33)), &[], true),
            (
                "短片段留下、超长片段丢弃",
                format!("我叫恩锁。{han16}庚"),
                format!("我叫Enso。{latin16}q"),
                &[("恩锁", "Enso", 1)],
                true,
            ),
            ("超过 500 字不比对", "字".repeat(501), "字".repeat(500), &[], true),
            ("英文整词替换", "I use apple phone".into(), "I use Huawei phone".into(), &[("apple", "Huawei", 1)], false),
            (
                "中英混排里的英文词",
                "我用的app是apple手机".into(),
                "我用的app是Huawei手机".into(),
                &[("apple", "Huawei", 1)],
                false,
            ),
            ("词里两处改字合成一条整词", "send to bob@x.com".into(), "send to tom@x.com".into(), &[("bob", "tom", 1)], false),
            ("数字连着字母算一个词", "meet me at 3pm".into(), "meet me at 4pm".into(), &[("3pm", "4pm", 1)], false),
            ("词中删字母学成整词替换", "abc".into(), "ac".into(), &[("abc", "ac", 1)], false),
            ("词中加字母学成整词替换", "I use phone".into(), "I use iphone".into(), &[("phone", "iphone", 1)], false),
            ("整词删掉", "I use apple phones".into(), "I use phones".into(), &[("apple", "", 1)], false),
            ("整词删掉不被后面的同字母词拐走", "I like apple pie".into(), "I like pie".into(), &[("apple", "", 1)], false),
            ("只改词里的标点不出候选", "I don't know".into(), "I dont know".into(), &[], false),
            (
                "超长英文词改一个字母也整词丢弃",
                "supercalifragilistic word".into(),
                "supercalifragilistik word".into(),
                &[],
                true,
            ),
        ];
        assert_eq!(han16.chars().count(), MAX_FRAGMENT_FROM);
        for (name, before, after, expected, too_large) in cases {
            let d = diff_to_rules(before, after);
            assert_eq!(found(&d), *expected, "{name}");
            assert_eq!(d.too_large, *too_large, "{name}");
            assert!(d.candidates.iter().all(|c| c.rule.source == RuleSource::Learned), "{name}");
        }
    }

    /// 全删的候选标成删除，普通替换不是
    #[test]
    fn deletion_candidate_is_flagged() {
        let d = diff_to_rules("我觉得呃这个不错", "我觉得这个不错");
        assert!(d.candidates[0].is_deletion());
        let d = diff_to_rules("I use apple phones", "I use phones");
        assert!(d.candidates[0].is_deletion());
        let d = diff_to_rules("我买了个苹果手机", "我买了个华为手机");
        assert!(!d.candidates[0].is_deletion());
        let d = diff_to_rules("abc", "ac");
        assert!(!d.candidates[0].is_deletion());
    }

    /// 学到的规则套回原句，就得到用户改好的那句
    #[test]
    fn learned_rules_reproduce_the_correction() {
        for (before, after) in [
            ("我买了个苹果手机", "我买了个华为手机"),
            ("我叫恩锁，住在北京", "我叫Enso，住在上海"),
            ("我觉得呃这个不错", "我觉得这个不错"),
            ("恩锁和恩锁", "Enso和Enso"),
            ("I use apple phone", "I use Huawei phone"),
            ("send to bob@x.com", "send to tom@x.com"),
            ("meet me at 3pm", "meet me at 4pm"),
            ("我用的app是apple手机", "我用的app是Huawei手机"),
            ("the colour is red", "the color is red"),
            ("I use phone", "I use iphone"),
        ] {
            assert_eq!(replace(before, &learned(&diff_to_rules(before, after))), after, "{before:?}");
        }
    }

    /// 学到的英文规则不碰别的词：没有一个词与错词相同的句子原样不变
    #[test]
    fn learned_latin_rules_leave_other_words_alone() {
        for (before, after, untouched) in [
            ("I use apple phone", "I use Huawei phone", "apply the app, applause"),
            ("send to bob@x.com", "send to tom@x.com", "a big bad web blog, Bob"),
            ("meet me at 3pm", "meet me at 4pm", "3 apples at 3:30"),
            ("the colour is red", "the color is red", "use your cup, a color"),
        ] {
            let rules = learned(&diff_to_rules(before, after));
            assert_eq!(replace(untouched, &rules), untouched, "{before:?}");
        }
    }

    /// 确定性：同一批输入跑两遍，结构与序列化后的字节都一致
    #[test]
    fn diff_is_deterministic() {
        let pairs = [
            ("我买了个苹果手机", "我买了个华为手机"),
            ("我叫恩锁，住在北京", "我叫Enso，住在上海"),
            ("我觉得呃这个不错", "我觉得这个不错"),
            ("你好，世界。", "你好世界"),
            ("恩锁和恩锁", "Enso和Enso"),
            ("恩锁说恩锁好", "恩锁说Enso好"),
            ("一二三四五六七八九十甲乙丙丁戊己庚辛壬癸", "abcdefghijklmnopqrst"),
            ("I use apple phone", "I use Huawei phone"),
            ("send to bob@x.com", "send to tom@x.com"),
            ("I use apple phones", "I use phones"),
            ("abc", "ac"),
            ("今天天气不错😂", "今天天气很好😄"),
            ("", "加了一句"),
        ];
        let run = || pairs.iter().map(|(b, a)| diff_to_rules(b, a)).collect::<Vec<_>>();
        let (first, second) = (run(), run());
        assert_eq!(first, second);
        assert_eq!(serde_json::to_string(&first).unwrap(), serde_json::to_string(&second).unwrap());
    }

    /// 两端按 JSON 收发 Diff，键名与形状在这里钉住
    #[test]
    fn diff_json_shape() {
        assert_eq!(
            serde_json::to_string(&diff_to_rules("我买了个苹果手机", "我买了个华为手机")).unwrap(),
            r#"{"candidates":[{"rule":{"from":"苹果","to":"华为","source":"learned"},"occurrences":1}],"too_large":false}"#
        );
        let d = diff_to_rules("我叫恩锁，住在北京", "我叫Enso，住在上海");
        assert_eq!(serde_json::from_str::<Diff>(&serde_json::to_string(&d).unwrap()).unwrap(), d);
    }

    /// 去重：同一批候选加两次只进一次，第二次返回 0
    #[test]
    fn add_candidates_dedupes() {
        let candidates = learned(&diff_to_rules("我叫恩锁，住在北京", "我叫Enso，住在上海"));
        let mut rules = Vec::new();
        assert_eq!(add_candidates(&mut rules, &candidates), 2);
        assert_eq!(add_candidates(&mut rules, &candidates), 0);
        assert_eq!(rules, vec![Rule::learned("恩锁", "Enso"), Rule::learned("北京", "上海")]);
        // 一批候选内部重复也只进一次
        let mut rules = Vec::new();
        assert_eq!(add_candidates(&mut rules, &[Rule::learned("呃", ""), Rule::learned("呃", "")]), 1);
    }

    /// 手填规则不被覆盖：同错词不同正确词时并存且手填仍先命中，完全相同时保留手填那条
    #[test]
    fn add_candidates_never_replaces_manual_rules() {
        let mut rules = vec![Rule::new("恩锁", "EnsoCode")];
        assert_eq!(add_candidates(&mut rules, &[Rule::learned("恩锁", "Enso")]), 1);
        assert_eq!(rules, vec![Rule::new("恩锁", "EnsoCode"), Rule::learned("恩锁", "Enso")]);
        assert_eq!(replace("恩锁", &rules), "EnsoCode");

        let mut rules = vec![Rule::new("恩锁", "Enso")];
        assert_eq!(add_candidates(&mut rules, &[Rule::learned("恩锁", "Enso")]), 0);
        assert_eq!(rules, vec![Rule::new("恩锁", "Enso")]);
    }

    /// 空错词跳过；错词按 sanitize 收拾后再去重；词表满了不再新增
    #[test]
    fn add_candidates_respects_sanitize_and_caps() {
        let mut rules = Vec::new();
        assert_eq!(add_candidates(&mut rules, &[Rule::learned("", "x"), Rule::learned("  ", "y")]), 0);
        assert!(rules.is_empty());

        let mut rules = vec![Rule::new("恩锁", "Enso")];
        assert_eq!(add_candidates(&mut rules, &[Rule::learned(" 恩锁 ", "Enso")]), 0);
        assert_eq!(rules.len(), 1);

        let mut full: Vec<Rule> = (0..MAX_RULES).map(|i| Rule::new(format!("错{i}"), "对")).collect();
        assert_eq!(add_candidates(&mut full, &[Rule::learned("恩锁", "Enso")]), 0);
        assert_eq!(full.len(), MAX_RULES);
        assert!(!full.contains(&Rule::learned("恩锁", "Enso")));
    }

    /// 最近上屏：最多 MAX_RECENT 条、最新在前，空白不记
    #[test]
    fn recent_keeps_newest_first_up_to_cap() {
        let mut recent = RecentInsertions::default();
        for (i, text) in ["", "  ", "\n\t"].iter().enumerate() {
            recent.record(text, i as i64, None);
        }
        assert!(recent.is_empty());
        assert_eq!(recent.latest(0), None);

        for i in 0..MAX_RECENT + 5 {
            recent.record(&format!("第{i}句"), 1_000 + i as i64, Some("com.tencent.mm"));
        }
        assert_eq!(recent.len(), MAX_RECENT);
        let texts: Vec<&str> = recent.all(2_000).iter().map(|x| x.text.as_str()).collect();
        let expected: Vec<String> = (5..MAX_RECENT + 5).rev().map(|i| format!("第{i}句")).collect();
        assert_eq!(texts, expected);
        assert_eq!(recent.latest(2_000).unwrap().text, format!("第{}句", MAX_RECENT + 4));
        assert_eq!(recent.latest(2_000).unwrap().package.as_deref(), Some("com.tencent.mm"));

        recent.clear();
        assert!(recent.is_empty());
        assert_eq!(recent.all(2_000), Vec::<&Insertion>::new());
    }

    /// 过期：恰好 TTL 还在，过 1 秒就不再返回；下一次 record 把过期项剪掉
    #[test]
    fn recent_expires_after_ttl() {
        let mut recent = RecentInsertions::default();
        recent.record("旧的一句", 0, None);
        recent.record("新的一句", 100, None);
        assert_eq!(recent.latest(RECENT_TTL_SECS).unwrap().text, "新的一句");
        assert_eq!(recent.all(RECENT_TTL_SECS).len(), 2);
        assert_eq!(recent.all(RECENT_TTL_SECS + 1).len(), 1);
        assert_eq!(recent.latest(RECENT_TTL_SECS + 100).unwrap().text, "新的一句");
        assert_eq!(recent.latest(RECENT_TTL_SECS + 101), None);
        assert!(recent.all(RECENT_TTL_SECS + 101).is_empty());

        recent.record("隔天一句", RECENT_TTL_SECS + 101, None);
        assert_eq!(recent.len(), 1);
        // 磁盘上的时间戳是任意值也不 panic
        recent.record("怪时间戳", i64::MIN, None);
        assert_eq!(recent.latest(i64::MAX).map(|x| x.text.as_str()), None);
    }

    /// 最近上屏存成一个数组，读回来完全一致；缺字段按默认值
    #[test]
    fn recent_json_round_trips() {
        let mut recent = RecentInsertions::default();
        recent.record("你好", 1, None);
        recent.record("恩锁", 2, Some("com.tencent.mm"));
        let wire = serde_json::to_string(&recent).unwrap();
        assert_eq!(
            wire,
            r#"[{"text":"恩锁","at":2,"package":"com.tencent.mm"},{"text":"你好","at":1,"package":null}]"#
        );
        assert_eq!(serde_json::from_str::<RecentInsertions>(&wire).unwrap(), recent);
        let partial: RecentInsertions = serde_json::from_str(r#"[{"text":"你好"}]"#).unwrap();
        assert_eq!(partial.latest(0).unwrap(), &Insertion { text: "你好".into(), at: 0, package: None });
    }

    const GARBAGE: [&str; 6] = ["", "null", "{}", "not json", "[1,2,3]", r#"[{"from":1,"text":1}]"#];

    /// record_json / latest_text：记一条再读回来；过期与没有记录都得空串
    #[test]
    fn recent_json_edge_round_trips() {
        let json = record_json("[]", "你好", 10, None);
        let json = record_json(&json, "恩锁", 20, Some("com.tencent.mm"));
        assert_eq!(
            serde_json::from_str::<RecentInsertions>(&json).unwrap().all(20),
            vec![
                &Insertion { text: "恩锁".into(), at: 20, package: Some("com.tencent.mm".into()) },
                &Insertion { text: "你好".into(), at: 10, package: None },
            ]
        );
        assert_eq!(latest_text(&json, 20), "恩锁");
        assert_eq!(latest_text(&json, 20 + RECENT_TTL_SECS), "恩锁");
        assert_eq!(latest_text(&json, 21 + RECENT_TTL_SECS), "");
        assert_eq!(latest_text("[]", 0), "");
        // 空白上屏不改变记录
        assert_eq!(record_json(&json, "  ", 30, None), json);
    }

    /// diff_json / add_json：比对结果能直接喂回合并，合并后的表就是 parse_rules 读得懂的那份
    #[test]
    fn rule_json_edge_round_trips() {
        let diff: Diff = serde_json::from_str(&diff_json("我叫恩锁，住在北京", "我叫Enso，住在上海")).unwrap();
        assert_eq!(diff, diff_to_rules("我叫恩锁，住在北京", "我叫Enso，住在上海"));

        let candidates = serde_json::to_string(&learned(&diff)).unwrap();
        let table = add_json(r#"[{"from":"恩锁","to":"EnsoCode"}]"#, &candidates);
        assert_eq!(
            table,
            r#"[{"from":"恩锁","to":"EnsoCode"},{"from":"恩锁","to":"Enso","source":"learned"},{"from":"北京","to":"上海","source":"learned"}]"#
        );
        assert_eq!(add_json(&table, &candidates), table);
        assert_eq!(parse_rules(&table).len(), 3);
    }

    /// 坏输入退化成空值，不 panic
    #[test]
    fn json_edge_degrades_on_garbage() {
        let one = r#"[{"from":"恩锁","to":"Enso","source":"learned"}]"#;
        for bad in GARBAGE {
            assert_eq!(latest_text(bad, 0), "", "{bad:?}");
            assert_eq!(record_json(bad, "你好", 1, None), r#"[{"text":"你好","at":1,"package":null}]"#, "{bad:?}");
            assert_eq!(add_json(bad, bad), "[]", "{bad:?}");
            assert_eq!(add_json(bad, one), one, "{bad:?}");
            assert_eq!(add_json(one, bad), one, "{bad:?}");
        }
        assert_eq!(diff_json("", ""), r#"{"candidates":[],"too_large":false}"#);
    }

    /// 学到的规则不会过期：确认后把时间推过 24 小时，规则仍在、仍生效；过期的只是最近上屏记录，纠正入口随之不可用
    #[test]
    fn learned_rules_never_expire_only_the_recent_cache_does() {
        let at = 1_000;
        let (before, after) = ("我叫恩锁，住在北京", "我叫Enso，住在北京");
        let mut recent = RecentInsertions::default();
        recent.record(before, at, None);
        let json = record_json("[]", before, at, None);
        assert_eq!(latest_text(&json, at), before);

        // 用户确认：从最近一条上屏学到一条规则，进空词表
        let original = recent.latest(at).unwrap().text.clone();
        let mut table = Vec::new();
        assert_eq!(add_candidates(&mut table, &learned(&diff_to_rules(&original, after))), 1);
        assert_eq!(table, vec![Rule::learned("恩锁", "Enso")]);
        assert_eq!(table[0].source, RuleSource::Learned);
        let confirmed = table.clone();

        // 过了 24 小时：最近上屏记录过期，纠正入口不可用
        let later = at + RECENT_TTL_SECS + 1;
        assert_eq!(recent.latest(later), None);
        assert!(recent.all(later).is_empty());
        assert_eq!(latest_text(&json, later), "");
        // 同一时刻规则仍在、仍是学到的、仍生效
        assert_eq!(table, confirmed);
        assert_eq!(table[0].source, RuleSource::Learned);
        assert_eq!(replace(before, &table), after);
        // 存盘再读回也不看时间
        assert_eq!(parse_rules(&serde_json::to_string(&table).unwrap()), table);

        // 10 条上限只裁最近上屏记录，挤不掉规则
        for i in 0..MAX_RECENT + 5 {
            recent.record(&format!("第{i}句"), later + i as i64, None);
        }
        assert_eq!(recent.len(), MAX_RECENT);
        assert!(recent.all(later + 100).iter().all(|x| x.text != before));
        assert_eq!(table, confirmed);
        assert_eq!(replace(before, &table), after);
    }
}
