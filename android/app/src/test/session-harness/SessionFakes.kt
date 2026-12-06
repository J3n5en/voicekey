@file:Suppress("UNUSED_PARAMETER")

package j3.voicekey

import android.view.accessibility.AccessibilityNodeInfo
import android.content.Context

enum class Channel(
    val id: String,
    val title: String,
    val short: String,
    val ready: Boolean = true,
    val needsLogin: Boolean = false,
    val loggedIn: Boolean = true,
) {
    A("a", "A", "A"), B("b", "B", "B"), C("c", "C", "C"), D("d", "D", "D"),
    E("e", "E", "E"), F("f", "F", "F"), G("g", "G", "G"), H("h", "H", "H"), I("i", "I", "I"),
    J("j", "J", "J", needsLogin = true, loggedIn = false)
    ;
    companion object {
        val online = entries.take(3)
        val Doubao = A
        fun of(id: String?) = entries.firstOrNull { it.id == id }
    }
}

object Keys {
    val DEFAULT = listOf(24)
    fun name(keys: List<Int>) = keys.joinToString("+")
}

object App { var prefs = Prefs(Context()) }

class Hud {
    val errors = mutableListOf<String>()
    val infos = mutableListOf<String>()
    fun error(text: String) { errors += text }
    fun info(text: String) { infos += text }
}

class VoiceService {
    val hud = Hud()
    val inserted = mutableListOf<String>()
    var insertOk = true
    var sends = 0
    var changes = 0
    fun focusedInput() = AccessibilityNodeInfo()
    fun onSessionChanged() { changes++ }
    fun onLevel(value: Float) {}
    fun send(node: AccessibilityNodeInfo?) { sends++ }

    /** 真机是固定 id 的一条通知，新的覆盖旧的；替身记下每次发出的文字和通知栏里此刻那一条 */
    fun notifyCorrectable(text: String) {
        correctablePosts += text
        correctableShown = text
    }

    companion object {
        val correctablePosts = mutableListOf<String>()
        /** 通知栏里此刻的「刚才上屏」通知；撤回后为 null */
        var correctableShown: String? = null
        fun cancelCorrectable(ctx: Context) { correctableShown = null }
        fun resetCorrectable() {
            correctablePosts.clear()
            correctableShown = null
        }
    }
}

class Recorder(onPcm: (FloatArray, Int) -> Unit, onLevel: (Float) -> Unit, onSilenced: () -> Unit) {
    fun stop() {}
    companion object { const val RATE = 16_000 }
}

object MicService { fun start(svc: VoiceService) {} }

/** 真机的 AccessibilityNodeInfo.packageName；替身固定给一个包名，用来验证上屏记录带上了目标应用 */
val AccessibilityNodeInfo.packageName: CharSequence? get() = "test.app"

class Typer(node: AccessibilityNodeInfo) {
    fun update(text: String): Boolean {
        updates += text
        return false
    }

    companion object {
        /** 实时写入过的文字，用来验证流式上屏拿到的是处理后的文本 */
        val updates = mutableListOf<String>()
    }
}
object Inject {
    fun insert(svc: VoiceService, node: AccessibilityNodeInfo?, text: String): Boolean {
        svc.inserted += text
        return svc.insertOk
    }
}

/**
 * 保留释放后的监听器，以验证 free 不取消识别、晚到事件由真实 Session 的状态与代际校验丢弃。
 *
 * Listeners survive handle release: free does not cancel recognition, so the real Session
 * must reject late events using its terminal-state and generation checks.
 */
object Native {
    const val PARTIAL = 0
    const val FINAL = 1
    const val ERROR = 2
    const val RECONNECT = 3
    val listeners = mutableMapOf<Long, (Int, String) -> Unit>()
    val freed = mutableListOf<Long>()
    val finished = mutableListOf<Long>()
    data class JevRequest(val config: String, val texts: List<String>, val callback: (Int, String) -> Unit)
    val jev = mutableListOf<JevRequest>()
    var jevError: String? = "disabled"
    private var nextHandle = 1L

    fun reset() {
        listeners.clear()
        freed.clear()
        finished.clear()
        jev.clear()
        jevError = "disabled"
        replaceCalls = 0
        lastRules = ""
        stripCalls = 0
        trailingCalls = 0
        records.clear()
        adds.clear()
        learnAddFails = false
        nextHandle = 1L
    }

    fun start(id: String, rate: Int, listener: (Int, String) -> Unit): Long {
        val handle = nextHandle++
        listeners[handle] = listener
        return handle
    }
    fun push(handle: Long, pcm: FloatArray, n: Int) {}
    fun finish(handle: Long) { finished += handle }
    fun free(handle: Long) { freed += handle }
    fun prewarm(id: String) {}
    fun jevCheck(config: String) = jevError
    fun jevPick(config: String, texts: Array<String>, listener: (Int, String) -> Unit) {
        jev += JevRequest(config, texts.toList(), listener)
    }

    /**
     * 接线替身：只去掉中文句读（ASCII 数字、时间、网址保持原样），用来验证开关是否真的走到上屏路径。
     * 真实剥离规则在 crates/core/src/util.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-in: strip Chinese sentence marks only, so tests prove the setting reaches the
     * insertion paths. The real rule lives in crates/core/src/util.rs and is covered by Rust tests.
     */
    var stripCalls = 0
    fun stripPunctuation(text: String): String {
        stripCalls++
        return text.filterNot { it in "，。！？；：、" }
    }

    /**
     * 接线替身：只去掉结尾的中文句号、叹号、问号，用来验证「只去句尾」档是否真的走到上屏路径。
     * 真实规则在 crates/core/src/util.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-in: trim trailing Chinese sentence marks only, so tests prove the trailing mode
     * reaches the insertion paths. The real rule lives in crates/core/src/util.rs and is covered by Rust tests.
     */
    var trailingCalls = 0
    fun stripTrailingPunctuation(text: String): String {
        trailingCalls++
        return text.trimEnd().trimEnd('。', '！', '？')
    }

    /**
     * 接线替身：只做「最长优先、单次扫描」的最小替换，用来验证规则真的从 Prefs 走到了上屏路径，
     * 以及「先替换、后标点」的顺序。真实规则在 crates/core/src/lexicon.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-in: a minimal longest-first single-pass replacement, so tests prove the rules reach the
     * insertion paths and that replacement runs before punctuation. The real rule lives in
     * crates/core/src/lexicon.rs and is covered by Rust tests.
     */
    var replaceCalls = 0
    var lastRules = ""
    fun applyReplacements(text: String, rules: String): String {
        replaceCalls++
        lastRules = rules
        val pairs = Regex("\"from\":\"([^\"]*)\",\"to\":\"([^\"]*)\"")
            .findAll(rules)
            .map { it.groupValues[1] to it.groupValues[2] }
            .filter { it.first.isNotEmpty() }
            .sortedByDescending { it.first.length }
            .toList()
        val out = StringBuilder()
        var i = 0
        while (i < text.length) {
            val hit = pairs.firstOrNull { text.startsWith(it.first, i) }
            if (hit == null) {
                out.append(text[i])
                i++
            } else {
                out.append(hit.second)
                i += hit.first.length
            }
        }
        return out.toString()
    }

    /**
     * 接线替身：learnRecord 记下每次调用，把新的一句排在最前；learnLatest 取最前一条未过期的，过期口径同 core 的 fresh（相差不超过 24 小时）。
     * 真实的去空白与 10 条上限在 crates/core/src/learn.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-ins: learnRecord logs each call and puts the new sentence first; learnLatest reads the first unexpired one,
     * using core's fresh rule (at most 24 hours old). Blank skipping and the 10-item cap live in crates/core/src/learn.rs and
     * are covered by Rust tests.
     */
    data class Record(val json: String, val text: String, val at: Long, val packageName: String)
    val records = mutableListOf<Record>()
    fun learnRecord(json: String, text: String, at: Long, packageName: String): String {
        records += Record(json, text, at, packageName)
        val item = "{\"text\":\"$text\",\"at\":$at,\"package\":\"$packageName\"}"
        return if (json.isEmpty() || json == "[]") "[$item]" else "[$item," + json.removePrefix("[")
    }
    fun learnLatest(json: String, now: Long) = Regex("\"text\":\"([^\"]*)\",\"at\":(-?\\d+)")
        .findAll(json)
        .firstOrNull { now - it.groupValues[2].toLong() <= 24 * 60 * 60 }
        ?.groupValues?.get(1) ?: ""

    /**
     * 接线替身：learnDiff 只掐掉相同的头尾，剩下的一段当作一条学到的候选；learnAdd 把候选接在规则表后面并记下参数。
     * 真实的逐字比对、去重与条数上限在 crates/core/src/learn.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-ins: learnDiff trims the shared head and tail and offers the rest as one learned candidate; learnAdd
     * appends the candidates to the rule table and logs its arguments. The real character diff, dedup and cap live in
     * crates/core/src/learn.rs and are covered by Rust tests.
     */
    fun learnDiff(before: String, after: String): String {
        val head = before.commonPrefixWith(after).length
        val tail = before.drop(head).commonSuffixWith(after.drop(head)).length
        val from = before.substring(head, before.length - tail)
        val to = after.substring(head, after.length - tail)
        val candidates = if (from.isEmpty()) "" else "{\"rule\":{\"from\":\"$from\",\"to\":\"$to\",\"source\":\"learned\"},\"occurrences\":1}"
        return "{\"candidates\":[$candidates],\"too_large\":false}"
    }
    val adds = mutableListOf<Pair<String, String>>()
    /** 模拟 JNI 出错：真实 learnAdd 此时返回空串 */
    var learnAddFails = false
    fun learnAdd(rules: String, candidates: String): String {
        adds += rules to candidates
        if (learnAddFails) return ""
        if (rules.isEmpty() || rules == "[]") return candidates
        return rules.removeSuffix("]") + "," + candidates.removePrefix("[")
    }
}
