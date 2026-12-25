// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Detached video window, the main window's half: `videoState.undocked` is the wish, the reconciler creates
// or destroys the OS window to match `pictureDetached`, and nothing else calls the open / close commands. The viewer is a
// second WebView without the app's stores: its state travels over Tauri events (archive/VIDEO_MULTISINK_WINDOW.md).

import { get } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { emitTo, listen, type UnlistenFn } from '@tauri-apps/api/event';
import { availableMonitors, currentMonitor, type Monitor } from '@tauri-apps/api/window';
import {
  videoState,
  pictureDetached,
  setUndocked,
  setDetachBox,
  setMapLocation,
  type DetachBox,
  type VideoState,
} from '$lib/stores/video';

/** Window label — must match `commands::video::DETACHED_LABEL`. */
const LABEL = 'video';

/** Default picture height (logical px) for a window that has no usable saved box (D13). */
const DEFAULT_H = 360;

/** What the viewer window renders from — everything else (telemetry, map, settings) stays here. */
export interface DetachedState {
  status: VideoState['status'];
  error: string | null;
  aspect: number;
  nativeSink: boolean;
  reconnecting: boolean;
  reconnectAttempt: number;
  /** A replayed flight has no recording for the current time. */
  replayGap: boolean;
  /** Native Capture's stream, read by the viewer itself; mirror and rotation are CSS on that path. */
  mjpegUrl: string | null;
  mirror: boolean;
  rotate180: boolean;
}

let unlisteners: UnlistenFn[] = [];
let unsubscribe: (() => void) | null = null;
/** Our idea of whether the window exists — the backend's destroy event keeps it honest. */
let windowOpen = false;
/** An open/close command is in flight; the reconciler waits rather than firing a second one. */
let busy = false;
/** WE are closing it (source stopped, sink gone): the destroy event must not clear `undocked`. */
let closingByUs = false;
let lastPushed = '';

/** Start reconciling the detached window against `videoState`. Main window only; idempotent. */
export function startDetachedVideo(): void {
  if (unsubscribe) return;
  void listen(`video-detached-closed`, onClosed).then((u) => unlisteners.push(u));
  void listen('video-detached-dock', onDockRequest).then((u) => unlisteners.push(u));
  void listen('video-detached-ready', () => pushState(get(videoState), true)).then((u) => unlisteners.push(u));
  void listen<DetachBox>('video-detached-geometry', (e) => setDetachBox(e.payload)).then((u) => unlisteners.push(u));
  unsubscribe = videoState.subscribe(reconcile);
}

/** Stop reconciling (app teardown). The window itself dies with the app. */
export function stopDetachedVideo(): void {
  unsubscribe?.();
  unsubscribe = null;
  for (const u of unlisteners) u();
  unlisteners = [];
}

/** A feed the second WebView can show itself: the native decode sink, or Native Capture's MJPEG stream
 *  (the server broadcasts to every client; RTSP on the image path is left out on purpose, not by a limit).
 *  A camera's MediaStream cannot leave the WebView that opened it. */
export function canDetachFeed(s: VideoState): boolean {
  return s.nativeSink || (s.kind === 'native' && !!s.mjpegUrl);
}

/** The unplug button: take the picture out of the app. The map cannot come along, so a map
 *  parked in the floating frame goes back to full screen first. */
export function detachVideo(): void {
  if (get(videoState).mapLocation === 'floating') setMapLocation('main');
  setUndocked(true);
}

function reconcile(s: VideoState): void {
  // The window stands through an RTSP reconnect and, once open, through a capture restart or error: a new
  // WebView each time would flash the picture off the screen. `undocked` survives a stop for the next start.
  const held = windowOpen && s.kind === 'native';
  const want = pictureDetached(s) && s.enabled && (canDetachFeed(s) || s.reconnecting || held);
  if (busy) return;
  if (want && !windowOpen) void openWindow(s);
  else if (!want && windowOpen) void closeWindow();
  else if (windowOpen) pushState(s);
}

async function openWindow(s: VideoState): Promise<void> {
  busy = true;
  try {
    const box = await resolveBox(s);
    await invoke('video_detached_open', {
      x: box.x,
      y: box.y,
      w: box.w,
      h: box.h,
      fullscreen: box.fullscreen,
    });
    windowOpen = true;
    setDetachBox(box);
    pushState(get(videoState), true);
  } catch (e) {
    console.warn('[video] detach failed:', e);
    setUndocked(false); // no window, no pretending — the frame comes back into the app
  } finally {
    busy = false;
    // The wish may have changed while the window was being built (Stop pressed mid-flight): those
    // store updates found `busy` set and returned, so settle it here.
    reconcile(get(videoState));
  }
}

async function closeWindow(): Promise<void> {
  busy = true;
  closingByUs = true;
  try {
    await invoke('video_detached_close');
  } catch (e) {
    console.warn('[video] closing the detached window failed:', e);
  } finally {
    windowOpen = false;
    busy = false;
    // `onClosed` settles the rest once the destroy event lands — including a re-open if the wish
    // came back meanwhile. This backstop only covers an event that never arrives: the flag must not
    // poison the next USER close, which is the one that docks the picture back in.
    setTimeout(() => {
      if (!closingByUs) return;
      closingByUs = false;
      reconcile(get(videoState));
    }, 2000);
  }
}

/** The viewer's dock button. The window is still there, so `windowOpen` stays true and the
 *  reconciler does the closing — in the right order, which is the whole point (the window's own
 *  video has to stop before GTK takes its widgets down). */
function onDockRequest(): void {
  setUndocked(false);
  reconcile(get(videoState));
}

/** The window is gone. Ours → keep the wish (a restarted source detaches again); the user's → dock
 *  the picture back into the app (D6). */
function onClosed(): void {
  windowOpen = false;
  lastPushed = '';
  if (closingByUs) closingByUs = false;
  else setUndocked(false);
  reconcile(get(videoState));
}

/** Where to open it: the saved box while a monitor still carries it, otherwise the default size
 *  centred on the monitor the main window is on (D13). Physical px throughout — monitor geometry is
 *  reported that way, and the backend places the window with it. */
async function resolveBox(s: VideoState): Promise<DetachBox> {
  const monitors = await availableMonitors().catch(() => [] as Monitor[]);
  const saved = s.detachBox;
  if (saved && monitors.some((m) => holdsCentre(m, saved))) return saved;
  const home = (await currentMonitor().catch(() => null)) ?? monitors[0] ?? null;
  const scale = home?.scaleFactor ?? 1;
  const h = Math.round(DEFAULT_H * scale);
  const w = Math.round(h * (s.aspect || 16 / 9));
  const mx = home?.position.x ?? 0;
  const my = home?.position.y ?? 0;
  const mw = home?.size.width ?? Math.round(1280 * scale);
  const mh = home?.size.height ?? Math.round(800 * scale);
  return {
    x: Math.round(mx + (mw - w) / 2),
    y: Math.round(my + (mh - h) / 2),
    w,
    h,
    fullscreen: false,
  };
}

/** A box belongs to a monitor when its CENTRE is on it — a window straddling two screens is still
 *  reachable, one whose screen is gone is not. */
function holdsCentre(m: Monitor, b: DetachBox): boolean {
  const cx = b.x + b.w / 2;
  const cy = b.y + b.h / 2;
  return (
    cx >= m.position.x &&
    cx < m.position.x + m.size.width &&
    cy >= m.position.y &&
    cy < m.position.y + m.size.height
  );
}

/** Push the viewer's state, but only what changed (the store patches on every stats tick). */
function pushState(s: VideoState, force = false): void {
  const payload: DetachedState = {
    status: s.status,
    error: s.error,
    aspect: s.aspect,
    nativeSink: s.nativeSink,
    reconnecting: s.reconnecting,
    reconnectAttempt: s.reconnectAttempt,
    replayGap: s.replay && s.replayGap,
    mjpegUrl: s.kind === 'native' ? s.mjpegUrl : null,
    mirror: s.mirror,
    rotate180: s.rotate180,
  };
  const key = JSON.stringify(payload);
  if (!force && key === lastPushed) return;
  lastPushed = key;
  void emitTo(LABEL, 'video-detached-state', payload).catch(() => {});
}
