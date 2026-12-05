package j3.voicekey

/**
 * 直接驱动真实的悬浮球判据（BubbleTouch 的位移与落位、BubblePress 的按压状态机），
 * 验证移动优先、长按阈值与位置钳制。纯逻辑，不依赖 Android framework；
 * 这些测试不证明真机触摸与浮窗摆放行为。
 *
 * Drive the real bubble predicates: move-first drag, long-press timing and position clamping.
 * Pure logic with no Android framework; these tests say nothing about real touch or window placement.
 */
private fun equal(expected: Any?, actual: Any?) =
    check(expected == actual) { "Expected <$expected>, got <$actual>" }

private var passed = 0
private fun test(name: String, body: () -> Unit) {
    try {
        body()
        passed++
        println("PASS $name")
    } catch (e: Throwable) {
        throw AssertionError("FAIL $name", e)
    }
}

/** 按下一路走到松手，返回状态机给出的结论 */
private fun gesture(slop: Int = SLOP, body: (BubblePress) -> Unit): BubblePress.Up {
    val p = BubblePress(slop)
    p.down()
    body(p)
    return p.up()
}

private const val SLOP = 24

fun main() {
    test("位移刚好到 slop 不算拖动，超过才算") {
        check(!BubbleTouch.beyondSlop(24f, 0f, SLOP))
        check(BubbleTouch.beyondSlop(24.5f, 0f, SLOP))
        check(BubbleTouch.beyondSlop(0f, -30f, SLOP))
        check(!BubbleTouch.beyondSlop(16f, 16f, SLOP))
        check(BubbleTouch.beyondSlop(17f, 17f, SLOP))
    }

    test("短按：没到阈值就松手算点按，晚到的长按回调被丢弃") {
        val p = BubblePress(SLOP)
        p.down()
        equal(BubblePress.Up.Tap, p.up())
        check(!p.hold())
        equal(BubblePress.Up.None, p.up())
    }

    test("长按到点开始识别，松手结束识别") {
        val p = BubblePress(SLOP)
        p.down()
        check(p.hold())
        check(!p.hold())
        equal(BubblePress.Up.Hold, p.up())
    }

    test("移动优先：越过 slop 立刻转拖动，长按作废，松手不识别") {
        var starts = 0
        val out = gesture { p ->
            if (p.move(0f, 12f)) starts++
            if (p.move(0f, 30f)) starts++
            check(!p.hold()) { "长按计时器作废后到点不该识别" }
            p.move(0f, 90f)
            check(!p.hold())
        }
        equal(1, starts)
        equal(BubblePress.Up.Drag, out)
    }

    test("slop 以内的抖动不取消长按") {
        val out = gesture { p ->
            check(!p.move(0f, 12f))
            check(p.hold())
        }
        equal(BubblePress.Up.Hold, out)
    }

    test("长按已触发后移动不转拖动：松开说话时手抖不截断录音") {
        val out = gesture { p ->
            check(p.hold())
            check(!p.move(0f, 40f))
        }
        equal(BubblePress.Up.Hold, out)
    }

    test("松手后再按不会继承上一次的拖动") {
        val p = BubblePress(SLOP)
        p.down()
        p.move(0f, 30f)
        equal(BubblePress.Up.Drag, p.up())
        p.down()
        equal(BubblePress.Up.Tap, p.up())
    }

    test("拖动时浮窗坐标按位移平移，落位后钳在屏内") {
        val startX = 924
        val startY = 700
        equal(624, BubbleTouch.settleX(startX + (-300), 1080, 156))
        equal(700, BubbleTouch.settleY(startY + 0, 2400, 156))
        equal(924, BubbleTouch.settleX(startX + 300, 1080, 156))
    }

    test("落位：屏内位置原样保留，不弹回默认落点") {
        equal(300, BubbleTouch.settleX(300, 1080, 156))
        equal(700, BubbleTouch.settleY(700, 2400, 156))
        equal(0, BubbleTouch.settleX(0, 1080, 156))
        equal(924, BubbleTouch.settleX(924, 1080, 156))
    }

    test("落位：越界吸附到最近一侧，纵向位置保留") {
        equal(0, BubbleTouch.settleX(-400, 1080, 156))
        equal(0, BubbleTouch.settleY(-400, 2400, 156))
        equal(924, BubbleTouch.settleX(4000, 1080, 156))
        equal(2244, BubbleTouch.settleY(4000, 2400, 156))
        equal(2244, BubbleTouch.settleY(2245, 2400, 156))
    }

    test("旋转后恢复：横屏旧坐标钳进竖屏并吸附到最近一侧，纵向不动") {
        equal(924, BubbleTouch.settleX(980, 1080, 156))
        equal(700, BubbleTouch.settleY(700, 2400, 156))
        equal(0, BubbleTouch.settleX(-8, 1080, 156))
    }

    test("屏幕比球还小时坐标不越界") {
        equal(0, BubbleTouch.settleX(5, 100, 156))
        equal(0, BubbleTouch.settleY(5, 100, 156))
    }

    test("落位幂等：重复钳制结果不变") {
        for (x in listOf(-400, 0, 300, 924, 4000)) {
            val once = BubbleTouch.settleX(x, 1080, 156)
            equal(once, BubbleTouch.settleX(once, 1080, 156))
        }
    }

    test("长按计时器早到要补齐，晚到照常触发") {
        equal(1L, BubbleTouch.longPressWait(499, 0, 500))
        equal(0L, BubbleTouch.longPressWait(500, 0, 500))
        equal(0L, BubbleTouch.longPressWait(900, 0, 500))
    }

    println("$passed deterministic bubble tests passed (real BubbleTouch.kt; no Android framework).")
}
