package app.featherclip.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import app.featherclip.Clipboard
import app.featherclip.Native
import app.featherclip.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.Executors

private const val CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
private const val CODE_LENGTH = 8
private const val CODE_SECONDS = 30L

/** Keeps only pairing-code characters, mapping look-alikes the way Crockford base32 does. */
fun cleanCode(raw: String): String = raw.uppercase().mapNotNull { c ->
    when (c) {
        'O' -> '0'
        'I', 'L' -> '1'
        else -> c.takeIf { it in CROCKFORD }
    }
}.joinToString("")

@Composable
fun PairingScreen(state: AppState) {
    // Joining by scanning the other device's QR code is what this page opens on.
    var tab by remember { mutableIntStateOf(0) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
        Box(Modifier.fillMaxWidth().padding(bottom = 14.dp), contentAlignment = Alignment.Center) {
            ChoiceBar(listOf("Join a device", "Show code"), tab, width = null, height = 50.dp) { tab = it }
        }
        if (tab == 0) JoinDevice(state) else ShowCode(state)
        Spacer(Modifier.height(32.dp))
    }
}

/**
 * This phone accepts one new device while this page is open: it shows an 8-character code
 * (and the same code as a QR code) for 30 seconds, then asks before letting the device in.
 */
@Composable
private fun ShowCode(state: AppState) {
    val fc = LocalFc.current
    DisposableEffect(Unit) {
        state.io { Native.request("openPairing") }
        onDispose {
            state.pairingLink = ""
            state.pairingCode = null
            state.allowName = null
            state.io { Native.request("closePairing") }
        }
    }
    var remaining by remember { mutableLongStateOf(CODE_SECONDS) }
    LaunchedEffect(state.pairingCode, state.codeExpires) {
        while (state.pairingCode != null) {
            remaining = ((state.codeExpires - System.currentTimeMillis() + 999) / 1000).coerceIn(0, CODE_SECONDS)
            if (remaining == 0L) break
            delay(250)
        }
    }
    val code = state.pairingCode
    val expired = code != null && remaining == 0L
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(fc.sidebar).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(Modifier.fillMaxWidth()) {
            T("Pair a device", 19.sp, FontWeight.Bold)
            Spacer(Modifier.height(4.dp))
            T(
                "On the other device, choose Join a device and type this code, or scan the QR code with another phone.",
                13.5.sp, color = fc.muted, lineHeight = 19.sp,
            )
        }
        Box(
            Modifier.size(232.dp).clip(RoundedCornerShape(28.dp)).background(Color.White).padding(16.dp),
            contentAlignment = Alignment.Center,
        ) {
            when {
                state.pairingLink.isNotEmpty() -> {
                    Box(Modifier.fillMaxSize().alpha(if (expired) 0.12f else 1f), contentAlignment = Alignment.Center) {
                        QrCode(state.pairingLink, Modifier.fillMaxSize())
                        Box(
                            Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(Color.White),
                            contentAlignment = Alignment.Center,
                        ) { Image(painterResource(R.drawable.logo), null, Modifier.size(36.dp)) }
                    }
                    if (expired) {
                        // Expired: the refresh button in the middle shows a new code and QR code.
                        Box(
                            Modifier.size(76.dp).clip(CircleShape).background(fc.primary)
                                .clickable { state.io { Native.request("newCode") } },
                            contentAlignment = Alignment.Center,
                        ) { Ic("sync", fc.onPrimary, 32.dp) }
                    }
                }
                state.pairingClosed -> T("Pairing closed", 15.sp, FontWeight.Bold, Color(0xFF1F1F1F))
                else -> T("Opening…", 15.sp, color = Color(0xFF5F6368))
            }
        }
        if (code != null) {
            CodeTiles(code, dim = expired)
            T(
                if (expired) "This code expired. Tap the button on the QR code for a new one."
                else "Valid for $remaining more seconds.",
                13.sp, color = fc.muted,
            )
        }
        if (state.pairingClosed) {
            Pill("Show a new code", "tonal", icon = "update") { state.io { Native.request("openPairing") } }
        }
    }
    Spacer(Modifier.height(14.dp))
    InfoBox(
        AnnotatedString(
            "Pairing is open only while this page is shown, for one device at a time, and closes after repeated wrong codes. You decide whether a device that typed the code may connect. The code itself never crosses the network.",
        ),
    )
    state.allowName?.let { name ->
        AlertDialog(
            onDismissRequest = {},
            title = { Text("Allow $name to connect?") },
            text = { Text("It typed this phone's code. Once allowed, the two devices share their clipboard history.") },
            confirmButton = {
                TextButton(onClick = {
                    state.allowName = null
                    state.io { Native.request("allow", "allow" to true) }
                }) { Text("Allow") }
            },
            dismissButton = {
                TextButton(onClick = {
                    state.allowName = null
                    state.io { Native.request("allow", "allow" to false) }
                }) { Text("Don't allow") }
            },
        )
    }
}

/** Eight tiles, ABCD-1234; `active` outlines the tile being typed (-1: none). */
@Composable
private fun CodeTiles(code: String, active: Int = -1, dim: Boolean = false, typing: Boolean = false) {
    val fc = LocalFc.current
    Row(
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().alpha(if (dim) 0.4f else 1f),
    ) {
        for (index in 0 until CODE_LENGTH) {
            if (index == 4) T("–", 20.sp, FontWeight.Bold, fc.muted)
            val (_, container, onContainer) = fc.tint(if (index < 4) "blue" else "green")
            val focused = index == active
            val filled = code.getOrNull(index) != null
            Box(
                Modifier.weight(1f).height(52.dp).clip(RoundedCornerShape(13.dp))
                    .background(if (typing || !filled) fc.sc else container)
                    .then(if (focused) Modifier.border(2.dp, fc.primary, RoundedCornerShape(13.dp)) else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                T(code.getOrNull(index)?.toString() ?: "", 22.sp, FontWeight.Bold, if (typing) fc.text else onContainer, mono = true)
            }
        }
    }
}

@Composable
fun QrCode(text: String, modifier: Modifier = Modifier) {
    val matrix by produceState<Pair<Int, String>?>(null, text) {
        value = withContext(Dispatchers.IO) {
            runCatching { Native.obj("qr", "text" to text).let { it.getInt("size") to it.getString("modules") } }.getOrNull()
        }
    }
    val (size, modules) = matrix ?: return
    Canvas(modifier.aspectRatio(1f)) {
        val cell = this.size.width / size
        for (y in 0 until size) for (x in 0 until size) {
            if (modules[y * size + x] == '1') {
                drawRect(Color(0xFF1F1F1F), Offset(x * cell, y * cell), Size(cell + 0.5f, cell + 0.5f))
            }
        }
    }
}

// ----- Join a device ----------------------------------------------------------------------------

@Composable
private fun JoinDevice(state: AppState) {
    val fc = LocalFc.current
    val context = LocalContext.current
    var code by remember { mutableStateOf("") }
    // Scanning the other device's QR code is the default; typing its code is the alternative.
    var typing by remember { mutableStateOf(false) }
    var granted by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted = it }
    LaunchedEffect(Unit) { if (!granted) permission.launch(Manifest.permission.CAMERA) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(typing) { if (typing) runCatching { focus.requestFocus() } }
    DisposableEffect(Unit) {
        onDispose {
            if (state.joinStep != JoinStep.Idle) {
                state.joinStep = JoinStep.Idle
                state.io { Native.request("cancelJoin") }
            }
        }
    }
    val busy = state.joinStep != JoinStep.Idle
    fun send(op: String, vararg args: Pair<String, Any?>) {
        state.joinStep = JoinStep.Searching
        state.io {
            try {
                Native.request(op, *args)
            } catch (failure: Throwable) {
                withContext(Dispatchers.Main) { state.joinStep = JoinStep.Idle }
                throw failure
            }
        }
    }
    fun join() {
        if (code.length != CODE_LENGTH || busy) return
        send("join", "target" to code)
    }
    fun cancel() {
        state.joinStep = JoinStep.Idle
        state.io { Native.request("cancelJoin") }
    }

    @Composable
    fun Progress() {
        val text = when (state.joinStep) {
            JoinStep.Searching -> "Looking for the device…"
            JoinStep.Waiting -> "Accept the request on the other device."
            JoinStep.Idle -> return
        }
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(fc.sidebar)
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            T(text, 14.sp, FontWeight.Bold, modifier = Modifier.weight(1f))
            Pill("Cancel", "text") { cancel() }
        }
    }

    if (!typing) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(1.15f).clip(RoundedCornerShape(28.dp))
                .background(Brush.radialGradient(listOf(Color(0xFF4A505A), Color(0xFF262A31)))),
        ) {
            if (granted) {
                Scanner(Modifier.fillMaxSize()) { raw ->
                    if (state.joinStep != JoinStep.Idle) return@Scanner
                    state.io {
                        val result = Native.request("parseLink", "text" to raw) as? org.json.JSONObject
                        withContext(Dispatchers.Main) {
                            when {
                                result?.optBoolean("ok") == true -> send("join", "target" to raw)
                                result?.optBoolean("old") == true ->
                                    state.message("That device runs an older FeatherClip. Update it to pair.")
                                else -> state.message("That is not a FeatherClip pairing code")
                            }
                        }
                    }
                }
            } else {
                Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                    T("Camera access is needed to scan", 14.sp, color = Color.White)
                    Spacer(Modifier.height(10.dp))
                    Pill("Allow camera", "tonal") { permission.launch(Manifest.permission.CAMERA) }
                }
            }
            ViewfinderCorners(Modifier.align(Alignment.Center).size(220.dp))
            Row(
                Modifier.align(Alignment.BottomCenter).padding(12.dp).fillMaxWidth().clip(RoundedCornerShape(18.dp))
                    .background(Color(0xE6202124)).padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Ic("info", Color.White, 18.dp)
                T(
                    "On the other device open Pairing, then point the camera at its QR code",
                    13.5.sp, color = Color.White, modifier = Modifier.weight(1f),
                )
            }
        }
        Spacer(Modifier.height(14.dp))
        Progress()
        if (busy) Spacer(Modifier.height(14.dp))
        Pill("Type the code instead", "tonal", modifier = Modifier.fillMaxWidth(), enabled = !busy, height = 50.dp) {
            typing = true
        }
        return
    }
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(fc.sidebar).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column {
            T("Type the code", 19.sp, FontWeight.Bold)
            Spacer(Modifier.height(4.dp))
            T("On the other device, open Pairing. It shows 8 characters.", 13.5.sp, color = fc.muted)
        }
        BasicTextField(
            value = code,
            onValueChange = { code = cleanCode(it).take(CODE_LENGTH) },
            singleLine = true,
            enabled = !busy,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.Characters,
                keyboardType = KeyboardType.Password,
                autoCorrectEnabled = false,
                imeAction = ImeAction.Go,
            ),
            keyboardActions = KeyboardActions(onGo = { join() }),
            modifier = Modifier.fillMaxWidth().focusRequester(focus),
            decorationBox = { inner ->
                Box {
                    // The real field stays invisible; the tiles show what was typed.
                    Box(Modifier.size(1.dp).alpha(0f)) { inner() }
                    CodeTiles(code, active = if (busy) -1 else code.length.coerceAtMost(CODE_LENGTH - 1), typing = true)
                }
            },
        )
        when (state.joinStep) {
            JoinStep.Searching -> T("Looking for the device…", 13.5.sp, color = fc.muted)
            JoinStep.Waiting -> T("Accept the request on the other device.", 13.5.sp, FontWeight.Bold)
            JoinStep.Idle -> {}
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Pill(
                if (busy) "Joining…" else "Join", modifier = Modifier.weight(1f),
                enabled = code.length == CODE_LENGTH && !busy, height = 50.dp,
            ) { join() }
            if (busy) Pill("Cancel", "text") { cancel() }
        }
    }
    Spacer(Modifier.height(18.dp))
    Pill("Scan a QR code instead", "tonal", modifier = Modifier.fillMaxWidth(), enabled = !busy, height = 50.dp) {
        typing = false
    }
}

@Composable
private fun ViewfinderCorners(modifier: Modifier) {
    val color = LocalFc.current.let { if (it.dark) it.primary else Color(0xFFA8C7FA) }
    Canvas(modifier) {
        val w = size.width
        val arm = w * 0.15f
        val stroke = 5.dp.toPx()
        val r = 14.dp.toPx()
        val s = Stroke(stroke, cap = StrokeCap.Round)
        // Each corner: a rounded arc plus two short arms.
        fun corner(x: Float, y: Float, sx: Float, sy: Float) {
            val path = androidx.compose.ui.graphics.Path().apply {
                moveTo(x, y + sy * arm)
                lineTo(x, y + sy * r)
                quadraticTo(x, y, x + sx * r, y)
                lineTo(x + sx * arm, y)
            }
            drawPath(path, color, style = s)
        }
        corner(0f, 0f, 1f, 1f)
        corner(w, 0f, -1f, 1f)
        corner(0f, w, 1f, -1f)
        corner(w, w, -1f, -1f)
    }
}

@Composable
private fun Scanner(modifier: Modifier, onCode: (String) -> Unit) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val reader = remember { QRCodeReader() }
    val hints = remember { mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true) }
    val main = remember { android.os.Handler(android.os.Looper.getMainLooper()) }
    var last by remember { mutableStateOf("") }
    AndroidView(
        modifier = modifier,
        factory = { viewContext ->
            val view = PreviewView(viewContext).apply { scaleType = PreviewView.ScaleType.FILL_CENTER }
            val future = ProcessCameraProvider.getInstance(viewContext)
            future.addListener({
                val provider = future.get()
                val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(executor) { proxy ->
                    // QR decoding from the luminance plane (ZXing, no Play Services needed).
                    val raw = proxy.use {
                        val plane = it.planes[0]
                        val buffer = plane.buffer
                        val bytes = ByteArray(buffer.remaining()).also { array -> buffer.get(array) }
                        val source = PlanarYUVLuminanceSource(
                            bytes, plane.rowStride, it.height, 0, 0, it.width, it.height, false,
                        )
                        runCatching { reader.decode(BinaryBitmap(HybridBinarizer(source)), hints).text }.getOrNull()
                            .also { reader.reset() }
                    }
                    if (raw != null && raw != last) {
                        last = raw
                        main.post { onCode(raw) }
                    }
                }
                runCatching {
                    provider.unbindAll()
                    provider.bindToLifecycle(lifecycle, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                }
            }, ContextCompat.getMainExecutor(viewContext))
            view
        },
    )
    DisposableEffect(Unit) {
        onDispose {
            runCatching { ProcessCameraProvider.getInstance(context).get().unbindAll() }
            executor.shutdown()
        }
    }
}
