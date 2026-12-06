package j3.voicekey

/** crates/core 的 JNI 接口，实现见 android/rust */
object Native {
    const val PARTIAL = 0
    const val FINAL = 1
    const val ERROR = 2
    /** 连接中断后自动重连，录音不中断；text 为提示文案 */
    const val RECONNECT = 3

    init {
        System.loadLibrary("voicekey")
    }

    /** 在 Rust 工作线程上回调；每个会话恰好一次 FINAL 或 ERROR，重连期间可多次 RECONNECT */
    fun interface Listener {
        fun onEvent(kind: Int, text: String)
    }

    external fun init(dataDir: String)

    /** 引擎名无效返回 0 */
    external fun start(engine: String, sampleRate: Int, listener: Listener): Long
    external fun push(handle: Long, pcm: FloatArray, n: Int)
    external fun finish(handle: Long)

    /** 未 finish 则先 finish，不影响进行中的识别和回调 */
    external fun free(handle: Long)
    external fun prewarm(engine: String)
    external fun wtofflineReady(): Boolean

    /** 成功返回 null */
    external fun wtofflineUnpack(apk: String): String?

    /** 下载地址、字节数、MD5，换行分隔 */
    external fun wtofflineInfo(): String

    /** 上屏前去除句读标点，规则同桌面端：小数点、千分位、时间与网址中的符号保留 */
    external fun stripPunctuation(text: String): String

    /** 上屏前只去句尾标点，规则同桌面端：句中逗号、顿号、分号、冒号保留 */
    external fun stripTrailingPunctuation(text: String): String

    /** 上屏前按个人词表替换（最长匹配优先、单次扫描、区分大小写）；rules 为 [{"from":"错词","to":"正确词"}]，空或坏 JSON 原样返回 */
    external fun applyReplacements(text: String, rules: String): String

    /** 记一次上屏：json 为原记录（空串视为没有），at 为 unix 秒，packageName 不知道时传空串；返回新记录 JSON，只存本机 */
    external fun learnRecord(json: String, text: String, at: Long, packageName: String): String

    /** 最近一条未过期（24 小时内）的上屏文本，now 为 unix 秒；没有可纠正的为空串 */
    external fun learnLatest(json: String, now: Long): String

    /** 上屏原句与改好的句子逐字比对，返回 JSON：{"candidates":[{"rule":{"from","to","source"},"occurrences":N}],"too_large":false} */
    external fun learnDiff(before: String, after: String): String

    /** 把勾选的候选规则（[{"from","to","source":"learned"}]）并进词表，返回合并后的规则表 JSON；出错为空串 */
    external fun learnAdd(rules: String, candidates: String): String

    /** Jev 智能选择配置自检；可用返回 null，否则返回原因文本 */
    external fun jevCheck(config: String): String?

    /** 恰好回调一次 FINAL 或 ERROR，FINAL 文本为 JSON（Picked：index/alias/ms）；在 Rust 工作线程回调 */
    external fun jevPick(config: String, texts: Array<String>, listener: Listener)

    /** 恰好回调一次 FINAL 或 ERROR，FINAL 文本为 JSON（Tested：index/text/alias/ms/key）；在 Rust 工作线程回调 */
    external fun jevTest(config: String, listener: Listener)

    /** 保存登录 Cookie。空串退出；内容不全则不写 */
    external fun loginSet(id: String, cookie: String)

    external fun loginHas(id: String): Boolean

    /** 官方登录页，未知渠道为空串 */
    external fun loginPage(id: String): String

    /** 登录 Cookie 的域，未知渠道为空串 */
    external fun loginDomain(id: String): String

    /** 只留该渠道要求的登录项拼成 Cookie 头，凑不齐为空串 */
    external fun loginPick(id: String, cookie: String): String

    /** 联网校验登录 Cookie，恰好回调一次：通过 FINAL，失败 ERROR（原因）；在 Rust 工作线程回调 */
    external fun loginCheck(id: String, cookie: String, listener: Listener)
}
