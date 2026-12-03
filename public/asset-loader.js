/**
 * Main-thread side of the Rust asset loader.
 *
 * The Worker returns buffers and ImageBitmaps. This module builds the Three.js
 * scene graph and uploads one texture per frame, so the GPU upload does not
 * sit inside the same task as the GLB parse.
 */

import * as THREE from './three.js?v=2026.11.23-r10';

const PHYSICAL_EXTENSIONS = [
  'KHR_materials_clearcoat',
  'KHR_materials_sheen',
  'KHR_materials_anisotropy',
  'KHR_materials_specular',
];

function yieldFrame() {
  return new Promise((resolve) => {
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      resolve();
    };
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(finish);
    setTimeout(finish, 32);
  });
}

export function decodeAsset({ url, transport, kind, maxSide, label, timeoutMs }) {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./loader-worker.js?v=2026.11.23-r10', import.meta.url), { type: 'module' });
    let settled = false;
    const fail = (error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      worker.terminate();
      reject(error instanceof Error ? error : new Error(String(error)));
    };
    const timer = setTimeout(() => fail(new Error(`${label} timed out after ${timeoutMs} ms`)), timeoutMs);
    worker.onerror = (event) => fail(new Error(event?.message || `${label} worker failed`));
    worker.onmessage = (event) => {
      const msg = event.data ?? {};
      if (msg.progress) {
        window.dispatchEvent(new CustomEvent('texture-progress', { detail: msg.progress }));
        return;
      }
      if (!msg.ok) {
        fail(new Error(msg.message || `${label} decode failed`));
        return;
      }
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      worker.terminate();
      resolve({
        header: JSON.parse(msg.header),
        buffer: msg.buffer,
        bitmaps: msg.bitmaps,
      });
    };
    worker.postMessage({ url, transport, kind, maxSide, label, timeoutMs });
  });
}

function floatView(buffer, offset, count) {
  return new Float32Array(buffer, offset, count);
}

function makeTexture(bitmap, image, sampler) {
  const texture = new THREE.Texture(bitmap);
  texture.name = image.name || '';
  texture.flipY = false;
  texture.colorSpace = image.colorSpace === 'srgb' ? THREE.SRGBColorSpace : THREE.NoColorSpace;
  texture.magFilter = sampler?.magFilter === 9728 ? THREE.NearestFilter : THREE.LinearFilter;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  texture.generateMipmaps = true;
  texture.wrapS = THREE.RepeatWrapping;
  texture.wrapT = THREE.RepeatWrapping;
  texture.needsUpdate = true;
  return texture;
}

function makeMaterial(def, textures) {
  const extensions = def.extensions ?? {};
  const physical = PHYSICAL_EXTENSIONS.some((name) => extensions[name]);
  const material = physical ? new THREE.MeshPhysicalMaterial() : new THREE.MeshStandardMaterial();
  material.name = def.name || '';
  const pbr = def.pbrMetallicRoughness ?? {};
  const factor = Array.isArray(pbr.baseColorFactor) ? pbr.baseColorFactor : [1, 1, 1, 1];
  material.color.setRGB(factor[0], factor[1], factor[2], THREE.LinearSRGBColorSpace);
  material.opacity = factor[3] ?? 1;
  material.metalness = pbr.metallicFactor ?? 1;
  material.roughness = pbr.roughnessFactor ?? 1;
  material.side = def.doubleSided ? THREE.DoubleSide : THREE.FrontSide;
  if ((def.alphaMode || 'OPAQUE') === 'BLEND') {
    material.transparent = true;
    material.depthWrite = false;
  } else if (def.alphaMode === 'MASK') {
    material.transparent = false;
    material.alphaTest = def.alphaCutoff ?? 0.5;
  }
  const base = pbr.baseColorTexture;
  if (base) material.map = textures[base.index];
  const orm = pbr.metallicRoughnessTexture;
  if (orm) {
    material.metalnessMap = textures[orm.index];
    material.roughnessMap = textures[orm.index];
  }
  if (def.normalTexture) {
    material.normalMap = textures[def.normalTexture.index];
    const scale = def.normalTexture.scale ?? 1;
    material.normalScale.set(scale, scale);
  }
  if (def.occlusionTexture) {
    material.aoMap = textures[def.occlusionTexture.index];
    if (def.occlusionTexture.strength != null) material.aoMapIntensity = def.occlusionTexture.strength;
  }
  if (Array.isArray(def.emissiveFactor)) {
    material.emissive.setRGB(def.emissiveFactor[0], def.emissiveFactor[1], def.emissiveFactor[2], THREE.LinearSRGBColorSpace);
  }
  const clearcoat = extensions.KHR_materials_clearcoat;
  if (clearcoat && physical) {
    if (clearcoat.clearcoatFactor != null) material.clearcoat = clearcoat.clearcoatFactor;
    if (clearcoat.clearcoatRoughnessFactor != null) material.clearcoatRoughness = clearcoat.clearcoatRoughnessFactor;
  }
  const sheen = extensions.KHR_materials_sheen;
  if (sheen && physical) {
    material.sheen = 1;
    if (Array.isArray(sheen.sheenColorFactor)) {
      material.sheenColor.setRGB(sheen.sheenColorFactor[0], sheen.sheenColorFactor[1], sheen.sheenColorFactor[2], THREE.LinearSRGBColorSpace);
    }
    if (sheen.sheenRoughnessFactor != null) material.sheenRoughness = sheen.sheenRoughnessFactor;
  }
  const anisotropy = extensions.KHR_materials_anisotropy;
  if (anisotropy && physical) {
    if (anisotropy.anisotropyStrength != null) material.anisotropy = anisotropy.anisotropyStrength;
    if (anisotropy.anisotropyRotation != null) material.anisotropyRotation = anisotropy.anisotropyRotation;
  }
  const specular = extensions.KHR_materials_specular;
  if (specular && physical) {
    material.specularIntensity = specular.specularFactor ?? 1;
    const color = specular.specularColorFactor ?? [1, 1, 1];
    material.specularColor.setRGB(color[0], color[1], color[2], THREE.LinearSRGBColorSpace);
  }
  if (def.extras && typeof def.extras === 'object') material.userData = { ...def.extras };
  return material;
}

function makeGeometry(buffer, prim) {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(floatView(buffer, prim.position.offset, prim.position.count * 3), 3));
  geometry.setAttribute('normal', new THREE.BufferAttribute(floatView(buffer, prim.normal.offset, prim.normal.count * 3), 3));
  geometry.setAttribute('uv', new THREE.BufferAttribute(floatView(buffer, prim.uv.offset, prim.uv.count * 2), 2));
  if (prim.tangent) {
    geometry.setAttribute('tangent', new THREE.BufferAttribute(floatView(buffer, prim.tangent.offset, prim.tangent.count * 4), 4));
  }
  geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(buffer, prim.index.offset, prim.index.count), 1));
  return geometry;
}

export function buildAssetRoot({ header, buffer, bitmaps }) {
  const shared = new Map();
  const textures = header.textures.map((tex) => {
    const sampler = tex.sampler ?? {};
    const key = `${tex.source}:${sampler.magFilter ?? ''}:${sampler.minFilter ?? ''}:${sampler.wrapS ?? ''}:${sampler.wrapT ?? ''}`;
    if (shared.has(key)) return shared.get(key);
    const texture = makeTexture(bitmaps[tex.source], header.images[tex.source], sampler);
    shared.set(key, texture);
    return texture;
  });
  const materials = header.materials.map((def) => makeMaterial(def, textures));
  const geometries = header.primitives.map((prim) => makeGeometry(buffer, prim));
  const nodes = header.nodes.map((node) => {
    const meshIndex = node.mesh;
    if (meshIndex == null || meshIndex < 0) {
      const empty = new THREE.Group();
      empty.name = node.name || '';
      return empty;
    }
    const mesh = header.meshes[meshIndex];
    const extras = node.extras && typeof node.extras === 'object' ? { ...node.extras } : {};
    const makeMesh = (primIndex) => {
      const prim = header.primitives[primIndex];
      return new THREE.Mesh(geometries[primIndex], materials[prim.material]);
    };
    if (mesh.primitives.length === 1) {
      const object = makeMesh(mesh.primitives[0]);
      object.name = node.name || mesh.name || '';
      object.userData = extras;
      return object;
    }
    const group = new THREE.Group();
    group.name = node.name || mesh.name || '';
    group.userData = extras;
    for (const primIndex of mesh.primitives) {
      const child = makeMesh(primIndex);
      child.name = node.name || mesh.name || '';
      group.add(child);
    }
    return group;
  });
  const root = new THREE.Group();
  for (const index of header.sceneNodes) root.add(nodes[index]);
  return { root, stats: header.stats };
}

export function collectTextures(root) {
  const seen = new Set();
  const list = [];
  root.traverse((object) => {
    if (!object.isMesh) return;
    const materials = Array.isArray(object.material) ? object.material : [object.material];
    for (const material of materials) {
      if (!material) continue;
      for (const key of ['map', 'normalMap', 'roughnessMap', 'metalnessMap', 'aoMap', 'emissiveMap']) {
        const texture = material[key];
        if (texture?.isTexture && !seen.has(texture)) {
          seen.add(texture);
          list.push(texture);
        }
      }
    }
  });
  return list;
}

/** Upload textures one frame apart so the first paint is not inside the upload. */
export async function uploadTextures(renderer, textures) {
  const timings = [];
  for (const texture of textures) {
    await yieldFrame();
    const started = performance.now();
    renderer.initTexture(texture);
    timings.push({
      name: texture.name || '',
      ms: Math.round(performance.now() - started),
      width: texture.image?.width || 0,
      height: texture.image?.height || 0,
    });
  }
  return timings;
}
