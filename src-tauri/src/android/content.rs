// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

//! `content://` URIs from Android's file pickers, reached over JNI through the `ContentResolver`
//! (`std::fs` cannot open them). `user_file.rs` routes reads and writes here.

use jni::objects::{JByteArray, JObject, JString, JValue};

use super::jvm;

/// Chunk size for stream copies. Java arrays cross the JNI boundary as copies, so a whole flight-log
/// export in one allocation would double its size in the Java heap for the duration of the call.
const CHUNK: usize = 256 * 1024;

/// True when `path` is a SAF document URI rather than a filesystem path.
pub fn is_content_uri(path: &str) -> bool {
    path.starts_with("content://")
}

/// `context.getContentResolver()`.
fn resolver<'l>(env: &mut jni::JNIEnv<'l>) -> Result<JObject<'l>, String> {
    let ctx_ptr = ndk_context::android_context().context();
    if ctx_ptr.is_null() {
        return Err("Android context not available".to_string());
    }
    // SAFETY: `ndk_context` holds a global reference to the Activity for the process lifetime.
    let ctx = unsafe { JObject::from_raw(ctx_ptr.cast()) };
    let r = env.call_method(
        &ctx,
        "getContentResolver",
        "()Landroid/content/ContentResolver;",
        &[],
    );
    let out = jvm::check(env, r.and_then(|v| v.l()), "getContentResolver");
    std::mem::forget(ctx); // borrowed handle; dropping the wrapper must not release the global ref
    out
}

/// `Uri.parse(uri)`. `android.net.Uri` is a platform class, so the ordinary `find_class` works here —
/// the bootstrap loader is reachable from any thread. Only the app's own classes need the Activity
/// class loader (see `jvm::app_class`).
fn parse_uri<'l>(env: &mut jni::JNIEnv<'l>, uri: &str) -> Result<JObject<'l>, String> {
    let r = env.new_string(uri);
    let juri = jvm::check(env, r, "building the URI string")?;
    let r = env.find_class("android/net/Uri");
    let class = jvm::check(env, r, "finding android.net.Uri")?;
    let r = env
        .call_static_method(
            &class,
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&juri)],
        )
        .and_then(|v| v.l());
    jvm::check(env, r, "Uri.parse")
}

/// The file name the provider shows for document `uri` (`OpenableColumns.DISPLAY_NAME`); the URI
/// itself need not contain it. `None` when the provider gives none.
pub fn display_name(uri: &str) -> Result<Option<String>, String> {
    query_column(uri, "_display_name")
}

/// Size in bytes of document `uri` (`OpenableColumns.SIZE`), when the provider knows it.
pub fn size(uri: &str) -> Result<Option<u64>, String> {
    Ok(query_column(uri, "_size")?.and_then(|s| s.trim().parse().ok()))
}

/// Last change of document `uri` in ms since the epoch (`Document.COLUMN_LAST_MODIFIED`), when the
/// provider has one. Asked on its own: a provider that does not serve the column may reject the query.
pub fn last_modified_ms(uri: &str) -> Result<Option<i64>, String> {
    Ok(query_column(uri, "last_modified")?.and_then(|s| s.trim().parse().ok()))
}

/// One column of document `uri`'s row, read as a string (a cursor converts numbers).
fn query_column(uri: &str, column_name: &str) -> Result<Option<String>, String> {
    let mut env = jvm::env()?;
    let resolver = resolver(&mut env)?;
    let juri = parse_uri(&mut env, uri)?;

    let r = env.new_string(column_name);
    let column = jvm::check(&mut env, r, "building the column name")?;
    let r = env.new_object_array(1, "java/lang/String", &column);
    let projection = jvm::check(&mut env, r, "building the projection")?;
    let none = JObject::null();
    let r = env
        .call_method(
            &resolver,
            "query",
            "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
            &[
                JValue::Object(&juri),
                JValue::Object(&projection),
                JValue::Object(&none),
                JValue::Object(&none),
                JValue::Object(&none),
            ],
        )
        .and_then(|v| v.l());
    let cursor = jvm::check(&mut env, r, "ContentResolver.query")?;
    if cursor.is_null() {
        return Ok(None);
    }

    let r = env.call_method(&cursor, "moveToFirst", "()Z", &[]).and_then(|v| v.z());
    let value = match jvm::check(&mut env, r, "Cursor.moveToFirst") {
        Ok(true) => {
            let r = env
                .call_method(&cursor, "getString", "(I)Ljava/lang/String;", &[JValue::Int(0)])
                .and_then(|v| v.l());
            match jvm::check(&mut env, r, "Cursor.getString") {
                Ok(obj) if !obj.is_null() => {
                    let jvalue = JString::from(obj);
                    let r = env.get_string(&jvalue).map(String::from);
                    jvm::check(&mut env, r, "reading the column").map(Some)
                }
                Ok(_) => Ok(None),
                Err(e) => Err(e),
            }
        }
        Ok(false) => Ok(None),
        Err(e) => Err(e),
    };
    // An unclosed cursor leaks its window in the provider's process.
    let r = env.call_method(&cursor, "close", "()V", &[]).map(|_| ());
    let closed = jvm::check(&mut env, r, "Cursor.close");
    value.and_then(|v| closed.map(|_| v))
}

/// Copy the file at `src` into the document `uri`, replacing its contents.
///
/// Opened with mode `"wt"` — write + truncate. Plain `"w"` leaves any previous, longer content in
/// place beyond what we write, so re-exporting over an existing file would produce a valid prefix
/// followed by trailing garbage from the old one.
pub fn write_uri(uri: &str, src: &std::path::Path) -> Result<(), String> {
    use std::io::Read;

    let mut file = std::fs::File::open(src).map_err(|e| format!("reopening the export: {e}"))?;
    let mut env = jvm::env()?;
    let resolver = resolver(&mut env)?;
    let juri = parse_uri(&mut env, uri)?;

    let r = env.new_string("wt");
    let mode = jvm::check(&mut env, r, "building the open mode")?;
    let r = env
        .call_method(
            &resolver,
            "openOutputStream",
            "(Landroid/net/Uri;Ljava/lang/String;)Ljava/io/OutputStream;",
            &[JValue::Object(&juri), JValue::Object(&mode)],
        )
        .and_then(|v| v.l());
    let stream = jvm::check(&mut env, r, "openOutputStream")?;
    if stream.is_null() {
        return Err(format!("Android returned no output stream for {uri}"));
    }

    let mut buf = vec![0u8; CHUNK];
    let mut result = Ok(());
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                result = Err(format!("reading the export: {e}"));
                break;
            }
        };
        let r = env.byte_array_from_slice(&buf[..n]);
        let chunk: JByteArray = match jvm::check(&mut env, r, "staging a chunk") {
            Ok(a) => a,
            Err(e) => {
                result = Err(e);
                break;
            }
        };
        let r = env
            .call_method(
                &stream,
                "write",
                "([BII)V",
                &[JValue::Object(&chunk), JValue::Int(0), JValue::Int(n as i32)],
            )
            .map(|_| ());
        // A local reference lives until this native call returns: without the release every chunk of
        // the export stays pinned in the Java heap.
        let _ = env.delete_local_ref(chunk);
        if let Err(e) = jvm::check(&mut env, r, "OutputStream.write") {
            result = Err(e);
            break;
        }
    }

    // Always close, even on a write error: an unclosed stream leaves the SAF document locked and
    // half-written, and the next export to the same file would fail for an unrelated-looking reason.
    let r = env.call_method(&stream, "flush", "()V", &[]).map(|_| ());
    let flushed = jvm::check(&mut env, r, "OutputStream.flush");
    let r = env.call_method(&stream, "close", "()V", &[]).map(|_| ());
    let closed = jvm::check(&mut env, r, "OutputStream.close");

    result.and(flushed).and(closed)
}

/// Copy the document `uri` into the file at `dest`.
pub fn read_uri(uri: &str, dest: &std::path::Path) -> Result<(), String> {
    use std::io::Write;

    let mut env = jvm::env()?;
    let resolver = resolver(&mut env)?;
    let juri = parse_uri(&mut env, uri)?;

    let r = env
        .call_method(
            &resolver,
            "openInputStream",
            "(Landroid/net/Uri;)Ljava/io/InputStream;",
            &[JValue::Object(&juri)],
        )
        .and_then(|v| v.l());
    let stream = jvm::check(&mut env, r, "openInputStream")?;
    if stream.is_null() {
        return Err(format!("Android returned no input stream for {uri}"));
    }

    let mut file = std::fs::File::create(dest).map_err(|e| format!("creating the import copy: {e}"))?;
    let r = env.new_byte_array(CHUNK as i32);
    let jbuf: JByteArray = jvm::check(&mut env, r, "allocating a read buffer")?;
    let mut scratch = vec![0i8; CHUNK];
    let mut result = Ok(());

    loop {
        let r = env
            .call_method(
                &stream,
                "read",
                "([B)I",
                &[JValue::Object(&jbuf)],
            )
            .and_then(|v| v.i());
        let n = match jvm::check(&mut env, r, "InputStream.read") {
            Ok(n) => n,
            Err(e) => {
                result = Err(e);
                break;
            }
        };
        if n < 0 {
            break; // end of stream
        }
        let n = n as usize;
        let r = env.get_byte_array_region(&jbuf, 0, &mut scratch[..n]);
        if let Err(e) = jvm::check(&mut env, r, "copying a chunk") {
            result = Err(e);
            break;
        }
        // i8 and u8 have identical layout; only the `n` bytes just filled are read back.
        let bytes = unsafe { std::slice::from_raw_parts(scratch.as_ptr() as *const u8, n) };
        if let Err(e) = file.write_all(bytes) {
            result = Err(format!("writing the import copy: {e}"));
            break;
        }
    }

    let r = env.call_method(&stream, "close", "()V", &[]).map(|_| ());
    let closed = jvm::check(&mut env, r, "InputStream.close");
    result.and(closed)
}
