package j3.voicekey

import android.content.ClipboardManager
import android.view.accessibility.AccessibilityNodeInfo

/**
 * 直接驱动真实 Inject 的上屏决策，覆盖输入连接失效、焦点变化、连续多次识别，
 * 以及读不回正文时靠编辑器回报信号判断落字的三条分支。Android 侧全部是隔离桩，
 * 因此这些测试不证明真机交互可用。
 *
 * Drive the real Inject insertion policy through a stale input connection, moved focus,
 * consecutive dictations, and the three branches of the selection-signal verdict. The
 * Android side is fully faked, so these tests do not establish device behavior.
 */

private fun equal(expected: Any?, actual: Any?) =
    check(expected == actual) { "Expected <$expected>, got <$actual>" }

private var total = 0
private val failed = mutableListOf<String>()

/** 每个场景独立跑：失败只记账，最后一起报，便于一次看清所有路径 */
private fun scenario(name: String, body: () -> Unit) {
    total++
    AccessibilityNodeInfo.writes.clear()
    ClipboardManager.primary = null
    Diag.clear()
    try {
        body()
        println("PASS $name")
    } catch (e: Throwable) {
        failed += name
        println("FAIL $name: ${e.message}")
    }
}

/** 全新的服务与焦点状态；empty = null 表示读不到输入连接里的正文 */
private fun svc(): VoiceService = VoiceService().also {
    VoiceService.instance = it
    it.empty = null
}

/** 可写的输入框：默认空、光标在 0；alive = false 表示控件已被销毁 */
private fun box(text: String = "", app: String = "app", alive: Boolean = true): AccessibilityNodeInfo =
    AccessibilityNodeInfo().apply {
        this.text = text
        textSelectionStart = text.length
        textSelectionEnd = text.length
        packageName = app
        this.alive = alive
    }

/** 上一次上屏的结果：走同步路径时立刻返回，走判定窗口的由 advance() 推进 */
private fun VoiceService.insert(node: AccessibilityNodeInfo?, text: String): Outcome {
    val out = mutableListOf<Outcome>()
    Inject.insert(this, node, text) { out += it }
    advance()
    return out.single()
}

fun main() {
    scenario("输入连接过期时识别结果仍写进输入框") {
        val s = svc()
        val target = box()
        s.focus = target
        s.link = Link("app", stale = true)
        val out = s.insert(target, "你好")
        equal("settext:ok", out.path)
        equal(true, out.landed)
        equal(listOf("你好"), AccessibilityNodeInfo.writes)
        equal(null, ClipboardManager.primary)
    }

    scenario("焦点已经换了输入框，结果落到新输入框") {
        val s = svc()
        val old = box(alive = false)
        val fresh = box()
        s.focus = fresh
        s.link = Link("app", stale = true)
        equal(true, s.insert(old, "你好").landed)
        equal("你好", fresh.text.toString())
        equal(listOf("你好"), AccessibilityNodeInfo.writes)
    }

    scenario("读回正文确认落字（不依赖选区回调）") {
        val s = svc()
        val link = Link(null)
        s.link = link
        val out = s.insert(null, "你好")
        equal("commit:readback:ok", out.path)
        equal(true, out.landed)
        equal(1, link.commits)
        equal(null, ClipboardManager.primary)
        equal(emptyList<String>(), s.hud.infos)
    }

    scenario("读回已经定论时不再挂判定窗口") {
        val s = svc()
        s.link = Link(null)
        s.insert(null, "你好")
        equal(0, s.pending())
    }

    scenario("判定窗口只出一次结论，不会补写第二遍") {
        val s = svc()
        val target = box().apply { acceptsText = false }
        val link = Link(null, readable = false)
        s.focus = target
        s.link = link
        val out = mutableListOf<Outcome>()
        Inject.insert(s, target, "你好") { out += it }
        s.finishes++
        s.advance()
        s.advance()
        equal(1, out.size)
        equal("commit:finish:clipboard", out.single().path)
        equal(1, s.hud.infos.size)
        equal(emptyList<String>(), AccessibilityNodeInfo.writes)
    }

    scenario("选区回调证明落字（读不回正文的编辑器）") {
        val s = svc()
        val link = Link(null, readable = false)
        s.link = link
        val out = mutableListOf<Outcome>()
        Inject.insert(s, null, "你好") { out += it }
        s.selections++
        s.advance()
        equal("commit:selection:ok", out.single().path)
        equal(true, out.single().landed)
        equal(1, link.commits)
        equal(null, ClipboardManager.primary)
        equal(emptyList<String>(), s.hud.infos)
    }

    scenario("窗口内没有信号时判定 unknown，复制并提示，且不重复粘贴") {
        val s = svc()
        val target = box().apply { acceptsText = false }
        val link = Link(null, readable = false)
        s.focus = target
        s.link = link
        val out = mutableListOf<Outcome>()
        Inject.insert(s, target, "你好") { out += it }
        s.advance()
        equal("commit:unknown:clipboard", out.single().path)
        equal(false, out.single().landed)
        equal(1, link.commits)
        equal("你好", ClipboardManager.primary)
        equal(1, s.hud.infos.size)
        equal(emptyList<String>(), AccessibilityNodeInfo.writes)
    }

    scenario("回调显示焦点已移走时复制并提示") {
        val s = svc()
        val target = box().apply { acceptsText = false }
        val link = Link(null, readable = false)
        s.focus = target
        s.link = link
        val out = mutableListOf<Outcome>()
        Inject.insert(s, target, "你好") { out += it }
        s.finishes++
        s.advance()
        equal("commit:finish:clipboard", out.single().path)
        equal(false, out.single().landed)
        equal("你好", ClipboardManager.primary)
        equal(1, s.hud.infos.size)
    }

    scenario("读回确认没进去时粘贴，不再算失败") {
        val s = svc()
        val target = box().apply {
            acceptsText = false
            paste = "你好"
        }
        s.focus = target
        s.link = Link(null, acceptsCommit = false)
        val out = s.insert(target, "你好")
        equal("commit:readback:miss:paste", out.path)
        equal(true, out.landed)
        equal("你好", target.text.toString())
        equal(null, ClipboardManager.primary)
    }

    scenario("读回确认没进去又不能粘贴时复制并提示") {
        val s = svc()
        val target = box().apply { acceptsText = false }
        s.focus = target
        s.link = Link(null, acceptsCommit = false)
        val out = s.insert(target, "你好")
        equal("commit:readback:miss:clipboard", out.path)
        equal(false, out.landed)
        equal("你好", ClipboardManager.primary)
        equal(1, s.hud.infos.size)
    }

    scenario("连接落在别的应用且整体写回被拒时不提交") {
        val s = svc()
        val target = box(app = "mine").apply { acceptsText = false }
        val link = Link("other-app")
        s.focus = target
        s.link = link
        val out = s.insert(target, "你好")
        equal("commit:skip:clipboard", out.path)
        equal(0, link.commits)
        equal("你好", ClipboardManager.primary)
    }

    scenario("占位文字当正文且读不到真实正文时不整体写回") {
        val s = svc()
        val target = box("说点什么…").apply {
            textSelectionStart = -1
            textSelectionEnd = -1
        }
        val link = Link(null)
        s.focus = target
        s.link = link
        equal(true, s.insert(target, "你好").landed)
        equal(emptyList<String>(), AccessibilityNodeInfo.writes)
        equal("你好", link.body)
    }

    scenario("连续两次识别都上屏") {
        val s = svc()
        val target = box()
        s.focus = target
        s.link = Link("app", stale = true)
        equal(true, s.insert(target, "第一句").landed)
        equal(true, s.insert(target, "第二句").landed)
        equal(listOf("第一句", "第一句第二句"), AccessibilityNodeInfo.writes)
        equal("第一句第二句", target.text.toString())
        equal(null, ClipboardManager.primary)
    }

    scenario("诊断打开时每次上屏记一条并显示") {
        val s = svc()
        val target = box()
        s.focus = target
        s.link = Link("app", stale = true)
        Diag.on = true
        s.insert(target, "你好")
        equal(listOf("settext:ok"), Diag.lines)
        equal(listOf("settext:ok"), s.hud.diags)
        Diag.on = false
    }

    scenario("诊断关闭时不记录也不显示") {
        val s = svc()
        val target = box()
        s.focus = target
        s.link = Link("app", stale = true)
        Diag.on = false
        s.insert(target, "你好")
        equal(emptyList<String>(), Diag.lines)
        equal(emptyList<String>(), s.hud.diags)
    }

    println("$total deterministic insert tests, ${failed.size} failed (real Inject.kt; Android fakes).")
    if (failed.isNotEmpty()) {
        throw AssertionError("failed: ${failed.joinToString()}")
    }
}
