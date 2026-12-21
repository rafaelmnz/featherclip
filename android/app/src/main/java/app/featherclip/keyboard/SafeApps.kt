package app.featherclip.keyboard

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.provider.Settings
import android.view.inputmethod.InputMethodInfo
import android.view.inputmethod.InputMethodManager

/**
 * Bank apps. Many of them (often through a security SDK) only allow keyboards
 * on their own allowlist, usually the phone maker's keyboard and Gboard, and
 * refuse any other keyboard as "not secure", whatever it does. No keyboard can
 * mark itself as trusted, so FeatherClip steps aside instead: when one of these
 * apps comes to the front it switches to the phone's own keyboard, and when you
 * leave the app it switches back. The switch back needs the background capture
 * service (Accessibility), which is the only thing Android lets change the
 * keyboard from outside it.
 */
object SafeApps {
    const val ENABLED = "bank-switch"
    const val APPS = "bank-apps"
    const val FALLBACK = "bank-keyboard"
    private const val HANDED_OFF = "bank-handed-off"

    /** Well-known bank and payment apps, picked by default when installed. */
    val KNOWN = setOf(
        "com.nu.production", // Nubank
        "com.itau", // Itaú
        "com.itau.empresas",
        "br.com.bb.android", // Banco do Brasil
        "com.bradesco", // Bradesco
        "br.com.gabba.Caixa", // Caixa
        "br.gov.caixa.tem", // Caixa Tem
        "com.santander.app", // Santander
        "br.com.intermedium", // Inter
        "com.c6bank.app", // C6 Bank
        "com.picpay", // PicPay
        "com.mercadopago.wallet", // Mercado Pago
        "br.com.xp.carteira", // XP
        "com.btg.pactual.banking", // BTG
        "com.sicredi.app", // Sicredi
        "br.com.sicoobnet", // Sicoob
        "com.paypal.android.p2pmobile", // PayPal
        "com.revolut.revolut", // Revolut
        "com.wise.android", // Wise
    )

    private fun prefs(context: Context) = context.getSharedPreferences(FeatherKeyboard.PREFS, Context.MODE_PRIVATE)

    fun enabled(context: Context) = prefs(context).getBoolean(ENABLED, true)

    /** The chosen apps; until the person changes the list, the known banks that are installed. */
    fun apps(context: Context): Set<String> =
        prefs(context).getStringSet(APPS, null) ?: KNOWN.filter { installed(context, it) }.toSet()

    fun setApps(context: Context, apps: Set<String>) = prefs(context).edit().putStringSet(APPS, apps).apply()

    fun isSafeApp(context: Context, pkg: String?) = pkg != null && enabled(context) && pkg in apps(context)

    private fun installed(context: Context, pkg: String) =
        runCatching { context.packageManager.getApplicationInfo(pkg, 0) }.isSuccess

    /** Apps with a launcher icon, for the picker: package to name, sorted by name. */
    fun launcherApps(context: Context): List<Pair<String, String>> {
        val pm = context.packageManager
        val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return pm.queryIntentActivities(intent, 0)
            .map { it.activityInfo.packageName to it.loadLabel(pm).toString() }
            .filter { it.first != context.packageName }
            .distinctBy { it.first }
            .sortedBy { it.second.lowercase() }
    }

    /** The other keyboards that are turned on. */
    fun otherKeyboards(context: Context): List<InputMethodInfo> =
        context.getSystemService(InputMethodManager::class.java).enabledInputMethodList
            .filter { it.packageName != context.packageName }

    /** The keyboard to use in bank apps: the chosen one, or else the phone's own. */
    fun fallback(context: Context): InputMethodInfo? {
        val others = otherKeyboards(context)
        val chosen = prefs(context).getString(FALLBACK, null)
        return others.firstOrNull { it.id == chosen }
            ?: others.firstOrNull { it.serviceInfo.applicationInfo.flags and ApplicationInfo.FLAG_SYSTEM != 0 }
            ?: others.firstOrNull()
    }

    private fun ownId(context: Context) =
        context.getSystemService(InputMethodManager::class.java).enabledInputMethodList
            .firstOrNull { it.packageName == context.packageName }?.id

    private fun current(context: Context) =
        Settings.Secure.getString(context.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)

    /** Called by FeatherClip's keyboard when a bank app's field asks for input. Returns the keyboard to switch to. */
    fun handOffFromKeyboard(context: Context, pkg: String?): String? {
        if (!isSafeApp(context, pkg)) return null
        val target = fallback(context) ?: return null
        prefs(context).edit().putBoolean(HANDED_OFF, true).apply()
        return target.id
    }

    /**
     * Called by the background capture service whenever another app comes to the
     * front. Switches away from FeatherClip in a bank app, and back afterwards.
     */
    fun onAppInFront(service: AccessibilityService, pkg: String) {
        if (pkg in IGNORED || isKeyboardPackage(service, pkg)) return
        val own = ownId(service) ?: return
        val now = current(service)
        val prefs = prefs(service)
        if (isSafeApp(service, pkg)) {
            if (now != own) return
            val target = fallback(service) ?: return
            if (service.softKeyboardController.switchToInputMethod(target.id)) {
                prefs.edit().putBoolean(HANDED_OFF, true).apply()
            }
        } else if (prefs.getBoolean(HANDED_OFF, false)) {
            prefs.edit().putBoolean(HANDED_OFF, false).apply()
            // Only come back if the person didn't pick another keyboard meanwhile.
            if (now == fallback(service)?.id) service.softKeyboardController.switchToInputMethod(own)
        }
    }

    private fun isKeyboardPackage(context: Context, pkg: String) =
        context.getSystemService(InputMethodManager::class.java).enabledInputMethodList.any { it.packageName == pkg }

    /** Windows that come and go over apps without leaving them. */
    private val IGNORED = setOf(
        "android", "com.android.systemui", "com.samsung.android.app.cocktailbarservice",
        "com.sec.android.app.launcher.overlay", "com.google.android.permissioncontroller",
        "com.android.permissioncontroller", "com.samsung.android.biometrics.app.setting",
    )
}
