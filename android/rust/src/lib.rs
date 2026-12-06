//! crates/core 的 JNI 接口，对应 Kotlin 的 j3.voicekey.Native
use jni::objects::{GlobalRef, JClass, JFloatArray, JObject, JObjectArray, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use tokio::sync::mpsc;
use voicekey_core::audio::Framer;
use voicekey_core::util::data_dir;
use voicekey_core::*;
use voicekey_wtlocal::{pack, LocalEngine};

const PARTIAL: i32 = 0;
const FINAL: i32 = 1;
const ERROR: i32 = 2;
/// 连接中断后自动重连，录音不中断；text 为提示文案
const RECONNECT: i32 = 3;

/// 断线重连的上限：次数、可回放的录音时长、回放间隔（服务端拒绝瞬间灌入）
const RETRIES: u32 = 3;
const REPLAY_MAX: usize = 60 * 50;
const REPLAY_GAP: std::time::Duration = std::time::Duration::from_millis(5);

struct Session(Mutex<Option<(mpsc::UnboundedSender<Vec<i16>>, Framer)>>);

static VM: OnceLock<JavaVM> = OnceLock::new();

fn rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn wtoffline_dir() -> PathBuf {
    data_dir().join("wtoffline")
}

/// 千问 App 的 prewarm 把预取 token 存在引擎实例里，prewarm 与随后的识别必须是同一个实例，
/// 否则 token 随实例丢弃、每次按键多换一次 token。其它引擎仍每次新建，保持原有行为
fn qwenapp_engine() -> Arc<QwenAppEngine> {
    static E: OnceLock<Arc<QwenAppEngine>> = OnceLock::new();
    E.get_or_init(Default::default).clone()
}

fn engine(name: &str) -> Option<Arc<dyn Engine>> {
    Some(match name {
        "doubao" => Arc::new(DoubaoEngine),
        "wetype" => Arc::new(WeTypeEngine::default()),
        "qwen" => Arc::new(QwenEngine::default()),
        "baidu" => Arc::new(BaiduEngine),
        "sogou" => Arc::new(SogouEngine),
        "iflytek" => Arc::new(IflyEngine),
        "chatterfly" => Arc::new(ChatterflyEngine),
        "qwenapp" => qwenapp_engine(),
        "bageshuo" => Arc::new(BageshuoEngine),
        "wetypeoffline" => Arc::new(LocalEngine { dir: wtoffline_dir() }),
        _ => return None,
    })
}

/// 需要登录的渠道。页面和域名只在这里对应 core 的 LOGIN
fn login_of(id: &str) -> Option<&'static account::Login> {
    Some(match id {
        "qwenapp" => &qwenapp::LOGIN,
        "bageshuo" => &bageshuo::LOGIN,
        _ => return None,
    })
}

fn jstring_of(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s).map(|v| v.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// 断线重连：录音未结束时连接失败，回放已录的音频再接实时流重试
struct Retry {
    engine: Arc<dyn Engine>,
    /// 需登录渠道：开始识别时保存的登录 Cookie
    login: Option<(&'static account::Login, String)>,
    sink: Arc<Sink>,
    live: mpsc::UnboundedReceiver<Vec<i16>>,
    buf: Vec<Vec<i16>>,
    attempts: u32,
}

impl Retry {
    async fn run(mut self) {
        loop {
            let (tx, rx) = mpsc::unbounded_channel();
            let feed = tokio::spawn(Self::feed(tx, std::mem::take(&mut self.buf), self.live));
            let p = self.sink.clone();
            let res = self.engine.run(rx, Box::new(move |t| p.emit(PARTIAL, t))).await;
            // 引擎返回即已丢弃 rx，feed 随即自己结束，不用 abort（abort 会丢掉缓冲）
            match res {
                Ok(t) => return self.sink.emit(FINAL, &t),
                Err(err) if account::expired(&err) => {
                    // 登录失效重试无用：清掉这份失效的 Cookie 让界面显示未登录（期间重新登录过则不动）
                    if let Some((l, c)) = &self.login {
                        if !c.is_empty() && l.get() == *c {
                            let _ = l.set("");
                        }
                    }
                    return self.sink.emit(ERROR, &format!("{err:#}"));
                }
                Err(err) => {
                    let Ok((done, frames, live)) = feed.await else { return self.sink.emit(ERROR, &format!("{err:#}")) };
                    self.live = live;
                    // 用户已松手或回放不完：按原样报错，不再重试
                    if done || frames.len() > REPLAY_MAX || self.attempts >= RETRIES {
                        return self.sink.emit(ERROR, &format!("{err:#}"));
                    }
                    self.attempts += 1;
                    self.buf = frames;
                    self.sink.emit(RECONNECT, "网络中断，正在重试");
                }
            }
        }
    }

    /// 先按间隔回放缓冲，再转发实时帧；返回（录音是否已结束，期间收到的全部帧）
    async fn feed(
        tx: mpsc::UnboundedSender<Vec<i16>>,
        buf: Vec<Vec<i16>>,
        mut live: mpsc::UnboundedReceiver<Vec<i16>>,
    ) -> (bool, Vec<Vec<i16>>, mpsc::UnboundedReceiver<Vec<i16>>) {
        let mut all = buf;
        for f in &all {
            if tx.send(f.clone()).is_err() {
                return (false, all, live);
            }
            tokio::time::sleep(REPLAY_GAP).await;
        }
        while let Some(f) = live.recv().await {
            all.push(f.clone());
            if tx.send(f).is_err() {
                return (false, all, live);
            }
        }
        (true, all, live)
    }
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    env.get_string(s).ok().map(Into::into)
}

/// 从 String 对象数组逐个取出内容，任一元素取不出返回 None
fn strings(env: &mut JNIEnv, arr: &JObjectArray) -> Option<Vec<String>> {
    let len = env.get_array_length(arr).ok()?;
    let mut out = Vec::with_capacity(len.max(0) as usize);
    for i in 0..len {
        let e = env.get_object_array_element(arr, i).ok()?;
        out.push(string(env, &JString::from(e))?);
    }
    Some(out)
}

/// 回调 Listener.onEvent(kind, text)，在 Rust 工作线程上调用
struct Sink(GlobalRef);

impl Sink {
    fn emit(&self, kind: i32, text: &str) {
        let Some(vm) = VM.get() else { return };
        let Ok(mut env) = vm.attach_current_thread_as_daemon() else { return };
        if let Ok(s) = env.new_string(text) {
            let _ = env.call_method(&self.0, "onEvent", "(ILjava/lang/String;)V", &[JValue::Int(kind), JValue::Object(&s)]);
            let _ = env.delete_local_ref(s);
        }
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_init(mut env: JNIEnv, _: JClass, dir: JString) {
    if let Ok(vm) = env.get_java_vm() {
        let _ = VM.set(vm);
    }
    if let Some(d) = string(&mut env, &dir) {
        util::set_data_dir(PathBuf::from(d));
    }
}

/// 保存登录 Cookie。空串退出；凑不齐登录项则不写
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_loginSet(mut env: JNIEnv, _: JClass, id: JString, cookie: JString) {
    let (Some(id), Some(cookie)) = (string(&mut env, &id), string(&mut env, &cookie)) else { return };
    let Some(login) = login_of(&id) else { return };
    let value = if cookie.trim().is_empty() {
        String::new()
    } else {
        let Ok(v) = login.pick(&cookie) else { return };
        v
    };
    let _ = login.set(&value);
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_loginHas(mut env: JNIEnv, _: JClass, id: JString) -> jboolean {
    let ok = string(&mut env, &id).and_then(|id| login_of(&id).map(|l| l.has())).unwrap_or(false);
    if ok { JNI_TRUE } else { JNI_FALSE }
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_loginPage(mut env: JNIEnv, _: JClass, id: JString) -> jstring {
    let s = string(&mut env, &id).and_then(|id| login_of(&id).map(|l| l.page)).unwrap_or("");
    jstring_of(&mut env, s)
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_loginDomain(mut env: JNIEnv, _: JClass, id: JString) -> jstring {
    let s = string(&mut env, &id).and_then(|id| login_of(&id).map(|l| l.domain)).unwrap_or("");
    jstring_of(&mut env, s)
}

/// 只留该渠道要求的登录项拼成 Cookie 头，凑不齐返回空串
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_loginPick(mut env: JNIEnv, _: JClass, id: JString, cookie: JString) -> jstring {
    let s = match (string(&mut env, &id), string(&mut env, &cookie)) {
        (Some(id), Some(cookie)) => login_of(&id).and_then(|l| l.pick(&cookie).ok()).unwrap_or_default(),
        _ => String::new(),
    };
    jstring_of(&mut env, &s)
}

/// 联网校验登录 Cookie，同桌面 login.check。恰好回调一次：通过 FINAL（空串），失败 ERROR（原因）
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_loginCheck(mut env: JNIEnv, _: JClass, id: JString, cookie: JString, listener: JObject) {
    let Ok(cb) = env.new_global_ref(listener) else { return };
    let sink = Sink(cb);
    let (Some(id), Some(cookie)) = (string(&mut env, &id), string(&mut env, &cookie)) else {
        return sink.emit(ERROR, "参数错误");
    };
    let Some(login) = login_of(&id) else { return sink.emit(ERROR, "该渠道不需要登录") };
    let cookie = match login.pick(&cookie) {
        Ok(c) => c,
        Err(e) => return sink.emit(ERROR, &e.to_string()),
    };
    rt().spawn(async move {
        match (login.check)(&cookie).await {
            Ok(()) => sink.emit(FINAL, ""),
            Err(e) => sink.emit(ERROR, &format!("{e:#}")),
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_start(
    mut env: JNIEnv,
    _: JClass,
    name: JString,
    rate: jint,
    listener: JObject,
) -> jlong {
    let Some(name) = string(&mut env, &name) else { return 0 };
    let Some(e) = engine(&name) else { return 0 };
    let (Ok(framer), Ok(cb)) = (Framer::new(rate as u32), env.new_global_ref(listener)) else { return 0 };
    let login = login_of(&name).map(|l| (l, l.get()));
    let (tx, rx) = mpsc::unbounded_channel();
    rt().spawn(async move {
        Retry { engine: e, login, sink: Arc::new(Sink(cb)), live: rx, buf: Vec::new(), attempts: 0 }.run().await;
    });
    Box::into_raw(Box::new(Session(Mutex::new(Some((tx, framer)))))) as jlong
}

#[no_mangle]
pub unsafe extern "system" fn Java_j3_voicekey_Native_push(env: JNIEnv, _: JClass, h: jlong, pcm: JFloatArray, n: jint) {
    let Some(s) = (h as *const Session).as_ref() else { return };
    let mut buf = vec![0f32; n.max(0) as usize];
    if buf.is_empty() || env.get_float_array_region(&pcm, 0, &mut buf).is_err() {
        return;
    }
    if let Some((tx, framer)) = lock(&s.0).as_mut() {
        for f in framer.push(&buf) {
            let _ = tx.send(f);
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_j3_voicekey_Native_finish(_: JNIEnv, _: JClass, h: jlong) {
    let Some(s) = (h as *const Session).as_ref() else { return };
    if let Some((tx, mut framer)) = lock(&s.0).take() {
        if let Some(f) = framer.flush() {
            let _ = tx.send(f);
        }
    }
}

/// 未 finish 则先 finish，不影响进行中的识别和回调
#[no_mangle]
pub unsafe extern "system" fn Java_j3_voicekey_Native_free(env: JNIEnv, c: JClass, h: jlong) {
    if h != 0 {
        Java_j3_voicekey_Native_finish(env, c, h);
        drop(Box::from_raw(h as *mut Session));
    }
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_prewarm(mut env: JNIEnv, _: JClass, name: JString) {
    if let Some(e) = string(&mut env, &name).and_then(|n| engine(&n)) {
        rt().spawn(async move { e.prewarm().await });
    }
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_wtofflineReady(_: JNIEnv, _: JClass) -> jboolean {
    if wtoffline_dir().is_dir() { JNI_TRUE } else { JNI_FALSE }
}

/// 解包微信离线语音包，成功返回 null，失败返回错误信息
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_wtofflineUnpack(mut env: JNIEnv, _: JClass, apk: JString) -> jstring {
    let Some(apk) = string(&mut env, &apk) else { return std::ptr::null_mut() };
    match pack::unpack(apk.as_ref(), &wtoffline_dir()) {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => env.new_string(format!("{e:#}")).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
    }
}

#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_wtofflineInfo(env: JNIEnv, _: JClass) -> jstring {
    env.new_string(format!("{}\n{}\n{}", pack::URL, pack::SIZE, pack::MD5)).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Jev 智能选择配置自检：可用返回 null，不可用返回原因
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_jevCheck(mut env: JNIEnv, _: JClass, config: JString) -> jstring {
    let reason = match string(&mut env, &config) {
        Some(c) => jev::Config::from_json(&c).targets().err(),
        None => Some("参数错误".to_string()),
    };
    match reason {
        Some(r) => env.new_string(r).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// Jev 智能选择：评出最佳候选转写，成功回调 FINAL（Picked JSON），失败回调 ERROR（原因），恰好一次
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_jevPick(
    mut env: JNIEnv,
    _: JClass,
    config: JString,
    texts: JObjectArray,
    listener: JObject,
) {
    let Ok(cb) = env.new_global_ref(listener) else { return };
    let sink = Arc::new(Sink(cb));
    let (Some(c), Some(texts)) = (string(&mut env, &config), strings(&mut env, &texts)) else {
        return sink.emit(ERROR, "参数错误");
    };
    let cfg = jev::Config::from_json(&c);
    rt().spawn(async move {
        match jev::pick(&cfg, &texts).await {
            Ok(p) => sink.emit(FINAL, &p.to_json()),
            Err(e) => sink.emit(ERROR, &e.to_string()),
        }
    });
}

/// Jev 测试：用内置示例转写真打一次，成功回调 FINAL（Tested JSON），失败回调 ERROR（原因），恰好一次
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_jevTest(
    mut env: JNIEnv,
    _: JClass,
    config: JString,
    listener: JObject,
) {
    let Ok(cb) = env.new_global_ref(listener) else { return };
    let sink = Arc::new(Sink(cb));
    let Some(c) = string(&mut env, &config) else {
        return sink.emit(ERROR, "参数错误");
    };
    let cfg = jev::Config::from_json(&c);
    rt().spawn(async move {
        match jev::test(&cfg).await {
            Ok(t) => sink.emit(FINAL, &t.to_json()),
            Err(e) => sink.emit(ERROR, &e.to_string()),
        }
    });
}

/// 上屏前去除句读标点，规则同桌面端（crates/core/src/util.rs）：小数点、千分位、时间与网址中的符号保留
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_stripPunctuation(mut env: JNIEnv, _: JClass, text: JString) -> jstring {
    let s = string(&mut env, &text).map(|t| util::strip_punctuation(&t)).unwrap_or_default();
    jstring_of(&mut env, &s)
}

/// 上屏前只去句尾标点（「只去句尾」档），规则同桌面端（crates/core/src/util.rs）：句中逗号、顿号、分号、冒号保留
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_stripTrailingPunctuation(mut env: JNIEnv, _: JClass, text: JString) -> jstring {
    let s = string(&mut env, &text).map(|t| util::strip_trailing_punctuation(&t)).unwrap_or_default();
    jstring_of(&mut env, &s)
}

/// 上屏前按个人词表替换，规则同桌面端（crates/core/src/lexicon.rs）：最长匹配优先、单次扫描、区分大小写。
/// rules 为 [{"from":"错词","to":"正确词"}]，空串或坏 JSON 视为没有规则，原样返回
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_applyReplacements(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
    rules: JString,
) -> jstring {
    let rules = string(&mut env, &rules).map(|j| lexicon::parse_rules(&j)).unwrap_or_default();
    let s = string(&mut env, &text).map(|t| lexicon::replace(&t, &rules)).unwrap_or_default();
    jstring_of(&mut env, &s)
}

/// 记一次上屏，规则同桌面端（crates/core/src/learn.rs）：空白不记、剪掉 24 小时前的、最多 10 条。
/// json 为原记录（空串或坏 JSON 视为没有记录），package 为空串视为不知道目标应用；返回新记录 JSON
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_learnRecord(
    mut env: JNIEnv,
    _: JClass,
    json: JString,
    text: JString,
    at: jlong,
    package: JString,
) -> jstring {
    let json = string(&mut env, &json).unwrap_or_default();
    let package = string(&mut env, &package).unwrap_or_default();
    let package = Some(package.as_str()).filter(|p| !p.is_empty());
    let s = string(&mut env, &text)
        .map(|t| learn::record_json(&json, &t, at, package))
        .unwrap_or_default();
    jstring_of(&mut env, &s)
}

/// 最近一条未过期的上屏文本，now 为 unix 秒；没有可纠正的返回空串
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_learnLatest(
    mut env: JNIEnv,
    _: JClass,
    json: JString,
    now: jlong,
) -> jstring {
    let s = string(&mut env, &json)
        .map(|j| learn::latest_text(&j, now))
        .unwrap_or_default();
    jstring_of(&mut env, &s)
}

/// 上屏原句与用户改好的句子逐字比对，返回 Diff JSON：{"candidates":[{"rule":{…},"occurrences":N}],"too_large":false}
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_learnDiff(
    mut env: JNIEnv,
    _: JClass,
    before: JString,
    after: JString,
) -> jstring {
    let s = match (string(&mut env, &before), string(&mut env, &after)) {
        (Some(b), Some(a)) => learn::diff_json(&b, &a),
        _ => String::new(),
    };
    jstring_of(&mut env, &s)
}

/// 把勾选的候选规则并进词表：只按 (错词, 正确词) 去重、不覆盖手填规则、条数上限同个人词表；返回合并后的规则表 JSON
#[no_mangle]
pub extern "system" fn Java_j3_voicekey_Native_learnAdd(
    mut env: JNIEnv,
    _: JClass,
    rules: JString,
    candidates: JString,
) -> jstring {
    let s = match (string(&mut env, &rules), string(&mut env, &candidates)) {
        (Some(r), Some(c)) => learn::add_json(&r, &c),
        _ => String::new(),
    };
    jstring_of(&mut env, &s)
}
