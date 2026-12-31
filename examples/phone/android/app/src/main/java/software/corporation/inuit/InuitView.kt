package software.corporation.inuit

import android.content.Context
import android.graphics.Matrix
import android.graphics.Rect
import android.os.Bundle
import android.util.AttributeSet
import android.view.KeyEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.VelocityTracker
import android.view.ViewConfiguration
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.CursorAnchorInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.TextAttribute
import android.widget.OverScroller
import java.math.MathContext
import kotlin.math.hypot
import org.json.JSONArray

/**
 * A screen that Inuit draws with Vulkan on the surface of this view.
 *
 * The app gives the screen once, with [show], and its data with [setData]. Each
 * event of the screen reaches [onEvent] as one JSON object on one line, on the
 * main thread. The view forwards its touches and its keyboard to Inuit. The
 * app forwards nothing.
 *
 * A finger that drags the screen scrolls it, as a wheel scrolls a box on a
 * Mac, and a fling continues the scroll until it slows down or a new touch
 * begins. A touch that moved is no tap.
 *
 * The screen reader of Android reads the screen through this view: each button,
 * input, named image and text outside another control in the last frame is one
 * virtual child of the view,
 * with its name and its state, and the screen reader can activate a button or
 * an input. In touch exploration the finger hovers over a child to hear it, and
 * a double tap activates the child that has the accessibility focus.
 *
 * The view keeps the screen clear of the bars of the system, so that the screen
 * starts below the status bar and ends above the bar of the gestures. An app
 * that lays the view out inside a window that already keeps clear of them loses
 * nothing: the view then gets no bars to keep clear of.
 *
 * The surface of the view goes away when its window is hidden and is made anew
 * when the window returns. The view then gives the same screen to the new
 * surface, so the screen keeps its data, the text of its fields and their focus.
 * When the view leaves its window for good, as when its activity is made again
 * as the phone turns, the screen ends: the app shows it again and gives the
 * data again.
 *
 * The app adds this one file to its module and puts `libinuit_android.so` for
 * each ABI into `jniLibs`. The name of this class decides the names of the
 * native functions, so it keeps its package.
 */
open class InuitView(context: Context, attrs: AttributeSet? = null) : SurfaceView(context, attrs), SurfaceHolder.Callback {
    /** The screen Inuit draws, or 0 when no surface shows it. */
    private var handle = 0L
    /** The screen while the view has no surface, waiting for the next one. */
    private var kept = 0L
    private var shown: Shown? = null
    private val keyboard = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
    private var composingRegion: Pair<Int, Int>? = null
    private val accessibility = context.getSystemService(Context.ACCESSIBILITY_SERVICE) as AccessibilityManager

    private class Shown(
        val source: ByteArray,
        val sans: ByteArray,
        val bold: ByteArray,
        val mono: ByteArray,
        val scale: Float,
    )

    init {
        holder.addCallback(this)
        isFocusable = true
        isFocusableInTouchMode = true
        // The view draws its controls itself, so the system cannot see that
        // they are there: left to itself it leaves the view and its children
        // out of the tree that a screen reader reads.
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
    }

    /** Gives Inuit the screen to draw: an `.inui` file or View IR as JSON.
     *
     * [sans] is the font every text is drawn with, [bold] draws the heavier
     * weights when that font is not variable, and [mono] draws the monospace
     * family. Each may be empty, and then Inuit takes the font of the phone.
     * [scale] is the device pixels of the surface for each point of the
     * screen, which is the density of the display.
     *
     * The screen has no data until [setData] gives it some. It is shown when
     * the view has a surface. Calling this again ends the screen and shows a
     * new one. */
    fun show(source: ByteArray, sans: ByteArray, bold: ByteArray, mono: ByteArray) {
        close()
        shown = Shown(source, sans, bold, mono, resources.displayMetrics.density)
        attachIfReady()
    }

    /** Gives the screen new data: one JSON object. Returns 0 when it was laid
     * out again, 1 when the bytes were the same as before, and -1 when they are
     * not a JSON object. */
    fun setData(data: ByteArray): Int {
        val screen = handle
        if (screen == 0L) {
            // No screen is made yet to read the data. It is kept for the screen that is made, and only a JSON object is kept.
            if (pendingData?.contentEquals(data) == true) return 1
            if (nativeSetData(0L, data) != 0) return -1
            pendingData = data.copyOf()
            return 0
        }
        return nativeSetData(screen, data).also { draw() }
    }

    /** Ends the screen. The view shows nothing until [show] is called again. */
    fun close() {
        shown = null
        pendingData = null
        composingRegion = null
        hadFocus = false
        if (handle != 0L) {
            nativeDetach(handle)
            handle = 0L
        }
        if (kept != 0L) {
            nativeRelease(kept)
            kept = 0L
        }
        // The screen ended, so it holds no control for the screen reader.
        readControls()
    }

    /** Receives one JSON object on one line for each event of the screen. The
     * app overrides it, or passes a function to [setOnEvent]. */
    open fun onEvent(line: String) {
        onEvent?.invoke(line)
    }

    private var onEvent: ((String) -> Unit)? = null

    /** Sets the function that receives each event of the screen. */
    fun setOnEvent(handler: (String) -> Unit) {
        onEvent = handler
    }

    private var pendingData: ByteArray? = null

    private external fun nativeAttach(surface: android.view.Surface, scale: Float, source: ByteArray, sans: ByteArray, bold: ByteArray, mono: ByteArray): Long
    private external fun nativePark(handle: Long): Long
    private external fun nativeDetach(handle: Long)
    private external fun nativeReattach(surface: android.view.Surface, kept: Long): Long
    private external fun nativeRelease(kept: Long)
    private external fun nativeSetFrame(handle: Long, width: Int, height: Int)
    private external fun nativeSetData(handle: Long, data: ByteArray): Int
    private external fun nativeFrame(handle: Long): Int
    private external fun nativePending(handle: Long): Boolean
    private external fun nativeTap(handle: Long, x: Float, y: Float)
    private external fun nativeScroll(handle: Long, x: Float, y: Float, dx: Float, dy: Float)
    private external fun nativeReplace(handle: Long, start: Int, end: Int, cursor: Int, text: ByteArray)
    private external fun nativeConfirmRegion(handle: Long, start: Int, end: Int, cursor: Int, text: ByteArray)
    private external fun nativeComposingRegion(handle: Long, start: Int, end: Int)
    private external fun nativeIme(handle: Long, text: ByteArray, composing: Boolean, cursor: Int)
    private external fun nativeRemove(handle: Long, before: Int, after: Int, codePoints: Boolean)
    private external fun nativeUnmark(handle: Long)
    private external fun nativeKey(handle: Long, key: Int)
    private external fun nativeSelection(handle: Long, selection: IntArray, composing: IntArray): Boolean
    private external fun nativeCaret(handle: Long, rect: FloatArray): Boolean
    private external fun nativeControls(handle: Long): String
    private external fun nativeActivate(handle: Long, path: String): Boolean

    /** Shows the screen on the surface of this view: the screen that was kept
     * when the last surface went away, or a new one. */
    private fun attachIfReady() {
        val screen = shown ?: return
        val surface = holder.surface ?: return
        if (!holder.surface.isValid || handle != 0L) return
        val kept = kept
        this.kept = 0L
        handle = if (kept != 0L) {
            nativeReattach(surface, kept)
        } else {
            nativeAttach(surface, screen.scale, screen.source, screen.sans, screen.bold, screen.mono)
        }
        pendingData?.let { setData(it) }
        pendingData = null
        draw()
    }

    /** Draws the screen on the next frame of the display if something changed.
     * Inuit does not wait for the graphics processor, so this is repeated on
     * each frame until the picture of the screen has reached the surface. */
    private fun draw() {
        val screen = handle
        if (screen == 0L) return
        postOnAnimation {
            if (handle == screen) {
                val drew = nativeFrame(screen)
                tellKeyboard(drew != 0)
                // Each frame that drew replaces the controls and their actions.
                if (drew != 0) readControls()
                if (nativePending(screen)) draw()
            }
        }
    }

    /** Whether a field had the focus after the last frame, and whether a tap
     * was forwarded that no frame has read yet. */
    private var hadFocus = false
    private var tapped = false

    /** Tells the input method where the caret is after a frame. The keyboard
     * comes up after a frame that read a tap and found a field with the focus,
     * and goes away when the field loses it. The screen says a field has the
     * focus by reporting a caret. */
    private fun tellKeyboard(drew: Boolean) {
        val screen = handle
        val selection = IntArray(2)
        val composing = IntArray(2)
        val hasFocus = screen != 0L && nativeSelection(screen, selection, composing)
        if (hasFocus) {
            keyboard.updateSelection(this, minOf(selection[0], selection[1]), maxOf(selection[0], selection[1]), composing[0], composing[1])
            val rect = FloatArray(4)
            if (nativeCaret(screen, rect)) {
                val at = IntArray(2)
                getLocationOnScreen(at)
                // The rectangle of the caret is in points and the origin of the view is in pixels of the screen.
                val left = at[0] + rect[0] * density
                val top = at[1] + rect[1] * density
                // The coordinates are those of the screen, so the transform is the identity.
                val info = CursorAnchorInfo.Builder()
                    .setMatrix(Matrix())
                    .setInsertionMarkerLocation(left + rect[2] * density, top, top, top + rect[3] * density, 0)
                    .build()
                keyboard.updateCursorAnchorInfo(this, info)
            }
        } else if (hadFocus && hasFocus()) {
            keyboard.hideSoftInputFromWindow(windowToken, 0)
        }
        hadFocus = hasFocus
        if (!drew) {
            // The frame drew nothing, so it has not read the tap yet. The tap waits for the frame that reads it.
            return
        }
        val show = tapped
        tapped = false
        if (hasFocus && show) keyboard.showSoftInput(this, 0)
    }

    /** A button, an input or a text of the screen as the screen reader reads
     * it, from the last frame that drew. Its rectangle is in points, as the
     * native layer reports it. Two frames that drew the same controls read the
     * same, and the screen reader is told nothing. */
    private data class Control(
        val path: String,
        val readerKey: String,
        val role: String,
        val semanticRole: String,
        val required: Boolean,
        val invalid: Boolean,
        val name: String,
        val value: String?,
        val min: Double?,
        val max: Double?,
        val focused: Boolean,
        val disabled: Boolean,
        val left: Float,
        val top: Float,
        val right: Float,
        val bottom: Float,
    )

    /** A virtual child of the view: the control it stands for and its number. */
    private class Child(val number: Int, val control: Control)

    /** The virtual children of the last frame that drew, in reading order. */
    private var controls: List<Child> = emptyList()

    /** A moved row keeps its number. A replacement never inherits it. */
    private val numbers = HashMap<Pair<String, String>, Int>()
    private fun number(control: Control) = control.readerKey to control.name

    /** The number the next control gets, which no control had before. */
    private var nextNumber = 1

    /** The virtual child that has the accessibility focus, and the one under
     * the finger in touch exploration: its number, or HOST when there is none. */
    private var focusedChild = HOST
    private var hoveredChild = HOST

    /** The tree the screen reader reads: the view itself, and under it one
     * virtual child for each control of the last frame that drew. */
    private val provider = object : AccessibilityNodeProvider() {
        override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? =
            if (virtualViewId == HOST) hostNode() else child(virtualViewId)?.let(::node)

        override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean =
            if (virtualViewId == HOST) performAccessibilityAction(action, arguments) else perform(virtualViewId, action)

        override fun findFocus(focus: Int): AccessibilityNodeInfo? {
            // The system asks the view that has a focus for the child that has it.
            val child = when (focus) {
                AccessibilityNodeInfo.FOCUS_ACCESSIBILITY -> child(focusedChild)
                AccessibilityNodeInfo.FOCUS_INPUT -> controls.firstOrNull { it.control.focused }
                else -> null
            }
            return child?.let(::node)
        }
    }

    override fun getAccessibilityNodeProvider(): AccessibilityNodeProvider = provider

    /** The virtual child that has a number, or none when no control has it anymore. */
    private fun child(number: Int): Child? = controls.firstOrNull { it.number == number }

    /** Reads the controls of the frame that drew last and makes the virtual
     * children anew: each frame replaces the controls, even those whose path
     * stayed. When they changed, the screen reader is told that the content of
     * the window changed. A control that is gone takes the accessibility focus
     * and the hover with it. */
    private fun readControls() {
        val screen = handle
        val fresh = if (screen == 0L) emptyList() else read(nativeControls(screen))
        if (fresh == controls.map { it.control }) return
        controls = fresh.map { control -> Child(numbers.getOrPut(number(control)) { nextNumber++ }, control) }
        numbers.keys.retainAll(fresh.mapTo(HashSet(), ::number))
        if (child(focusedChild) == null) clearAccessibilityFocus()
        if (child(hoveredChild) == null) hoverLeave()
        if (!accessibility.isEnabled) return
        val parent = parent ?: return
        val event = AccessibilityEvent.obtain(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
        onInitializeAccessibilityEvent(event)
        event.contentChangeTypes = AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE
        parent.requestSendAccessibilityEvent(this, event)
    }

    /** Reads what the native layer reports about the controls: one JSON array. */
    private fun read(json: String): List<Control> {
        val array = JSONArray(json)
        return List(array.length()) { at ->
            val entry = array.getJSONObject(at)
            val rect = entry.getJSONArray("rect")
            val left = rect.getDouble(0).toFloat()
            val top = rect.getDouble(1).toFloat()
            Control(
                path = entry.getString("path"),
                readerKey = entry.getString("readerKey"),
                role = entry.getString("role"),
                semanticRole = entry.getString("semanticRole"),
                required = entry.getBoolean("required"),
                invalid = entry.getBoolean("invalid"),
                name = entry.getString("name"),
                value = if (entry.isNull("value")) null else entry.getString("value"),
                min = entry.optString("min").toDoubleOrNull(),
                max = entry.optString("max").toDoubleOrNull(),
                focused = entry.getBoolean("focused"),
                disabled = entry.getBoolean("disabled"),
                left = left,
                top = top,
                right = left + rect.getDouble(2).toFloat(),
                bottom = top + rect.getDouble(3).toFloat(),
            )
        }
    }

    /** The class the screen reader names a control by, which gives it its role. */
    private fun className(control: Control): String = when (control.semanticRole) {
        "switch" -> "android.widget.Switch"
        "checkbox" -> "android.widget.CheckBox"
        "spinbutton" -> "android.widget.NumberPicker"
        "progressbar" -> "android.widget.ProgressBar"
        else -> when (control.role) {
            "button" -> "android.widget.Button"
            "input" -> "android.widget.EditText"
            "image" -> "android.widget.ImageView"
            else -> "android.widget.TextView"
        }
    }

    /** The node of the view itself, with one virtual child for each control.
     * Its bounds, that it is visible and its class are set here as they are
     * set for a child: the system leaves a node with no bounds or with no
     * visibility out of the tree that a screen reader reads. */
    @Suppress("DEPRECATION")
    private fun hostNode(): AccessibilityNodeInfo {
        val node = AccessibilityNodeInfo.obtain(this)
        for (child in controls) node.addChild(this, child.number)
        val at = IntArray(2)
        getLocationOnScreen(at)
        node.setBoundsInParent(Rect(0, 0, width, height))
        node.setBoundsInScreen(Rect(at[0], at[1], at[0] + width, at[1] + height))
        node.isVisibleToUser = true
        node.className = android.view.View::class.java.name
        return node
    }

    /** The node the screen reader reads for a control. A button or an input is
     * named by its content description and can be clicked, which activates it; an
     * input also carries its value as its text. A text carries its name as its
     * text and is only read. */
    @Suppress("DEPRECATION")
    private fun node(child: Child): AccessibilityNodeInfo {
        val control = child.control
        val number = child.number
        val node = AccessibilityNodeInfo.obtain()
        val pressable = control.role == "button" || control.role == "input"
        node.className = className(control)
        node.setPackageName(context.packageName)
        node.setViewIdResourceName(control.path)
        node.setSource(this, number)
        node.setParent(this)
        node.isVisibleToUser = true
        node.isEnabled = !control.disabled
        node.isFocusable = pressable && !control.disabled
        node.isFocused = control.focused
        node.isClickable = pressable && !control.disabled
        if (node.isClickable) node.addAction(AccessibilityNodeInfo.ACTION_CLICK)
        if (pressable || control.role == "image") {
            node.contentDescription = control.name
        } else {
            node.text = control.name
        }
        if (control.role == "input") {
            node.text = control.value
            node.isEditable = !control.disabled
            node.isContentInvalid = control.invalid
            if (android.os.Build.VERSION.SDK_INT >= 30 && control.required) node.stateDescription = "Required"
        } else if (control.role == "button" && control.value != null) {
            if (android.os.Build.VERSION.SDK_INT >= 30) node.stateDescription = control.value
            else node.contentDescription = "${control.name}, ${control.value}"
        } else if (control.semanticRole == "progressbar") {
            val min = control.min
            val max = control.max
            val current = control.value?.toDoubleOrNull()
            if (min != null && max != null && current != null && min.isFinite() && max.isFinite() &&
                min < max && current in min..max) {
                val type = AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_FLOAT
                val low = min.toFloat()
                val high = max.toFloat()
                val value = current.toFloat()
                // RangeInfo accepts only floats. Keep a partial bar from rounding to empty or full.
                node.rangeInfo = if (low.isFinite() && high.isFinite() && low < high &&
                    (current == min || value > low) && (current == max || value < high)) {
                    AccessibilityNodeInfo.RangeInfo.obtain(type, low, high, value)
                } else {
                    // Don't read out the rounding noise from scaling a JSON exponent one digit at a time.
                    fun spoken(number: Double) = number.toBigDecimal(MathContext(15)).stripTrailingZeros()
                    val amount = "${spoken(current)} / ${spoken(max)}"
                    if (android.os.Build.VERSION.SDK_INT >= 30) node.stateDescription = amount
                    else node.text = if (control.name.isEmpty()) amount else "${control.name}, $amount"
                    val fraction = (current - min) / (max - min)
                    AccessibilityNodeInfo.RangeInfo.obtain(type, 0f, 1f, fraction.toFloat())
                }
            }
        }
        node.isAccessibilityFocused = number == focusedChild
        node.addAction(if (number == focusedChild) AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS else AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS)
        // A point of the screen is that many pixels, in the coordinates of the view.
        val rect = Rect((control.left * density).toInt(), (control.top * density).toInt(), (control.right * density).toInt(), (control.bottom * density).toInt())
        node.setBoundsInParent(rect)
        val at = IntArray(2)
        getLocationOnScreen(at)
        node.setBoundsInScreen(rect.apply { offset(at[0], at[1]) })
        return node
    }

    /** Performs an action the screen reader asks for on a virtual child. A
     * click activates its control and is reported as a view reports it. */
    private fun perform(number: Int, action: Int): Boolean {
        val child = child(number) ?: return false
        return when (action) {
            AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS -> requestAccessibilityFocus(number)
            AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS -> number == focusedChild && clearAccessibilityFocus()
            // What is returned says whether the control was activated. The event that says it was clicked is sent after, and the screen reader is told nothing when the system takes no event.
            AccessibilityNodeInfo.ACTION_CLICK -> activate(child.control).also { if (it) sendEvent(number, AccessibilityEvent.TYPE_VIEW_CLICKED) }
            else -> false
        }
    }

    /** Activates a control as a tap on it does: the next frame presses it, and
     * the keyboard comes up when an input gives a field the focus, as it does
     * after a tap on one. The view takes the input focus of Android for that,
     * as it does for a touch. Returns false when the screen has no such control
     * anymore or it is disabled. */
    private fun activate(control: Control): Boolean {
        val screen = handle
        if (screen == 0L || !nativeActivate(screen, control.readerKey)) return false
        composingRegion = null
        if (control.role == "input") {
            requestFocus()
            tapped = true
        }
        draw()
        return true
    }

    /** Gives the accessibility focus to a virtual child, as the system gives it
     * to a view. The child that had it loses it first. */
    private fun requestAccessibilityFocus(number: Int): Boolean {
        if (number == focusedChild) return false
        clearAccessibilityFocus()
        focusedChild = number
        sendEvent(number, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED)
        return true
    }

    /** Takes the accessibility focus away from the child that has it. */
    private fun clearAccessibilityFocus(): Boolean {
        val number = focusedChild
        if (number == HOST) return false
        focusedChild = HOST
        return sendEvent(number, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED)
    }

    /** Tells the screen reader about a virtual child, or about the view itself
     * when the number is HOST. Returns whether the event was sent. The system
     * takes no event while accessibility is off, and throws when one is sent. */
    private fun sendEvent(number: Int, type: Int): Boolean {
        if (!accessibility.isEnabled) return false
        val parent = parent ?: return false
        val event = AccessibilityEvent.obtain(type)
        if (number == HOST) {
            onInitializeAccessibilityEvent(event)
        } else {
            val control = child(number)?.control ?: return false
            event.setSource(this, number)
            event.setPackageName(context.packageName)
            event.className = className(control)
            event.setContentDescription(control.name)
            event.setEnabled(!control.disabled)
        }
        return parent.requestSendAccessibilityEvent(this, event)
    }

    /** In touch exploration the finger hovers over the screen, and the screen
     * reader hears the control under it. The control the finger enters and the
     * one it leaves are reported as they are for a view of the system. */
    override fun dispatchHoverEvent(event: android.view.MotionEvent): Boolean {
        when (event.actionMasked) {
            android.view.MotionEvent.ACTION_HOVER_ENTER, android.view.MotionEvent.ACTION_HOVER_MOVE -> {
                val to = under(event.x, event.y)
                val from = hoveredChild
                if (to == from) return to != HOST
                hoveredChild = to
                // The system reports the view that is entered before the view that is left.
                if (to != HOST) sendEvent(to, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER)
                if (from != HOST) sendEvent(from, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
                return true
            }
            android.view.MotionEvent.ACTION_HOVER_EXIT -> return hoverLeave() || super.dispatchHoverEvent(event)
            else -> return super.dispatchHoverEvent(event)
        }
    }

    /** Reports that the finger left the control it hovered, if it hovered one. */
    private fun hoverLeave(): Boolean {
        val from = hoveredChild
        hoveredChild = HOST
        return from != HOST && sendEvent(from, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
    }

    /** The virtual child at a point of the view, in pixels: the last in reading
     * order whose rectangle holds the point, as what is drawn last lies above. */
    private fun under(x: Float, y: Float): Int {
        val px = x / density
        val py = y / density
        return controls.lastOrNull { with(it.control) { px >= left && px < right && py >= top && py < bottom } }?.number ?: HOST
    }

    /** The bars of the system that the view keeps clear of, in pixels: the
     * status bar and the cutout of the display above, the bar of the gestures
     * below. The keyboard is not among them, because the window itself grows
     * smaller for it. */
    private var left = 0
    private var top = 0
    private var right = 0
    private var bottom = 0

    override fun onApplyWindowInsets(insets: android.view.WindowInsets): android.view.WindowInsets {
        val given = super.onApplyWindowInsets(insets)
        val bars = given.getInsets(android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout())
        if (bars.left == left && bars.top == top && bars.right == right && bars.bottom == bottom) return given
        left = bars.left
        top = bars.top
        right = bars.right
        bottom = bars.bottom
        // The view moves below what lies above it, and the next layout makes it that much smaller.
        setTranslationX(left.toFloat())
        setTranslationY(top.toFloat())
        requestLayout()
        return given
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        // The surface is as large as the view, so the view itself is made smaller by the bars on each side.
        val width = (android.view.View.MeasureSpec.getSize(widthMeasureSpec) - left - right).coerceAtLeast(0)
        val height = (android.view.View.MeasureSpec.getSize(heightMeasureSpec) - top - bottom).coerceAtLeast(0)
        super.onMeasure(android.view.View.MeasureSpec.makeMeasureSpec(width, android.view.View.MeasureSpec.EXACTLY), android.view.View.MeasureSpec.makeMeasureSpec(height, android.view.View.MeasureSpec.EXACTLY))
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        attachIfReady()
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val screen = handle
        if (screen != 0L) {
            nativeSetFrame(screen, width, height)
            draw()
        }
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        // The surface must be let go at once. The screen is kept for the next one.
        if (handle != 0L) {
            kept = nativePark(handle)
            handle = 0L
        }
    }

    override fun onDetachedFromWindow() {
        // The view leaves its window for good, as when its activity is finished:
        // the screen kept for a new surface is ended with it.
        close()
        super.onDetachedFromWindow()
    }

    /** The drag of a touch that is under way, and the fling that continues it. */
    private val configuration = ViewConfiguration.get(context)
    private val fling = OverScroller(context)
    private var tracker: VelocityTracker? = null
    private var dragging = false
    private var lastX = 0f
    private var lastY = 0f
    private var flungX = 0
    private var flungY = 0

    /** The density of the display: a point of the screen is that many pixels. */
    private val density: Float
        get() = resources.displayMetrics.density

    override fun onTouchEvent(event: android.view.MotionEvent): Boolean {
        val screen = handle
        if (screen == 0L) return true
        when (event.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> {
                requestFocus()
                // A new touch ends a fling at once.
                fling.abortAnimation()
                dragging = false
                lastX = event.x
                lastY = event.y
                tracker = VelocityTracker.obtain().also { it.addMovement(event) }
            }
            android.view.MotionEvent.ACTION_MOVE -> {
                tracker?.addMovement(event)
                if (!dragging) {
                    // A touch counts as a drag once it moved further than the system lets a finger waver.
                    if (hypot(event.x - lastX, event.y - lastY) < configuration.scaledTouchSlop) return true
                    dragging = true
                    lastX = event.x
                    lastY = event.y
                }
                scrollBy(screen, lastX, lastY, lastX - event.x, lastY - event.y)
                lastX = event.x
                lastY = event.y
            }
            android.view.MotionEvent.ACTION_UP -> {
                tracker?.addMovement(event)
                if (dragging) {
                    flingWith(screen, tracker)
                } else {
                    tapped = true
                    composingRegion = null
                    // A point of the screen is in points, as the density of the display counts them.
                    nativeTap(screen, event.x / density, event.y / density)
                }
                tracker?.recycle()
                tracker = null
                draw()
            }
            android.view.MotionEvent.ACTION_CANCEL -> {
                tracker?.recycle()
                tracker = null
                fling.abortAnimation()
                dragging = false
            }
        }
        return true
    }

    /** Scrolls the box under a point of the screen by a drag. The content moves with the finger, so a drag up the screen gives a positive distance and shows what lies below. */
    private fun scrollBy(screen: Long, x: Float, y: Float, dx: Float, dy: Float) {
        nativeScroll(screen, x / density, y / density, dx / density, dy / density)
        draw()
    }

    /** Continues a drag that ended with speed. The system's fling gives a smaller distance on each frame, and the fling ends when a new touch begins. */
    private fun flingWith(screen: Long, tracker: VelocityTracker?) {
        if (tracker == null) return
        tracker.computeCurrentVelocity(1000, configuration.scaledMaximumFlingVelocity.toFloat())
        val x = -tracker.xVelocity
        val y = -tracker.yVelocity
        if (hypot(x, y) < configuration.scaledMinimumFlingVelocity) return
        flungX = 0
        flungY = 0
        // The fling runs on the distance the content moved, in the direction opposite to the finger.
        val limit = 1 shl 30
        fling.fling(0, 0, x.toInt(), y.toInt(), -limit, limit, -limit, limit)
        continueFling(screen, lastX, lastY)
    }

    private fun continueFling(screen: Long, x: Float, y: Float) {
        postOnAnimation {
            if (handle == screen && fling.computeScrollOffset()) {
                val dx = (fling.currX - flungX).toFloat()
                val dy = (fling.currY - flungY).toFloat()
                flungX = fling.currX
                flungY = fling.currY
                if (dx != 0f || dy != 0f) scrollBy(screen, x, y, dx, dy)
                continueFling(screen, x, y)
            }
        }
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        composingRegion = null
        outAttrs.inputType = android.text.InputType.TYPE_CLASS_TEXT
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_EXTRACT_UI
        return Keyboard()
    }

    /** A key of a hardware keyboard. The input method has a key first, and the
     * view has it when the input method handles none. A key that gives a
     * character commits it as text when it is released. A key that gives no text
     * of its own, such as an arrow, Tab and Enter, goes to Inuit when it is
     * pressed. Returns whether the key was taken. */
    private fun hardwareKey(event: KeyEvent): Boolean {
        val screen = handle
        if (screen == 0L) return false
        if (event.isCtrlPressed) {
            // Ctrl with a key selects all, as on a Mac. Other combinations are left to the system.
            if (event.keyCode != KeyEvent.KEYCODE_A || event.action != KeyEvent.ACTION_DOWN) return false
            composingRegion = null
            nativeKey(screen, KEY_SELECT_ALL)
            draw()
            return true
        }
        // A key that gives no text of its own comes first: Enter and Tab also
        // give a character, which must not be put into the field.
        val key = plainKey(event)
        if (key != 0) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                composingRegion = null
                nativeKey(screen, key)
                draw()
            }
            return true
        }
        val character = event.unicodeChar
        if (character != 0) {
            return event.action == KeyEvent.ACTION_UP && commit(String(Character.toChars(character)))
        }
        return false
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean = hardwareKey(event)

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean = hardwareKey(event)

    override fun onKeyMultiple(keyCode: Int, repeatCount: Int, event: KeyEvent): Boolean {
        val text = event.characters ?: return super.onKeyMultiple(keyCode, repeatCount, event)
        return commit(text)
    }

    /** Puts committed text into the field that has the focus. */
    private fun commit(text: String): Boolean {
        val screen = handle
        if (screen == 0L) return false
        composingRegion = null
        nativeIme(screen, text.toByteArray(Charsets.UTF_8), false, 1)
        draw()
        return true
    }

    /** The connection of the keyboard to the field that has the focus. It keeps
     * no text: each edit goes to Inuit, which keeps the text of the field. */
    private inner class Keyboard : BaseInputConnection(this@InuitView, false) {
        // Older keyboards name a region before sending the correction. Wait for
        // the edit: naming the region alone must not move the selection.
        override fun setComposingRegion(start: Int, end: Int): Boolean {
            if (handle == 0L) return false
            composingRegion = if (start == end) null else start to end
            return finishMark()
        }

        override fun replaceText(start: Int, end: Int, text: CharSequence, newCursorPosition: Int, textAttribute: TextAttribute?): Boolean {
            val screen = handle
            if (screen == 0L) return false
            // The keyboard says where the caret stands afterwards, as its number says: after the new text for 1, before it for less, and after its end from 2 on.
            nativeReplace(screen, start, end, newCursorPosition, text.toString().toByteArray(Charsets.UTF_8))
            draw()
            return true
        }

        private fun send(text: CharSequence?, composing: Boolean, cursor: Int, region: Pair<Int, Int>? = composingRegion): Boolean {
            val screen = handle
            if (screen == 0L || text == null) return false
            composingRegion = null
            val bytes = text.toString().toByteArray(Charsets.UTF_8)
            if (!composing && region != null) {
                nativeConfirmRegion(screen, region.first, region.second, cursor, bytes)
            } else {
                if (region != null) nativeComposingRegion(screen, region.first, region.second)
                nativeIme(screen, bytes, composing, cursor)
            }
            draw()
            return true
        }

        override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean = send(text, false, newCursorPosition)

        override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean =
            send(text, true, newCursorPosition)

        override fun finishComposingText(): Boolean {
            composingRegion = null
            return finishMark()
        }

        private fun finishMark(): Boolean {
            val screen = handle
            if (screen == 0L) return false
            nativeUnmark(screen)
            draw()
            return true
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean = remove(beforeLength, afterLength, false)

        override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean = remove(beforeLength, afterLength, true)

        private fun remove(before: Int, after: Int, codePoints: Boolean): Boolean {
            val screen = handle
            if (screen == 0L) return false
            composingRegion = null
            nativeRemove(screen, before, after, codePoints)
            draw()
            return true
        }

        /** A key of a hardware keyboard that the input method passes on to the view. */
        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (hardwareKey(event)) return true
            return super.sendKeyEvent(event)
        }

        // The text of the field lives in Inuit, so the keyboard is told nothing about what surrounds the caret.
        override fun getTextBeforeCursor(length: Int, flags: Int): CharSequence = ""
        override fun getTextAfterCursor(length: Int, flags: Int): CharSequence = ""
        override fun getSelectedText(flags: Int): CharSequence? = null
    }

    private companion object {
        init {
            System.loadLibrary("inuit_android")
        }

        /** The number of the view itself in its provider, as the system asks for
         * it. A virtual child has a number from 1. */
        const val HOST = android.view.View.NO_ID

        // The values of INUIT_KEY_ in inuit_android.h.
        const val KEY_BACKSPACE = 1
        const val KEY_DELETE = 2
        const val KEY_LEFT = 3
        const val KEY_RIGHT = 4
        const val KEY_SELECT_ALL = 7
        const val KEY_ENTER = 8
        const val KEY_ESCAPE = 9
        const val KEY_TAB = 10
        const val KEY_UP = 11
        const val KEY_DOWN = 12
        const val KEY_EXTEND = 0x100

        /** The INUIT_KEY_ of a key that gives no text of its own, with
         * INUIT_KEY_EXTEND while Shift is held, or 0 when the key is none of them. */
        fun plainKey(event: KeyEvent): Int {
            val extend = if (event.isShiftPressed) KEY_EXTEND else 0
            return when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> KEY_BACKSPACE
                KeyEvent.KEYCODE_FORWARD_DEL -> KEY_DELETE
                KeyEvent.KEYCODE_DPAD_LEFT -> KEY_LEFT or extend
                KeyEvent.KEYCODE_DPAD_RIGHT -> KEY_RIGHT or extend
                KeyEvent.KEYCODE_DPAD_UP -> KEY_UP
                KeyEvent.KEYCODE_DPAD_DOWN -> KEY_DOWN
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> KEY_ENTER
                KeyEvent.KEYCODE_ESCAPE -> KEY_ESCAPE
                KeyEvent.KEYCODE_TAB -> KEY_TAB or extend
                else -> 0
            }
        }
    }
}
