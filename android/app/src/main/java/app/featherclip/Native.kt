package app.featherclip

import org.json.JSONArray
import org.json.JSONObject

/** Bridge to libfeatherclip.so (Rust core: history, sync, pairing, files). */
object Native {
    init {
        System.loadLibrary("featherclip")
    }

    @JvmStatic external fun call(request: String): String
    @JvmStatic external fun bytes(request: String): ByteArray
    @JvmStatic external fun put(request: String, data: ByteArray): String
    @JvmStatic external fun nextEvent(timeoutMs: Long): String

    class Failure(message: String) : Exception(message)

    private fun unwrap(response: String): Any? {
        val json = JSONObject(response)
        if (json.has("error")) throw Failure(json.getString("error"))
        return json.opt("ok")
    }

    fun request(op: String, vararg args: Pair<String, Any?>): Any? {
        val json = JSONObject().put("op", op)
        for ((key, value) in args) json.put(key, value ?: JSONObject.NULL)
        return unwrap(call(json.toString()))
    }

    fun obj(op: String, vararg args: Pair<String, Any?>): JSONObject =
        request(op, *args) as? JSONObject ?: JSONObject()

    fun array(op: String, vararg args: Pair<String, Any?>): JSONArray =
        request(op, *args) as? JSONArray ?: JSONArray()

    fun data(op: String, vararg args: Pair<String, Any?>): ByteArray? {
        val json = JSONObject().put("op", op)
        for ((key, value) in args) json.put(key, value ?: JSONObject.NULL)
        return bytes(json.toString()).takeIf { it.isNotEmpty() }
    }

    fun send(op: String, data: ByteArray, vararg args: Pair<String, Any?>): JSONObject {
        val json = JSONObject().put("op", op)
        for ((key, value) in args) json.put(key, value ?: JSONObject.NULL)
        return unwrap(put(json.toString(), data)) as? JSONObject ?: JSONObject()
    }
}
