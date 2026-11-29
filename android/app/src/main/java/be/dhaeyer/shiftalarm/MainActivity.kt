package be.dhaeyer.shiftalarm

import android.Manifest
import android.app.AlertDialog
import android.app.NativeActivity
import android.app.NotificationManager
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.provider.Settings
import android.text.InputFilter
import android.text.InputType
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Toast
import android.window.OnBackInvokedDispatcher
import java.io.File

/**
 * Het hoofdscherm. Tekenen en tikken gebeurt in Rust (libshiftalarm.so); deze klasse
 * doet wat alleen Android kan: de wekker bij het systeem zetten, een naam laten typen
 * met het toetsenbord van de gsm, geluiden kiezen, de randen van het scherm doorgeven,
 * en (in de eigen versie) de app delen.
 *
 * De methodes onder "Vanuit Rust" worden bij naam opgeroepen door src/android.rs.
 * Teksten staan in res/values/strings.xml (Nederlands) en voor de Play Store-versie in
 * src/playstore/res/values/strings.xml (Engels).
 */
class MainActivity : NativeActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            sendInsets(insets)
            view.onApplyWindowInsets(insets)
        }
        if (Build.VERSION.SDK_INT >= 33) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) {
                Native.back()
            }
        }
        askPermissions()
        Alarms.schedule(this)
    }

    override fun onResume() {
        super.onResume()
        window.decorView.rootWindowInsets?.let { sendInsets(it) }
    }

    override fun onPause() {
        stopPreview()
        super.onPause()
    }

    private fun sendInsets(insets: WindowInsets) {
        if (Build.VERSION.SDK_INT >= 30) {
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            Native.insetsChanged(bars.top, bars.bottom)
        } else {
            @Suppress("DEPRECATION")
            Native.insetsChanged(insets.systemWindowInsetTop, insets.systemWindowInsetBottom)
        }
    }

    // ---- Toestemmingen ----

    private fun askPermissions() {
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), NOTIFICATIONS)
        } else {
            checkFullScreen()
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == NOTIFICATIONS) checkFullScreen()
    }

    /** Zonder deze toestemming komt de wekker niet groot over het vergrendelscherm. */
    private fun checkFullScreen() {
        if (Build.VERSION.SDK_INT < 34) return
        if (getSystemService(NotificationManager::class.java).canUseFullScreenIntent()) return
        AlertDialog.Builder(this, DIALOG)
            .setTitle(R.string.fullscreen_title)
            .setMessage(R.string.fullscreen_message)
            .setPositiveButton(R.string.fullscreen_settings) { _, _ ->
                startActivity(Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, Uri.parse("package:$packageName")))
            }
            .setNegativeButton(R.string.later, null)
            .show()
    }

    // ---- Vanuit Rust ----

    /** De taal van het scherm: "nl" of "en". */
    fun language(): String = getString(R.string.language)

    /** Toont het scherm "Deel deze app"? Alleen in de eigen versie. */
    fun canShare(): Boolean = Share.ENABLED

    /** Toont de kalender de Belgische feestdagen? Alleen in de eigen versie. */
    fun holidays(): Boolean = getString(R.string.holidays) == "BE"

    /** De wekkers zijn bewaard: de eerstvolgende opnieuw zetten. */
    fun onAlarmsChanged() {
        Alarms.schedule(applicationContext)
    }

    /** De terugknop op het beginscherm: de app naar de achtergrond, niet afsluiten. */
    fun goHome() {
        runOnUiThread { moveTaskToBack(true) }
    }

    fun shareApp() {
        runOnUiThread { Share.app(this) }
    }

    /** Tik op het naamvak: typen met het toetsenbord van de gsm. */
    fun askName(current: String) {
        runOnUiThread {
            val dp = resources.displayMetrics.density
            val field = EditText(this).apply {
                setText(current)
                setSelection(current.length)
                inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                isSingleLine = true
                filters = arrayOf(InputFilter.LengthFilter(16))
                setHint(R.string.name_hint)
            }
            val frame = FrameLayout(this).apply {
                setPadding((24 * dp).toInt(), (8 * dp).toInt(), (24 * dp).toInt(), 0)
                addView(field)
            }
            val dialog = AlertDialog.Builder(this, DIALOG)
                .setTitle(R.string.name_title)
                .setView(frame)
                .setPositiveButton(android.R.string.ok) { _, _ -> Native.nameEntered(field.text.toString()) }
                .setNegativeButton(R.string.cancel, null)
                .create()
            dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE)
            dialog.show()
            field.requestFocus()
        }
    }

    private var preview: MediaPlayer? = null
    private val previewHandler = Handler(Looper.getMainLooper())

    /** Een geluid uit de lijst aangetikt: 5 seconden laten horen, op het wekkervolume. */
    fun previewSound(uri: String) {
        runOnUiThread {
            stopPreview()
            val sound = uri.takeIf { it.isNotEmpty() }?.let { Uri.parse(it) }
                ?: RingtoneManager.getActualDefaultRingtoneUri(this, RingtoneManager.TYPE_ALARM)
                ?: Settings.System.DEFAULT_ALARM_ALERT_URI
            preview = runCatching {
                MediaPlayer().apply {
                    setAudioAttributes(
                        AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_ALARM)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                            .build(),
                    )
                    setDataSource(this@MainActivity, sound)
                    prepare()
                    start()
                }
            }.getOrNull()
            if (preview == null) {
                Toast.makeText(this, R.string.cannot_play, Toast.LENGTH_SHORT).show()
            }
            previewHandler.postDelayed({ stopPreview() }, 5000)
        }
    }

    private fun stopPreview() {
        previewHandler.removeCallbacksAndMessages(null)
        preview?.let { runCatching { it.stop() }; it.release() }
        preview = null
    }

    /**
     * "+ geluid toevoegen": vraagt Android om een geluid (ACTION_GET_CONTENT). Op een Samsung
     * kies je dan in de Geluidskiezer of Mijn bestanden uit alle audio op de gsm, niet enkel
     * uit Documenten zoals bij de documentenkiezer.
     */
    fun pickSound() {
        runOnUiThread {
            val intent = Intent(Intent.ACTION_GET_CONTENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "audio/*"
                putExtra(Intent.EXTRA_LOCAL_ONLY, true)
            }
            runCatching {
                @Suppress("DEPRECATION")
                startActivityForResult(intent, PICK_SOUND)
            }.onFailure {
                Toast.makeText(this, R.string.no_file_picker, Toast.LENGTH_SHORT).show()
            }
        }
    }

    @Deprecated("NativeActivity heeft geen ActivityResult-API")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data
        if (requestCode != PICK_SOUND || resultCode != RESULT_OK || uri == null) return
        val name = displayName(uri) ?: getString(R.string.own_sound)
        // Meteen een kopie in de app: de leestoestemming van de kiezer geldt maar even, en
        // zo blijft de wekker werken als het origineel verplaatst of gewist wordt.
        val copy = runCatching { copySound(uri, name) }.getOrNull()
        if (copy == null) {
            Toast.makeText(this, R.string.cannot_play, Toast.LENGTH_SHORT).show()
            return
        }
        Native.soundPicked(Uri.fromFile(copy).toString(), name)
    }

    private fun displayName(uri: Uri): String? =
        runCatching {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
        }.getOrNull()

    /** Kopieert het gekozen geluid naar files/geluiden/; dezelfde naam overschrijft. */
    private fun copySound(uri: Uri, name: String): File? {
        val folder = File(filesDir, "geluiden").apply { mkdirs() }
        val safe = name.replace(Regex("[^\\p{L}\\p{N}._ ()-]"), "_").take(80).ifBlank { "geluid" }
        val target = File(folder, safe)
        val partial = File(folder, "$safe.deel")
        val input = contentResolver.openInputStream(uri) ?: return null
        var copied = 0L
        input.use { source ->
            partial.outputStream().use { out ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val n = source.read(buffer)
                    if (n < 0) break
                    copied += n
                    // Een wekkergeluid, geen podcast: boven 50 MB stoppen.
                    if (copied > MAX_SOUND_BYTES) {
                        partial.delete()
                        return null
                    }
                    out.write(buffer, 0, n)
                }
            }
        }
        if (copied == 0L || !partial.renameTo(target)) {
            partial.delete()
            return null
        }
        return target
    }

    companion object {
        private const val NOTIFICATIONS = 1
        private const val PICK_SOUND = 2
        private const val MAX_SOUND_BYTES = 50L * 1024 * 1024
        private const val DIALOG = android.R.style.Theme_DeviceDefault_Dialog_Alert
    }
}
