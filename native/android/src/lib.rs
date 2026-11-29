//! JNI entry points for app.featherclip.Native.
mod engine;

use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    objects::{JByteArray, JClass, JString},
    sys::jlong,
};
use std::time::Duration;

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_featherclip_Native_call<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    request: JString<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<_> {
            let request = request.mutf8_chars(env)?.to_string();
            let response = engine::call(&request);
            JString::from_str(env, response)
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_featherclip_Native_bytes<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    request: JString<'caller>,
) -> JByteArray<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<_> {
            let request = request.mutf8_chars(env)?.to_string();
            env.byte_array_from_slice(&engine::bytes(&request))
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_featherclip_Native_put<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    request: JString<'caller>,
    data: JByteArray<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<_> {
            let request = request.mutf8_chars(env)?.to_string();
            let data = env.convert_byte_array(&data)?;
            let response = engine::put(&request, data);
            JString::from_str(env, response)
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// Blocks up to `timeout_ms` for the next engine event (JSON); "" on timeout.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_featherclip_Native_nextEvent<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    timeout_ms: jlong,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<_> {
            let event = engine::next_event(Duration::from_millis(timeout_ms.max(0) as u64));
            JString::from_str(env, event)
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}
