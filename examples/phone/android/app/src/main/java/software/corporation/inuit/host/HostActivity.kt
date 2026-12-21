package software.corporation.inuit.host

import android.graphics.Typeface
import android.os.Bundle
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import software.corporation.inuit.InuitView

/** The host app: a screen of Rover's companions drawn by Inuit at the width of a
 * phone, and the events it reports to this app.
 *
 * With `--es screen pairing` it shows the pairing screen, which has fields to
 * type into. Without it, it shows the companion screen. */
class HostActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val density = resources.displayMetrics.density
        val log = StringBuilder()
        val pairing = intent.getStringExtra("screen") == "pairing"
        val (screen, data) = if (pairing) "PairingScreen" to "pairing.json" else "CompanionScreen" to "context.json"

        val events = TextView(this).apply {
            typeface = Typeface.MONOSPACE
            textSize = 9f
            setPadding(16, 8, 16, 16)
        }
        val view = InuitView(this)
        // Each event is one JSON object on one line, received on the main thread.
        view.setOnEvent { line ->
            log.insert(0, line + '\n')
            events.text = log
        }
        view.show(
            assets.open("$screen.inui").readBytes(),
            assets.open("Geist[wght].ttf").readBytes(),
            ByteArray(0),
            assets.open("GeistMono[wght].ttf").readBytes(),
        )
        view.setData(assets.open(data).readBytes())

        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val row = LinearLayout(this).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            // The width of a phone screen, in points, centred in the width of the device.
            addView(view, LinearLayout.LayoutParams((390 * density).toInt(), LinearLayout.LayoutParams.MATCH_PARENT))
        }
        // The events are above the screen, where the keyboard of the emulator does not cover them.
        root.addView(ScrollView(this).apply { addView(events); setBackgroundColor(0xffffffff.toInt()) }, LinearLayout.LayoutParams(-1, 0, 0.2f))
        root.addView(row, LinearLayout.LayoutParams(-1, 0, 0.8f))
        setContentView(root)
    }
}
