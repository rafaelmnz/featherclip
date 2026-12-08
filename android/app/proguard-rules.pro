# JNI entry points and the event pump are looked up by name from libfeatherclip.so.
-keep class app.featherclip.Native { *; }

# Release builds drop debug and verbose logging. Info lines stay: they name steps only
# (never clip text or codes) and are how one-time code copying is checked on a phone.
-assumenosideeffects class android.util.Log {
    public static int v(...);
    public static int d(...);
}
