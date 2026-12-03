/**
 * Writing room behavior.
 *
 * /assets/writing/catalog.json is the only place a future essay is registered:
 *   { name, bio, essays: [{ slug, title, date, description, html }] }
 * slug: lowercase words joined by single hyphens.
 * date: YYYY-MM-DD, optional.
 * html: the same rich-text allow-list as page-kit (p, h2, h3, lists, links).
 * /writing/<slug> is this template; a real file at that path wins over the rewrite.
 */
import { sanitizeRichText } from '../../page-kit/sanitize.js';

const SLUG = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

export function writingSlug(pathname) {
  const path = String(pathname ?? '').split('?')[0].split('#')[0].replace(/\/+$/, '');
  const match = path.match(/^\/writing\/([^/]+)$/);
  if (!match) return '';
  let slug = match[1];
  try {
    slug = decodeURIComponent(slug);
  } catch {
    return '';
  }
  slug = slug.normalize('NFC');
  return SLUG.test(slug) ? slug : '';
}

function plain(value, max) {
  return String(value ?? '').replace(/\s+/g, ' ').trim().slice(0, max);
}

export function normalizeEssayDate(value) {
  const raw = String(value ?? '').trim();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(raw)) return '';
  const [year, month, day] = raw.split('-').map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  if (date.getUTCFullYear() !== year || date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) return '';
  return raw;
}

export function formatEssayDate(iso) {
  if (!normalizeEssayDate(iso)) return '';
  const [year, month, day] = iso.split('-').map(Number);
  return new Intl.DateTimeFormat('en-GB', {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
  }).format(new Date(Date.UTC(year, month - 1, day)));
}

export function essayEntries(catalog) {
  const list = Array.isArray(catalog?.essays) ? catalog.essays : [];
  const seen = new Set();
  const entries = [];
  for (const entry of list) {
    const slug = plain(entry?.slug, 80);
    const title = plain(entry?.title, 180);
    if (!SLUG.test(slug) || !title || seen.has(slug)) continue;
    seen.add(slug);
    entries.push({
      slug,
      title,
      date: normalizeEssayDate(entry?.date),
      description: plain(entry?.description, 300),
      html: String(entry?.html ?? ''),
    });
  }
  return entries;
}

async function loadCatalog() {
  const response = await fetch('/assets/writing/catalog.json', { headers: { accept: 'application/json' } });
  if (!response.ok) return null;
  return response.json();
}

function setMeta(name, content) {
  const node = document.querySelector(`meta[name="${name}"]`);
  if (node && content) node.setAttribute('content', content);
}

function setCanonical(path) {
  let link = document.querySelector('link[rel="canonical"]');
  if (!link) {
    link = document.createElement('link');
    link.rel = 'canonical';
    document.head.append(link);
  }
  link.href = new URL(path, 'https://aaronyuelin.com').href;
}

function fillAuthor(catalog) {
  const name = plain(catalog?.name, 80);
  const bio = plain(catalog?.bio, 280);
  const heading = document.querySelector('[data-author]');
  const note = document.querySelector('[data-bio]');
  if (heading && name) heading.textContent = name;
  if (note && bio) note.textContent = bio;
  if (bio) setMeta('description', bio);
}

function renderShelf(essays) {
  const list = document.querySelector('[data-essay-list]');
  const empty = document.querySelector('[data-essay-empty]');
  if (!list || essays.length === 0) return;
  const fragment = document.createDocumentFragment();
  for (const essay of essays) {
    const item = document.createElement('li');
    const link = document.createElement('a');
    link.href = `/writing/${essay.slug}/`;
    if (essay.date) {
      const time = document.createElement('time');
      time.dateTime = essay.date;
      time.textContent = formatEssayDate(essay.date);
      link.append(time);
    }
    const title = document.createElement('span');
    title.className = 'shelf__title';
    title.textContent = essay.title;
    link.append(title);
    item.append(link);
    fragment.append(item);
  }
  list.replaceChildren(fragment);
  list.hidden = false;
  if (empty) empty.hidden = true;
}

function renderEssay(essay) {
  const title = document.querySelector('[data-piece-title]');
  const date = document.querySelector('[data-piece-date]');
  const body = document.querySelector('[data-piece-body]');
  const piece = document.querySelector('[data-piece]');
  if (!title || !body || !piece) return;
  title.textContent = essay.title;
  document.title = `${essay.title} — Aaron`;
  setMeta('description', essay.description || essay.title);
  const ogTitle = document.querySelector('meta[property="og:title"]');
  const ogDescription = document.querySelector('meta[property="og:description"]');
  if (ogTitle) ogTitle.setAttribute('content', `${essay.title} — Aaron`);
  if (ogDescription) ogDescription.setAttribute('content', essay.description || essay.title);
  if (date) {
    if (essay.date) {
      date.dateTime = essay.date;
      date.textContent = formatEssayDate(essay.date);
      date.hidden = false;
    } else {
      date.hidden = true;
      date.textContent = '';
    }
  }
  const html = sanitizeRichText(essay.html);
  if (html) body.innerHTML = html;
  else body.replaceChildren();
  piece.dataset.state = 'published';
  document.querySelector('meta[name="robots"]')?.remove();
  setCanonical(`/writing/${essay.slug}/`);
}

async function boot() {
  const mode = document.body?.dataset.writing;
  if (mode !== 'index' && mode !== 'essay') return;
  let catalog = null;
  try {
    catalog = await loadCatalog();
  } catch {
    catalog = null;
  }
  if (!catalog) return;
  if (mode === 'index') {
    fillAuthor(catalog);
    renderShelf(essayEntries(catalog));
    return;
  }
  const slug = writingSlug(location.pathname);
  const essay = essayEntries(catalog).find((entry) => entry.slug === slug);
  if (essay) renderEssay(essay);
}

if (typeof document !== 'undefined' && document.body?.dataset?.writing) {
  boot().catch(() => {});
}
