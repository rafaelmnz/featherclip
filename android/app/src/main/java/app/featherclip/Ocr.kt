package app.featherclip

import android.content.Context
import android.graphics.BitmapFactory
import com.googlecode.tesseract.android.TessBaseAPI
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/** Text recognition with Tesseract, using the same language packs as the desktop. */
object Ocr {
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "featherclip-ocr").apply { isDaemon = true } }
    private val queued = AtomicBoolean(false)
    private lateinit var context: Context

    fun start(context: Context) {
        this.context = context
        wake()
    }

    @Volatile private var fetchedEnglish = false

    /** Indexes the text of new images in the background (on unless turned off in OCR). */
    fun wake() {
        if (!queued.compareAndSet(false, true)) return
        worker.execute {
            queued.set(false)
            while (true) {
                val job = runCatching { Native.obj("nextOcrJob").optLong("job", -1) }.getOrDefault(-1)
                if (job < 0) break
                // Jobs wait (they are not used up) until a language pack is available.
                if (!ready()) break
                val image = Native.data("ocrImage", "job" to job)
                val text = image?.let { recognize(it) }.orEmpty()
                runCatching { Native.request("finishOcr", "job" to job, "text" to text) }
            }
        }
    }

    /** Whether a language pack is installed; English is downloaded once when none is. */
    private fun ready(): Boolean {
        if (installed().isNotEmpty()) return true
        if (fetchedEnglish) return false
        runCatching { Native.request("downloadOcr", "code" to "eng") }
        // Only a download that worked stops further tries; a failed one is tried again on
        // the next wake (a new image, or the history changing).
        fetchedEnglish = installed().isNotEmpty()
        return fetchedEnglish
    }

    private fun installed(): List<String> {
        val languages = runCatching { Native.obj("ocrLanguages") }.getOrNull() ?: return emptyList()
        val directory = languages.optString("directory").takeIf { it.isNotEmpty() } ?: return emptyList()
        if (!File(directory, "tessdata").isDirectory) return emptyList()
        val list = languages.getJSONArray("languages")
        val available = (0 until list.length()).map { list.getJSONObject(it) }
            .filter { it.optBoolean("available") }.map { it.getString("code") }.toSet()
        return languages.optString("order").split('+').filter { it in available }
            .ifEmpty { available.toList() }
    }

    /** Recognises text in an image now ("Copy text"). Call off the main thread. */
    fun recognize(image: ByteArray): String? {
        val order = installed()
        if (order.isEmpty()) return null
        val directory = Native.obj("ocrLanguages").optString("directory")
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(image, 0, image.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0 ||
            bounds.outWidth.toLong() * bounds.outHeight > Images.MAX_BYTES / 4) return null
        val bitmap = BitmapFactory.decodeByteArray(image, 0, image.size) ?: return null
        val api = TessBaseAPI()
        return try {
            if (!api.init(directory, order.joinToString("+"))) return null
            api.setImage(bitmap)
            api.utF8Text?.trim()
        } catch (_: Throwable) {
            null
        } finally {
            api.recycle()
            bitmap.recycle()
        }
    }
}
