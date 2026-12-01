package j3.voicekey

import android.content.ClipboardManager
import android.view.accessibility.AccessibilityNodeInfo

/**
 * 直接驱动真实 Inject 的上屏决策，覆盖输入连接失效、焦点变化、连续多次识别与读不回正文的编辑器。
 * Android 侧全部是隔离桩，因此这些测试不证明真机交互可用。
 *
 * Drive the real Inject insertion policy through a stale input connection, moved focus,
 * consecutive dictations and an editor that cannot be read back. The Android side is fully
 * faked, so these tests do not establish device behavior.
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

fun main() {
    scenario("输入连接过期时识别结果仍写进输入框") {
        val s = svc()
        val target = box()
        s.focus = target
        s.link = Link("app", stale = true)
        equal(true, Inject.insert(s, target, "你好"))
        equal(listOf("你好"), AccessibilityNodeInfo.writes)
        equal(null, ClipboardManager.primary)
    }

    scenario("读不回正文的编辑器经输入连接提交，且只写一次") {
        val s = svc()
        val link = Link(null)
        s.link = link
        equal(true, Inject.insert(s, null, "你好"))
        equal("你好", link.body)
        equal(1, link.commits)
        equal(null, ClipboardManager.primary)
        equal(emptyList<String>(), s.hud.infos)
    }

    scenario("焦点已经换了输入框，结果落到新输入框") {
        val s = svc()
        val old = box(alive = false)
        val fresh = box()
        s.focus = fresh
        s.link = Link("app", stale = true)
        equal(true, Inject.insert(s, old, "你好"))
        equal("你好", fresh.text.toString())
        equal(listOf("你好"), AccessibilityNodeInfo.writes)
    }

    scenario("输入框不接受整体写回且连接已过期时不静默丢弃") {
        val s = svc()
        val target = box().apply { acceptsText = false }
        s.focus = target
        s.link = Link("app", stale = true)
        equal(false, Inject.insert(s, target, "你好"))
        equal("你好", ClipboardManager.primary)
        equal(1, s.hud.infos.size)
    }

    scenario("连续两次识别都上屏") {
        val s = svc()
        val target = box()
        s.focus = target
        s.link = Link("app", stale = true)
        equal(true, Inject.insert(s, target, "第一句"))
        equal(true, Inject.insert(s, target, "第二句"))
        equal(listOf("第一句", "第一句第二句"), AccessibilityNodeInfo.writes)
        equal("第一句第二句", target.text.toString())
        equal(null, ClipboardManager.primary)
    }

    println("$total deterministic insert tests, ${failed.size} failed (real Inject.kt; Android fakes).")
    if (failed.isNotEmpty()) {
        throw AssertionError("failed: ${failed.joinToString()}")
    }
}
