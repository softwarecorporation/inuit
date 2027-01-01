package software.corporation.inuit.host

import android.os.Build
import android.os.SystemClock
import android.test.InstrumentationTestCase
import android.view.accessibility.AccessibilityNodeInfo
import software.corporation.inuit.InuitView

@Suppress("DEPRECATION")
class ProgressTest : InstrumentationTestCase() {
    fun testAboveMaximum() = checkBar("""{"done":10,"total":8}""", 8f, 8f)
    fun testMissingValue() = checkBar("""{"total":12}""", 0f, 12f)
    fun testPartialValue() = checkBar("""{"done":3,"total":8}""", 3f, 8f)
    fun testLargeRange() = checkBar("""{"done":5e39,"total":1e40}""", 0.5f, 1f, listOf(5e39, 1e40))
    fun testSmallRange() = checkBar("""{"done":5e-51,"total":1e-50}""", 0.5f, 1f, listOf(5e-51, 1e-50))
    fun testRoundedToEmpty() = checkBar("""{"done":5e-46,"total":2e-45}""", 0.25f, 1f, listOf(5e-46, 2e-45))

    private fun checkBar(data: String, current: Float, max: Float, original: List<Double>? = null) {
        val activity = launchActivity(instrumentation.targetContext.packageName, HostActivity::class.java, null)
        try {
            val source = """{"version":7,"root":[{"kind":"progress","label":"Transfer","value":"{done}","max":"{total}"}]}"""
            val font = activity.assets.open("Geist[wght].ttf").use { it.readBytes() }
            val automation = instrumentation.uiAutomation
            instrumentation.runOnMainSync {
                val view = InuitView(activity)
                view.show(source.toByteArray(), font, byteArrayOf(), byteArrayOf())
                view.setData(data.toByteArray())
                activity.setContentView(view)
            }
            // Only a completed frame publishes the virtual children to Android.
            val deadline = SystemClock.uptimeMillis() + 30_000
            var bars: List<AccessibilityNodeInfo>
            do {
                SystemClock.sleep(100)
                bars = automation.rootInActiveWindow?.captions().orEmpty()
            } while (bars.isEmpty() && SystemClock.uptimeMillis() < deadline)
            val bar = bars.single()
            assertEquals("android.widget.ProgressBar", bar.className.toString())
            if (original == null || Build.VERSION.SDK_INT >= 30) assertEquals("Transfer", bar.text.toString())
            assertFalse(bar.isClickable)
            assertFalse(bar.actionList.contains(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK))
            val range = checkNotNull(bar.rangeInfo) { "Missing range for $data" }
            assertEquals(AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_FLOAT, range.type)
            assertEquals(0f, range.min, 0f)
            assertEquals(current, range.current, 0f)
            assertEquals(max, range.max, 0f)
            if (original != null) {
                val state = if (Build.VERSION.SDK_INT >= 30) bar.stateDescription.toString()
                    else bar.text.toString().removePrefix("Transfer, ")
                assertEquals(original, state.split(" / ").map { it.toDouble() })
            }
        } finally {
            instrumentation.runOnMainSync { activity.finish() }
        }
    }

    private fun AccessibilityNodeInfo.captions(): List<AccessibilityNodeInfo> = buildList {
        if (text?.startsWith("Transfer") == true) add(this@captions)
        if (contentDescription?.startsWith("Transfer") == true) add(this@captions)
        for (i in 0 until childCount) getChild(i)?.let { addAll(it.captions()) }
    }
}
