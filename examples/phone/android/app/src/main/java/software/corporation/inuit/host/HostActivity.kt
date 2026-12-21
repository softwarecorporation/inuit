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
 * type into. Without it, it shows the companion screen. With `--ei rows 24` the
 * companion screen has that many rows, so that it is longer than the window
 * and a finger can scroll it. */
class HostActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val log = StringBuilder()
        val pairing = intent.getStringExtra("screen") == "pairing"
        val (screen, data) = if (pairing) "PairingScreen" to "pairing.json" else "CompanionScreen" to "context.json"
        val rows = intent.getIntExtra("rows", 0)
        val context = assets.open(data).readBytes().let { bytes ->
            if (pairing || rows <= 0) {
                bytes
            } else {
                val json = org.json.JSONObject(bytes.toString(Charsets.UTF_8))
                val source = json.getJSONArray("items")
                val items = org.json.JSONArray()
                for (i in 0 until rows) {
                    val row = source.getJSONObject(i % source.length())
                    items.put(org.json.JSONObject().put("id", i).put("label", "${row.getString("label")} ${i + 1}").put("tag", row.getString("tag")))
                }
                json.put("items", items).toString().toByteArray()
            }
        }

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
            // The same line is written to the log of the system, where `adb logcat -s inuit-host` shows it.
            android.util.Log.i("inuit-host", line)
        }
        view.show(
            assets.open("$screen.inui").readBytes(),
            assets.open("Geist[wght].ttf").readBytes(),
            ByteArray(0),
            assets.open("GeistMono[wght].ttf").readBytes(),
        )
        view.setData(context)

        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val row = LinearLayout(this).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            // The whole width of the window: the screen is laid out at the width of the phone.
            addView(view, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.MATCH_PARENT))
        }
        // The events are above the screen, where the keyboard of the emulator does not cover them.
        root.addView(ScrollView(this).apply { addView(events); setBackgroundColor(0xffffffff.toInt()) }, LinearLayout.LayoutParams(-1, 0, 0.2f))
        root.addView(row, LinearLayout.LayoutParams(-1, 0, 0.8f))
        setContentView(root)
    }
}
