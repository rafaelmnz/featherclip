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
import androidx.compose.material3.OutlinedTextField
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
private const val CODE_LENGTH = 6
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
    var tab by remember { mutableIntStateOf(0) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
        Box(Modifier.fillMaxWidth().padding(bottom = 14.dp), contentAlignment = Alignment.Center) {
            ChoiceBar(listOf("Show QR code", "Join a device"), tab, width = null, height = 50.dp) { tab = it }
        }
        if (tab == 0) ShowCode(state) else JoinDevice(state)
        Spacer(Modifier.height(32.dp))
    }
}

/**
 * This phone accepts one new device while this page is open: it shows a QR code (addresses
 * only, nothing secret), and once that device connects, a one-time code to type there.
 */
@Composable
private fun ShowCode(state: AppState) {
    val fc = LocalFc.current
    DisposableEffect(Unit) {
        state.io { Native.request("openPairing") }
        onDispose {
            state.pairingLink = ""
            state.shownCode = null
            state.io { Native.request("closePairing") }
        }
    }
    var remaining by remember { mutableLongStateOf(CODE_SECONDS) }
    LaunchedEffect(state.shownCode, state.codeExpires) {
        while (state.shownCode != null) {
            remaining = ((state.codeExpires - System.currentTimeMillis() + 999) / 1000).coerceIn(0, CODE_SECONDS)
            if (remaining == 0L) state.shownCode = null
            delay(250)
        }
    }
    val code = state.shownCode
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(fc.sidebar).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (code != null) {
            Column(Modifier.fillMaxWidth()) {
                T("Type this code on the other device", 19.sp, FontWeight.Bold)
                Spacer(Modifier.height(4.dp))
                T("It works once and expires in 30 seconds.", 13.5.sp, color = fc.muted)
            }
            CodeTiles(code)
            CountdownRing(remaining, CODE_SECONDS)
        } else {
            Column(Modifier.fillMaxWidth()) {
                T("Scan with your other device", 19.sp, FontWeight.Bold)
                Spacer(Modifier.height(4.dp))
                T(
                    "On the other device open Pairing › Join a device and scan this code. This phone then shows a one-time code to type there.",
                    13.5.sp, color = fc.muted, lineHeight = 19.sp,
                )
            }
            Box(
                Modifier.size(232.dp).clip(RoundedCornerShape(28.dp)).background(Color.White).padding(16.dp),
                contentAlignment = Alignment.Center,
            ) {
                when {
                    state.pairingLink.isNotEmpty() -> {
                        QrCode(state.pairingLink, Modifier.fillMaxSize())
                        Box(
                            Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(Color.White),
                            contentAlignment = Alignment.Center,
                        ) { Image(painterResource(R.drawable.logo), null, Modifier.size(36.dp)) }
                    }
                    state.pairingClosed -> T("Pairing closed", 15.sp, FontWeight.Bold, Color(0xFF1F1F1F))
                    else -> T("Opening…", 15.sp, color = Color(0xFF5F6368))
                }
            }
            val address = state.addresses.split(',', ' ').firstOrNull { it.isNotBlank() }
            if (address != null && state.pairingLink.isNotEmpty()) {
                T("Or type this phone's address: $address:${state.port}", 13.5.sp, color = fc.muted, mono = true)
            }
            if (state.pairingClosed) {
                Pill("Show a new QR code", "tonal", icon = "update") { state.io { Native.request("openPairing") } }
            }
        }
    }
    Spacer(Modifier.height(14.dp))
    InfoBox(
        AnnotatedString(
            "Pairing is open only while this page is shown, for one device at a time, and closes after 10 minutes or repeated wrong codes. The code itself never crosses the network.",
        ),
    )
}

@Composable
private fun CodeTiles(code: String, active: Int = -1) {
    val fc = LocalFc.current
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        for (index in 0 until CODE_LENGTH) {
            val (_, container, onContainer) = fc.tint(if (index < 3) "blue" else "green")
            val focused = index == active
            Box(
                Modifier.weight(1f).height(60.dp).clip(RoundedCornerShape(16.dp))
                    .background(if (code.getOrNull(index) == null && !focused) fc.sc else container)
                    .then(if (focused) Modifier.border(2.dp, fc.primary, RoundedCornerShape(16.dp)) else Modifier),
                contentAlignment = Alignment.Center,
            ) { T(code.getOrNull(index)?.toString() ?: "", 26.sp, FontWeight.Bold, onContainer, mono = true) }
        }
    }
}

@Composable
private fun CountdownRing(remaining: Long, total: Long) {
    val fc = LocalFc.current
    Box(Modifier.size(70.dp), contentAlignment = Alignment.Center) {
        Canvas(Modifier.fillMaxSize()) {
            val stroke = 6.dp.toPx()
            drawArc(fc.sc, 0f, 360f, false, style = Stroke(stroke), topLeft = Offset(stroke / 2, stroke / 2), size = Size(size.width - stroke, size.height - stroke))
            drawArc(
                fc.primary, -90f, 360f * remaining / total, false,
                style = Stroke(stroke, cap = StrokeCap.Round),
                topLeft = Offset(stroke / 2, stroke / 2), size = Size(size.width - stroke, size.height - stroke),
            )
        }
        T("%d:%02d".format(remaining / 60, remaining % 60), 15.sp, FontWeight.Bold)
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
    var granted by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted = it }
    LaunchedEffect(Unit) { if (!granted) permission.launch(Manifest.permission.CAMERA) }
    DisposableEffect(Unit) {
        onDispose {
            if (state.joinStep != JoinStep.Scan) {
                state.joinStep = JoinStep.Scan
                state.io { Native.request("cancelJoin") }
            }
        }
    }
    fun join(target: String) {
        state.joinStep = JoinStep.Connecting
        state.io {
            try {
                Native.request("join", "target" to target)
            } catch (failure: Throwable) {
                withContext(Dispatchers.Main) { state.joinStep = JoinStep.Scan }
                throw failure
            }
        }
    }
    fun cancel() {
        state.joinStep = JoinStep.Scan
        state.io { Native.request("cancelJoin") }
    }

    if (state.joinStep == JoinStep.EnterCode || state.joinStep == JoinStep.Checking) {
        EnterCode(state, onCancel = ::cancel)
        return
    }
    Box(
        Modifier.fillMaxWidth().aspectRatio(1.15f).clip(RoundedCornerShape(28.dp))
            .background(Brush.radialGradient(listOf(Color(0xFF4A505A), Color(0xFF262A31)))),
    ) {
        if (granted) {
            Scanner(Modifier.fillMaxSize()) { raw ->
                if (state.joinStep != JoinStep.Scan) return@Scanner
                state.io {
                    val ok = (Native.request("parseLink", "text" to raw) as? org.json.JSONObject)?.optBoolean("ok") == true
                    withContext(Dispatchers.Main) {
                        if (ok) join(raw) else state.message("That is not a FeatherClip pairing code")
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
                if (state.joinStep == JoinStep.Connecting) "Connecting…" else "Point the camera at the QR code on the other device's Pairing page",
                13.5.sp, color = Color.White, modifier = Modifier.weight(1f),
            )
            if (state.joinStep == JoinStep.Connecting) {
                T("Cancel", 14.sp, FontWeight.Bold, Color(0xFFA8C7FA), modifier = Modifier.clickable { cancel() }.padding(4.dp))
            }
        }
    }
    Spacer(Modifier.height(18.dp))
    Section("Or type its address")
    Spacer(Modifier.height(8.dp))
    var address by remember { mutableStateOf("") }
    OutlinedTextField(
        value = address,
        onValueChange = { address = it.trim() },
        singleLine = true,
        label = { Text("Address shown under its QR code") },
        placeholder = { Text("192.168.1.20:24940") },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
        modifier = Modifier.fillMaxWidth(),
    )
    Spacer(Modifier.height(12.dp))
    Pill(
        if (state.joinStep == JoinStep.Connecting) "Connecting…" else "Connect",
        modifier = Modifier.fillMaxWidth(),
        enabled = address.isNotEmpty() && state.joinStep == JoinStep.Scan,
        height = 50.dp,
    ) { join(address) }
}

/** Step two of joining: the 6 characters the other device now shows. */
@Composable
private fun EnterCode(state: AppState, onCancel: () -> Unit) {
    val fc = LocalFc.current
    var code by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val checking = state.joinStep == JoinStep.Checking
    fun submit() {
        if (code.length != CODE_LENGTH || checking) return
        state.joinStep = JoinStep.Checking
        state.io { Native.request("submitCode", "code" to code) }
    }
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(fc.sidebar).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column {
            T("Type the code", 19.sp, FontWeight.Bold)
            Spacer(Modifier.height(4.dp))
            T("The other device now shows 6 characters for 30 seconds.", 13.5.sp, color = fc.muted)
        }
        BasicTextField(
            value = code,
            onValueChange = {
                code = cleanCode(it).take(CODE_LENGTH)
                if (code.length == CODE_LENGTH) submit()
            },
            singleLine = true,
            enabled = !checking,
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.Characters,
                keyboardType = KeyboardType.Password,
                autoCorrectEnabled = false,
            ),
            modifier = Modifier.fillMaxWidth().focusRequester(focus),
            decorationBox = { inner ->
                Box {
                    // The real field stays invisible; the tiles show what was typed.
                    Box(Modifier.size(1.dp)) { inner() }
                    CodeTiles(code, active = if (checking) -2 else code.length.coerceAtMost(CODE_LENGTH - 1))
                }
            },
        )
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Pill(
                if (checking) "Checking…" else "Pair", modifier = Modifier.weight(1f),
                enabled = code.length == CODE_LENGTH && !checking, height = 50.dp,
            ) { submit() }
            Pill("Cancel", "text") { onCancel() }
        }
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
