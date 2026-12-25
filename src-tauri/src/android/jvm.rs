// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! JNI plumbing for the app's Kotlin classes. On a thread Rust created, `find_class` sees only the
//! platform classes, so app classes go through [`app_class`]; [`env`] attaches as a daemon, so a
//! finished worker thread does not stay attached to the VM.

use std::sync::OnceLock;

use jni::objects::{GlobalRef, JClass, JObject, JValue};
use jni::{JNIEnv, JavaVM};

static VM: OnceLock<JavaVM> = OnceLock::new();
static CLASS_LOADER: OnceLock<GlobalRef> = OnceLock::new();

/// The process-wide `JavaVM`, from the context `tao` published on startup.
fn java_vm() -> Result<&'static JavaVM, String> {
    if let Some(vm) = VM.get() {
        return Ok(vm);
    }
    let ptr = ndk_context::android_context().vm();
    if ptr.is_null() {
        return Err("Android JavaVM not available yet (the WebView has not started)".to_string());
    }
    // SAFETY: the pointer comes from `ndk_context`, which tao populates with the real `JavaVM*` before
    // any of our code can run; it is valid for the life of the process.
    let vm = unsafe { JavaVM::from_raw(ptr.cast()) }
        .map_err(|e| format!("could not adopt the Android JavaVM: {e}"))?;
    Ok(VM.get_or_init(|| vm))
}

/// A `JNIEnv` for the calling thread, attaching it to the VM if it is not already.
pub fn env() -> Result<JNIEnv<'static>, String> {
    java_vm()?
        .attach_current_thread_as_daemon()
        .map_err(|e| format!("could not attach the thread to the Android VM: {e}"))
}

/// One of the app's own classes by dotted binary name (`com.kitegc.app.UsbSerial`), through the
/// app's class loader. Looked up per call: a hash lookup in the loader, not worth a global ref each.
pub fn app_class<'local>(
    env: &mut JNIEnv<'local>,
    binary_name: &str,
) -> Result<JClass<'local>, String> {
    let loader = class_loader(env)?;
    let r = env.new_string(binary_name);
    let name = check(env, r, "building the class name string")?;
    let r = env
        .call_method(
            loader.as_obj(),
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&name)],
        )
        .and_then(|v| v.l());
    let class = check(env, r, &format!("loading {binary_name}"))?;
    Ok(JClass::from(class))
}

/// Asked from the context, never from its class: that is the framework's `android.app.Application`,
/// whose loader is the boot loader and knows none of the app's classes.
fn class_loader(env: &mut JNIEnv) -> Result<&'static GlobalRef, String> {
    if let Some(loader) = CLASS_LOADER.get() {
        return Ok(loader);
    }

    let context_ptr = ndk_context::android_context().context();
    if context_ptr.is_null() {
        return Err("Android context not available yet".to_string());
    }
    // SAFETY: tao keeps the context as a global ref for the life of the process (`ndk_context` only
    // stores the pointer), so borrowing it without taking ownership is sound.
    let context = unsafe { JObject::from_raw(context_ptr.cast()) };

    let r = env
        .call_method(
            &context,
            "getClassLoader",
            "()Ljava/lang/ClassLoader;",
            &[],
        )
        .and_then(|v| v.l());
    let loader = check(env, r, "reading the app class loader")?;
    let r = env.new_global_ref(loader);
    let loader = check(env, r, "pinning the app class loader")?;

    // `context` is a borrowed handle and must not be released: in jni 0.21 `JObject` has no `Drop`,
    // so letting it fall out of scope frees nothing.
    Ok(CLASS_LOADER.get_or_init(|| loader))
}

/// Convert a JNI result into a plain `Result<T, String>`, **clearing any pending Java exception**.
///
/// This is not a convenience wrapper — it is required for correctness. The `jni` crate reports a Java
/// exception as `Error::JavaException` but deliberately leaves it *pending* on the thread, and every
/// JNI function other than the `Exception*` family is undefined behaviour while one is. Since our
/// threads are long-lived (the transport read loop attaches once and stays attached), an uncleared
/// exception would not fail the current call — it would corrupt the next one, on a code path with no
/// obvious connection to the original fault.
///
/// So: every JNI call in this crate goes through here. Compute the result first, then hand it over —
/// two statements rather than one, because both borrow the env mutably:
///
/// ```ignore
/// let r = env.call_static_method(&class, "open", "(Ljava/lang/String;I)I", &args);
/// let handle = jvm::check(&mut env, r.and_then(|v| v.i()), "UsbSerial.open")?;
/// ```
pub fn check<T>(
    env: &mut JNIEnv,
    result: jni::errors::Result<T>,
    what: &str,
) -> Result<T, String> {
    match result {
        Ok(value) => Ok(value),
        Err(e) => {
            let mut message = format!("{what} failed: {e}");
            if let Ok(true) = env.exception_check() {
                // describe() prints the Java stack trace to logcat — the only place the actual cause
                // is visible, since JNI gives us no way to read it back as a string cheaply.
                let _ = env.exception_describe();
                let _ = env.exception_clear();
                message.push_str(" (Java exception; stack trace in logcat)");
            }
            Err(message)
        }
    }
}
