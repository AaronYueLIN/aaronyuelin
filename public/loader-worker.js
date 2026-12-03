/**
 * Decodes a homepage GLB off the main thread.
 * The page owns the Worker script (worker-src 'self'); this is not a blob: URL.
 * Rust parses the mesh and resizes textures. This script turns the resulting
 * pixels into ImageBitmaps, then transfers them back for the WebGL upload.
 */

import init, { decodeAsset } from './vendor/aaronyuelin-loader/aaronyuelin_loader.js';
import { fetchTransport, legacyTransport } from './glb-transport.js?v=2026.11.23-r10';

let ready = null;

function boot() {
  ready ??= init();
  return ready;
}

async function fetchBuffer(url, { timeoutMs, onProgress, label } = {}) {
  const controller = new AbortController();
  const timeout = setTimeout(() => {
    controller.abort(new DOMException(`timed out after ${timeoutMs}ms`, 'TimeoutError'));
  }, timeoutMs);
  try {
    const response = await fetch(url, {
      signal: controller.signal,
      cache: 'default',
      credentials: 'same-origin',
    });
    if (!response.ok) {
      const error = new Error(`HTTP ${response.status}`);
      error.status = response.status;
      throw error;
    }
    const total = Number(response.headers.get('content-length')) || 0;
    if (!response.body || typeof onProgress !== 'function') return await response.arrayBuffer();
    const reader = response.body.getReader();
    const chunks = [];
    let received = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      const chunk = value instanceof Uint8Array ? value : new Uint8Array(value);
      chunks.push(chunk);
      received += chunk.byteLength;
      onProgress({ label, received, total });
    }
    const merged = new Uint8Array(received);
    let offset = 0;
    for (const chunk of chunks) {
      merged.set(chunk, offset);
      offset += chunk.byteLength;
    }
    return merged.buffer;
  } finally {
    clearTimeout(timeout);
  }
}

async function bitmapFrom(source) {
  const options = { premultiplyAlpha: 'none', colorSpaceConversion: 'none' };
  try {
    return await createImageBitmap(source, options);
  } catch {
    return await createImageBitmap(source);
  }
}

async function bitmapsFor(header, buffer) {
  const bitmaps = [];
  for (const image of header.images) {
    const slice = new Uint8Array(buffer, image.offset, image.byteLength);
    if (image.kind === 'png') {
      bitmaps.push(await bitmapFrom(new Blob([slice], { type: 'image/png' })));
    } else if (image.kind === 'rgba') {
      const pixels = new Uint8ClampedArray(slice);
      bitmaps.push(await bitmapFrom(new ImageData(pixels, image.width, image.height)));
    } else {
      throw new Error(`unknown image kind ${image.kind}`);
    }
  }
  return bitmaps;
}

self.onmessage = async (event) => {
  const msg = event.data ?? {};
  try {
    await boot();
    const transport = msg.transport ?? legacyTransport(msg.url);
    const glb = await fetchTransport(msg.url, transport, fetchBuffer, {
      label: msg.label,
      timeoutMs: msg.timeoutMs,
      onProgress(progress) {
        self.postMessage({ progress });
      },
    });
    const started = performance.now();
    const decoded = decodeAsset(new Uint8Array(glb), msg.kind, msg.maxSide >>> 0);
    const wasmMs = performance.now() - started;
    const header = JSON.parse(decoded.header);
    const bytes = decoded.takeBytes();
    decoded.free();
    // Header offsets are from the start of this vector. Copy if the view is not.
    const packed = bytes.byteOffset === 0 ? bytes : bytes.slice();
    const bitmapStarted = performance.now();
    const bitmaps = await bitmapsFor(header, packed.buffer);
    header.stats.wasmMs = Math.round(wasmMs);
    header.stats.bitmapMs = Math.round(performance.now() - bitmapStarted);
    header.stats.bytes = glb.byteLength;
    const buffer = packed.buffer;
    self.postMessage({ ok: true, header: JSON.stringify(header), buffer, bitmaps }, [buffer, ...bitmaps]);
  } catch (error) {
    const message = typeof error === 'string' ? error : String(error?.message ?? error);
    self.postMessage({ ok: false, message });
  }
};
