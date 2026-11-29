package app.featherclip

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * "Share › FeatherClip" for text and images, added straight away (no confirmation).
 *
 * An image is read only through a read grant from the sharing app, never with FeatherClip's
 * own photo access, so another app cannot make FeatherClip copy pictures it cannot read
 * itself. The activity is invisible and stays open until the image is read, because the
 * grant belongs to it.
 */
class ShareActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (intent.action != Intent.ACTION_SEND) {
            finish()
            return
        }
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf {
            intent.type == "text/plain" && it.isNotBlank()
        }
        @Suppress("DEPRECATION")
        val image = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)?.takeIf {
            intent.type?.startsWith("image/") == true && Images.hasReadGrant(this, it)
        }
        if (image == null && text == null) {
            Toast.makeText(this, "FeatherClip cannot add this item", Toast.LENGTH_SHORT).show()
            finish()
            return
        }
        lifecycleScope.launch {
            val message = withContext(Dispatchers.IO) {
                runCatching {
                    val added = if (image != null) Images.add(this@ShareActivity, image, "addImage")
                        else Native.obj("captureText", "text" to text).optBoolean("added")
                    if (added) "Added to FeatherClip" else "Already in FeatherClip"
                }.getOrDefault("Could not add this item")
            }
            Toast.makeText(applicationContext, message, Toast.LENGTH_SHORT).show()
            finish()
        }
    }
}
